//! 0.8.0: «Починить текстуры» (README 7р, «Настройки» → «Графика»): empties FiveM's cache of the files it downloaded
//! from servers. A file that came broken or half-written stays in that cache and comes back on every join (grey or
//! missing textures, a model that never loads); FiveM downloads what the server needs again on the next join (the first
//! join then takes longer). The same as the usual advice of FiveM's support, only for these folders.
//!
//! Which folders (checked 4.12.2026 in FiveM's own files and on the owner's PC): inside `FiveM.app\data`
//!   * `server-cache` (`citizen-resources-client.dll`: «data/server-cache/», `rage-device-five.dll`: «data/server-cache%s/»),
//!   * `server-cache-priv` (`adhesive.dll`: «data/server-cache-priv%s»; on the owner's PC 43 GB: `cache_<hash>`, `db`,
//!     `unconfirmed`).
//! Nothing else: not `cache` (FiveM's own: browser, crash reporter, its updates), not `game-storage` (the game's update
//! files, gigabytes), not `nui-storage`, not `server-cache-fxdk` (the developers' tool), no other folder.
//!
//! Where: `FiveM.app\data` next to the FiveM.exe the launcher found (FiveM put elsewhere keeps it there) and the usual
//! `%LOCALAPPDATA%\FiveM\FiveM.app\data`. Only while no FiveM process runs (lib.rs: refused otherwise). The folders stay
//! (emptied); a link (junction, symbolic link) is never entered: as a cache folder it is not touched at all, inside one
//! only the link itself goes.

use serde::Serialize;
use std::path::{Path, PathBuf};

pub const DIRS: [&str; 2] = ["server-cache", "server-cache-priv"];

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// The cache folders there are (full paths).
    pub dirs: Vec<String>,
    pub bytes: u64,
    pub files: u64,
    /// Cache folders that are links: not counted, not cleaned.
    pub links: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cleaned {
    /// Freed.
    pub bytes: u64,
    pub files: u64,
    /// Entries that could not be removed (a file held by a program).
    pub failed: u64,
}

/// A link: a symbolic link, a junction or any other reparse point. Never entered.
fn is_link(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}

/// `…\FiveM.app\data`: the only kind of folder the cache folders are taken from.
fn is_data_dir(p: &Path) -> bool {
    let mut parts = p.components().rev().map(|c| c.as_os_str().to_string_lossy().to_lowercase());
    parts.next().as_deref() == Some("data") && parts.next().as_deref() == Some("fivem.app")
}

/// The data folders: next to `fivem_exe` and in `local` (`%LOCALAPPDATA%`); once each, only those that exist.
pub fn data_dirs_of(fivem_exe: Option<&Path>, local: Option<&Path>) -> Vec<PathBuf> {
    let cand = [
        fivem_exe.map(|e| crate::support::app_dir(e).join("data")),
        local.map(|l| l.join("FiveM").join("FiveM.app").join("data")),
    ];
    let mut out: Vec<PathBuf> = Vec::new();
    for c in cand.into_iter().flatten() {
        if c.is_dir() && is_data_dir(&c) && !out.iter().any(|o| crate::support::same_dir(o, &c)) {
            out.push(c);
        }
    }
    out
}

/// FiveM's data folders of this PC (the sandbox: `<folder>\FiveM\FiveM.app\data` only).
pub fn data_dirs(fivem_exe: Option<&Path>) -> Vec<PathBuf> {
    if let Some(root) = crate::sandbox::root() {
        return data_dirs_of(None, Some(&root));
    }
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|p| p.is_absolute());
    data_dirs_of(fivem_exe, local.as_deref())
}

/// Bytes and files in a folder; links inside are not entered and not counted.
fn measure(dir: &Path) -> (u64, u64) {
    let (mut bytes, mut files) = (0, 0);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
            if is_link(&m) {
                continue;
            }
            if m.is_dir() {
                stack.push(e.path());
            } else {
                bytes += m.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// What «Починить текстуры» would empty and how much it is. Only reads.
pub fn scan(data_dirs: &[PathBuf]) -> Found {
    let mut f = Found::default();
    for d in data_dirs.iter().filter(|d| is_data_dir(d)) {
        for name in DIRS {
            let p = d.join(name);
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            if is_link(&m) {
                f.links.push(p.display().to_string());
                continue;
            }
            if !m.is_dir() {
                continue;
            }
            let (b, n) = measure(&p);
            f.bytes += b;
            f.files += n;
            f.dirs.push(p.display().to_string());
        }
    }
    f
}

/// Empties the cache folders (they stay; FiveM fills them again on the next join). Call only while no FiveM process
/// runs.
pub fn clean(data_dirs: &[PathBuf]) -> Cleaned {
    let before = scan(data_dirs);
    let mut failed = 0;
    for d in &before.dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            failed += 1;
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            let r = if is_link(&m) {
                // only the link itself, never what it points to
                std::fs::remove_dir(&p).or_else(|_| std::fs::remove_file(&p))
            } else if m.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
            if r.is_err() {
                failed += 1;
            }
        }
    }
    let after = scan(data_dirs);
    Cleaned { bytes: before.bytes.saturating_sub(after.bytes), files: before.files.saturating_sub(after.files), failed }
}

/// A size for the log: 43.01 ГБ, 12.5 МБ, 3 КБ.
fn size(b: u64) -> String {
    const K: f64 = 1024.0;
    let f = b as f64;
    if f >= K * K * K {
        format!("{:.2} ГБ", f / (K * K * K))
    } else if f >= K * K {
        format!("{:.1} МБ", f / (K * K))
    } else {
        format!("{} КБ", (f / K).ceil() as u64)
    }
}

/// Log lines (fivem-search.log).
pub fn log_lines(found: &Found, done: &Cleaned) -> Vec<String> {
    let mut v: Vec<String> = found.dirs.iter().map(|d| format!("очищена папка: {d}")).collect();
    v.extend(found.links.iter().map(|l| format!("ссылка, не трогаем: {l}")));
    v.push(format!("освобождено {}, файлов: {}, не удалилось: {}", size(done.bytes), done.files, done.failed));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("coldz-texfix-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(p: &Path, n: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![7u8; n]).unwrap();
    }

    /// A junction (no rights needed), as players make them to move a folder to another disk.
    #[cfg(windows)]
    fn junction(link: &Path, target: &Path) -> bool {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    /// A fake FiveM in a temporary folder: only the two cache folders are emptied; everything else, and what a link
    /// points to, stays.
    #[test]
    fn fake_tree() {
        let root = tmp("tree");
        let local = root.join("Local");
        let data = local.join("FiveM").join("FiveM.app").join("data");
        put(&data.join("server-cache").join("a.bin"), 1000);
        put(&data.join("server-cache-priv").join("cache_0123abcd").join("b.ytd"), 2000);
        put(&data.join("server-cache-priv").join("db").join("c.db"), 300);
        put(&data.join("server-cache-priv").join("unconfirmed").join("d.tmp"), 40);
        let keep = [
            data.join("cache").join("browser").join("keep.bin"),
            data.join("game-storage").join("keep.rpf"),
            data.join("nui-storage").join("keep.json"),
            data.join("server-cache-fxdk").join("keep.bin"),
            data.join("server-cache.txt"),
            local.join("FiveM").join("FiveM.exe"),
        ];
        for k in &keep {
            put(k, 5);
        }
        let outside = root.join("Elsewhere");
        put(&outside.join("precious.bin"), 77);
        #[cfg(windows)]
        let linked = junction(&data.join("server-cache-priv").join("moved"), &outside);
        #[cfg(not(windows))]
        let linked = false;

        let dirs = data_dirs_of(Some(&local.join("FiveM").join("FiveM.exe")), Some(&local));
        assert_eq!(dirs, vec![data.clone()], "the found FiveM and %LOCALAPPDATA% are the same folder: once");
        let found = scan(&dirs);
        assert_eq!((found.bytes, found.files), (3340, 4), "{found:?}");
        assert_eq!(found.dirs.len(), 2);
        assert!(found.links.is_empty());

        let done = clean(&dirs);
        assert_eq!(done, Cleaned { bytes: 3340, files: 4, failed: 0 });
        // the folders stay, empty
        for name in DIRS {
            assert!(data.join(name).is_dir());
            assert_eq!(std::fs::read_dir(data.join(name)).unwrap().count(), 0, "{name}");
        }
        for k in &keep {
            assert!(k.is_file(), "{}", k.display());
        }
        // the link went, not what it pointed to
        assert!(outside.join("precious.bin").is_file());
        if linked {
            assert!(std::fs::symlink_metadata(data.join("server-cache-priv").join("moved")).is_err());
        }
        assert_eq!(scan(&dirs), Found { dirs: found.dirs.clone(), ..Default::default() });
        assert_eq!(log_lines(&found, &done).last().unwrap(), "освобождено 4 КБ, файлов: 4, не удалилось: 0");
        assert_eq!((size(46_176_812_441), size(13_107_200), size(0)), ("43.01 ГБ".to_string(), "12.5 МБ".to_string(), "0 КБ".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A cache folder that is a link (moved to another disk): not counted, not emptied.
    #[cfg(windows)]
    #[test]
    fn a_linked_cache_folder_stays() {
        let root = tmp("linked");
        let data = root.join("Local").join("FiveM").join("FiveM.app").join("data");
        std::fs::create_dir_all(&data).unwrap();
        let other = root.join("D").join("fivem-cache");
        put(&other.join("big.bin"), 500);
        if !junction(&data.join("server-cache-priv"), &other) {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        let dirs = data_dirs_of(None, Some(&root.join("Local")));
        let found = scan(&dirs);
        assert_eq!((found.bytes, found.dirs.len(), found.links.len()), (0, 0, 1), "{found:?}");
        assert_eq!(clean(&dirs).files, 0);
        assert!(other.join("big.bin").is_file());
        let _ = std::fs::remove_dir(data.join("server-cache-priv"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_fivem_data_folders() {
        let root = tmp("where");
        // FiveM put elsewhere: its own FiveM.app\data and the usual one, both
        let games = root.join("Games").join("FiveM");
        std::fs::create_dir_all(games.join("FiveM.app").join("data")).unwrap();
        let local = root.join("Local");
        std::fs::create_dir_all(local.join("FiveM").join("FiveM.app").join("data")).unwrap();
        let dirs = data_dirs_of(Some(&games.join("FiveM.exe")), Some(&local));
        assert_eq!(dirs.len(), 2);
        // nothing there: nothing
        assert!(data_dirs_of(Some(&root.join("x").join("FiveM.exe")), Some(&root.join("none"))).is_empty());
        // a folder that is not ...\FiveM.app\data is never scanned or cleaned
        let wrong = root.join("data");
        put(&wrong.join("server-cache").join("x.bin"), 10);
        assert_eq!(scan(&[wrong.clone()]), Found::default());
        assert_eq!(clean(&[wrong.clone()]), Cleaned::default());
        assert!(wrong.join("server-cache").join("x.bin").is_file());
        assert!(is_data_dir(Path::new(r"C:\Users\x\AppData\Local\FiveM\FiveM.app\data")));
        assert!(!is_data_dir(Path::new(r"C:\Users\x\AppData\Local\FiveM\FiveM.app")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
