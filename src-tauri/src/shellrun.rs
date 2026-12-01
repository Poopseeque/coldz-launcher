//! 0.7.4: FiveM запускает сама оболочка Windows (explorer рабочего стола), а не лаунчер и не окно «Выберите приложение».
//!
//! 01.12.2026, игрок: «Играть» → окно Windows «Выберите приложение, чтобы открыть эту ссылку "fivem"»: DISTRICT 9 RP или
//! FiveM. Установщик District 9 зарегистрировал свой клиент на ссылки `fivem://`, и Windows больше не знает, чем их открывать.
//! Выбрал FiveM — его запускает это окно (OpenWith.exe), FiveM видит чужого родителя и падает с «This application should be
//! launched directly from the shell or a web browser» (дамп `adhesive.dll+DB64BF`, CitizenFX_log: `FiveM.exe
//! "fivem://connect/…"`, ошибка сразу после входа ROS). Выбрал District 9 — игрок уходит в их клиент.
//!
//! Что делаем: просим explorer, который держит рабочий стол, выполнить `FiveM.exe "fivem://connect/…"` у себя
//! (`IShellWindows::FindWindowSW(SWC_DESKTOP)` → `IShellBrowser` → `IShellView` → `IShellFolderViewDual::Application` →
//! `IShellDispatch2::ShellExecute`, способ из блога Raymond Chen «How can I launch an unelevated process from my elevated
//! process»). Это ровно то, что делает зарегистрированный обработчик `fivem://` (`"FiveM.exe" "%1"`, запускает explorer):
//! родитель FiveM — оболочка, ссылка та же, окна выбора нет, чужая регистрация ни при чём. Заодно работает, если лаунчер
//! запущен от имени администратора: FiveM всё равно стартует обычным, от оболочки.
//! Не вышло (нет explorer рабочего стола: другая оболочка, explorer упал) — как раньше, ссылку отдаём explorer.exe.

use std::path::Path;

/// Запустить `file` с аргументами `args` руками оболочки рабочего стола. Err: текст для журнала.
#[cfg(windows)]
pub fn run_via_shell(file: &Path, args: &str) -> Result<(), String> {
    use windows::core::{Interface, BSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider, CLSCTX_LOCAL_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_I4};
    use windows::Win32::UI::Shell::{
        IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellView, IShellWindows, ShellWindows, SID_STopLevelBrowser,
        CSIDL_DESKTOP, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH,
    };

    fn int(v: i32) -> VARIANT {
        let mut x = VARIANT::default();
        unsafe {
            (*x.Anonymous.Anonymous).vt = VT_I4;
            (*x.Anonymous.Anonymous).Anonymous.lVal = v;
        }
        x
    }
    fn text(s: &str) -> VARIANT {
        let mut x = VARIANT::default();
        unsafe {
            (*x.Anonymous.Anonymous).vt = VT_BSTR;
            (*x.Anonymous.Anonymous).Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from(s));
        }
        x
    }

    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> windows::core::Result<()> {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let mut hwnd: i32 = 0;
            let loc = int(CSIDL_DESKTOP as i32);
            let empty = VARIANT::default();
            let desktop: IDispatch = windows.FindWindowSW(&loc, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
            let provider: IServiceProvider = desktop.cast()?;
            let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser)?;
            let view: IShellView = browser.QueryActiveShellView()?;
            let background: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
            let folder: IShellFolderViewDual = background.cast()?;
            let app: IDispatch = folder.Application()?;
            let shell: IShellDispatch2 = app.cast()?;
            let dir = file.parent().map(|d| d.display().to_string()).unwrap_or_default();
            shell.ShellExecute(&BSTR::from(file.display().to_string()), &text(args), &text(&dir), &text("open"), &int(1))
        })();
        if com.is_ok() {
            CoUninitialize();
        }
        result.map_err(|e| format!("оболочка не запустила: {e}"))
    }
}

#[cfg(not(windows))]
pub fn run_via_shell(_file: &Path, _args: &str) -> Result<(), String> {
    Err("не Windows".into())
}

/// Аргумент для FiveM.exe: ссылка в кавычках, как в команде обработчика `"FiveM.exe" "%1"`.
pub fn link_arg(url: &str) -> String {
    format!("\"{}\"", url.replace('"', ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_is_quoted_like_the_handler() {
        assert_eq!(link_arg("fivem://connect/92.118.11.28:28683"), "\"fivem://connect/92.118.11.28:28683\"");
        assert_eq!(link_arg("fivem://connect/a\"b"), "\"fivem://connect/ab\"");
    }

    /// Настоящая оболочка этого ПК: запускает cmd.exe, который сразу закрывается, и проверяет, что его родитель — explorer.
    /// `cargo test -- --ignored shell_is_the_parent`.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn shell_is_the_parent() {
        let marker = std::env::temp_dir().join(format!("coldz-shellrun-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let cmd = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join("cmd.exe");
        // родитель cmd: wmic нет на новых Windows, спрашиваем PowerShell по своему PID ($PID родителя нет в cmd), поэтому
        // cmd пишет в файл PID своего родителя через PowerShell
        let script = format!(
            "/c powershell -NoProfile -Command \"(Get-CimInstance Win32_Process -Filter ('ProcessId=' + (Get-CimInstance Win32_Process -Filter ('ProcessId=' + $PID)).ParentProcessId)).ParentProcessId | Out-File -Encoding ascii '{}'\"",
            marker.display()
        );
        run_via_shell(&cmd, &script).expect("shell");
        let mut ppid = String::new();
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if let Ok(s) = std::fs::read_to_string(&marker) {
                if !s.trim().is_empty() {
                    ppid = s.trim().to_string();
                    break;
                }
            }
        }
        let _ = std::fs::remove_file(&marker);
        let ppid: u32 = ppid.parse().expect("parent pid");
        let parent = crate::running::processes().into_iter().find(|p| p.pid == ppid).map(|p| p.exe).unwrap_or_default();
        println!("родитель cmd: {parent} ({ppid})");
        assert!(parent.eq_ignore_ascii_case("explorer.exe"), "{parent}");
    }
}
