//! «Удалить FiveM начисто» (0.6.0, «Настройки»): то же, что батник игрока `FiveM_Clean_Uninstall.bat` (30.11.2026).
//! Зачем: FiveM запомнил вход Rockstar (аккаунт с другой GTA) и не даёт войти другим, или FiveM сломан так, что помогает
//! только переустановка. Права администратора не нужны: всё лежит в папках и реестре пользователя.
//!
//! Что удаляется (только стандартные места, как в батнике): `%LOCALAPPDATA%\FiveM` (сам FiveM с кэшем),
//! `%APPDATA%\FiveM`, `%LOCALAPPDATA%\CitizenFX`, `%APPDATA%\CitizenFX` (настройки, `ros_id.dat`), ключи HKCU
//! `Software\CitizenFX\FiveM` и запись удаления программ `CitizenFX_FiveM`, ярлыки `FiveM*.lnk` в меню «Пуск» и на рабочем
//! столе (и на рабочем столе OneDrive). По галочке — `%LOCALAPPDATA%\DigitalEntitlements` (сохранённая лицензия Rockstar:
//! без этого FiveM снова возьмёт прежнюю GTA). GTA V, Rockstar Games Launcher, Steam, Epic, Discord не трогаются.
//! FiveM, поставленный в другую папку, не удаляется: что там ещё лежит, лаунчер не знает.
//! Перед удалением закрываются процессы FiveM (`running.rs close_matching`).

use std::path::{Path, PathBuf};

/// Что удалять, относительно папок пользователя.
#[derive(Debug, Clone)]
pub struct Places {
    pub local: PathBuf,
    pub roaming: PathBuf,
    /// Рабочие столы (обычный и OneDrive) и `Пуск\Программы`: там только ярлыки `FiveM*.lnk`.
    pub shortcut_dirs: Vec<PathBuf>,
}

impl Places {
    pub fn dirs(&self, entitlements: bool) -> Vec<PathBuf> {
        let mut d = vec![
            self.local.join("FiveM"),
            self.roaming.join("FiveM"),
            self.local.join("CitizenFX"),
            self.roaming.join("CitizenFX"),
        ];
        if entitlements {
            d.push(self.local.join("DigitalEntitlements"));
        }
        d
    }

    /// Папки пользователя из окружения этого пользователя (права администратора не нужны, чужого не тронем).
    pub fn of_user() -> Option<Places> {
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
        let local = env("LOCALAPPDATA")?;
        let roaming = env("APPDATA")?;
        let mut shortcut_dirs = vec![roaming.join("Microsoft").join("Windows").join("Start Menu").join("Programs")];
        if let Some(home) = env("USERPROFILE") {
            shortcut_dirs.push(home.join("Desktop"));
        }
        if let Some(od) = env("OneDrive") {
            shortcut_dirs.push(od.join("Desktop"));
        }
        Some(Places { local, roaming, shortcut_dirs })
    }
}

/// Итог: что удалено и что не вышло (пути и ключи — для журнала и окна).
#[derive(Debug, Default, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub removed: Vec<String>,
    pub failed: Vec<String>,
    /// Процессов FiveM, которые не закрылись (FiveM запущен от имени администратора).
    pub still_running: u32,
}

fn is_fivem_shortcut(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("fivem") && n.ends_with(".lnk")
}

/// Удаляет папку целиком, несколько попыток (FiveM только что закрыт, файлы ещё держатся). Ссылки (junction) не
/// проходит насквозь: `remove_dir_all` удаляет саму ссылку.
fn remove_dir(p: &Path, out: &mut Outcome) {
    if std::fs::symlink_metadata(p).is_err() {
        return;
    }
    for i in 0..6 {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        let _ = std::fs::remove_dir_all(p);
        if std::fs::symlink_metadata(p).is_err() {
            out.removed.push(p.display().to_string());
            return;
        }
    }
    out.failed.push(p.display().to_string());
}

/// Файлы и ярлыки.
pub fn remove_files(places: &Places, entitlements: bool, out: &mut Outcome) {
    for d in places.dirs(entitlements) {
        remove_dir(&d, out);
    }
    for dir in &places.shortcut_dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if is_fivem_shortcut(&name) && e.path().is_file() {
                match std::fs::remove_file(e.path()) {
                    Ok(()) => out.removed.push(e.path().display().to_string()),
                    Err(_) => out.failed.push(e.path().display().to_string()),
                }
            }
        }
    }
}

/// Ключи реестра пользователя.
#[cfg(windows)]
pub fn remove_keys(out: &mut Outcome) {
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    for key in ["Software\\CitizenFX\\FiveM", "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\CitizenFX_FiveM"] {
        if hkcu.open_subkey(key).is_err() {
            continue;
        }
        match hkcu.delete_subkey_all(key) {
            Ok(()) => out.removed.push(format!("HKCU\\{key}")),
            Err(_) => out.failed.push(format!("HKCU\\{key}")),
        }
    }
}

#[cfg(not(windows))]
pub fn remove_keys(_out: &mut Outcome) {}

/// Всё вместе: закрыть FiveM, удалить папки, ярлыки, ключи.
pub fn run(entitlements: bool) -> Outcome {
    let mut out = Outcome::default();
    let (_, failed) = crate::running::close_matching(|exe| {
        crate::running::is_fivem(exe) || exe.to_ascii_lowercase().starts_with("citizenfx_subprocess")
    });
    if failed > 0 {
        std::thread::sleep(std::time::Duration::from_millis(800));
    }
    out.still_running = crate::running::processes().iter().filter(|p| crate::running::is_fivem(&p.exe)).count() as u32;
    let Some(places) = Places::of_user() else {
        out.failed.push("%LOCALAPPDATA%".into());
        return out;
    };
    // запущенный FiveM держит свои файлы: удалить половину хуже, чем ничего
    if out.still_running > 0 {
        return out;
    }
    remove_files(&places, entitlements, &mut out);
    remove_keys(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_what_the_batch_file_removes() {
        let root = std::env::temp_dir().join(format!("coldz-reset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (local, roaming, desk) = (root.join("Local"), root.join("Roaming"), root.join("Desktop"));
        for d in [
            local.join("FiveM/FiveM.app/data/cache"),
            local.join("CitizenFX"),
            local.join("DigitalEntitlements"),
            local.join("Rockstar Games"),
            roaming.join("CitizenFX"),
            desk.clone(),
        ] {
            std::fs::create_dir_all(&d).unwrap();
        }
        std::fs::write(roaming.join("CitizenFX/ros_id.dat"), b"1234").unwrap();
        std::fs::write(desk.join("FiveM.lnk"), b"x").unwrap();
        std::fs::write(desk.join("GTA V.lnk"), b"x").unwrap();
        std::fs::write(desk.join("fivem.txt"), b"x").unwrap();
        let places = Places { local: local.clone(), roaming: roaming.clone(), shortcut_dirs: vec![desk.clone(), root.join("none")] };

        let mut out = Outcome::default();
        remove_files(&places, false, &mut out);
        assert!(out.failed.is_empty(), "{out:?}");
        assert!(!local.join("FiveM").exists() && !local.join("CitizenFX").exists() && !roaming.join("CitizenFX").exists());
        assert!(!desk.join("FiveM.lnk").exists());
        // чужое на месте; лицензия Rockstar — только по галочке
        assert!(desk.join("GTA V.lnk").exists() && desk.join("fivem.txt").exists() && local.join("Rockstar Games").exists());
        assert!(local.join("DigitalEntitlements").exists());
        assert_eq!(out.removed.len(), 4);

        let mut out = Outcome::default();
        remove_files(&places, true, &mut out);
        assert!(!local.join("DigitalEntitlements").exists());
        assert_eq!(out.removed.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shortcut_names() {
        assert!(is_fivem_shortcut("FiveM.lnk"));
        assert!(is_fivem_shortcut("FiveM - Cfx.re Development Kit (FxDK).lnk"));
        assert!(!is_fivem_shortcut("FiveM.exe"));
        assert!(!is_fivem_shortcut("COLDZ Launcher.lnk"));
    }
}
