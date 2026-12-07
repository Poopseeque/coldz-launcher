//! 2.12 (Alexander 1.12: «Лаунчер: встроить античит — проверка процессов и т. п.»): while the game runs, the launcher
//! looks at the player's PC once a minute and tells the COLDZ server what it found (README 7п).
//!
//! What it looks at, all from user mode (no kernel driver, nothing is closed, blocked or read from the game's memory):
//!   * programs: exe names, the start of window titles, window classes, optionally the SHA-256 of the exe — known cheat
//!     menus, injectors and loaders, Cheat Engine, debuggers, ReClass;
//!   * drivers: running kernel drivers by service name (Process Hacker / System Informer, Cheat Engine's DBK);
//!   * DLLs in the game process (Toolhelp module list of FiveM_*GTAProcess): known ones by name and unsigned ones from
//!     Temp, Downloads and the Desktop (FiveM's and GTA's own folders are not judged);
//!   * a debugger attached to the game process;
//!   * a see-through top-most window over at least half of the game window from an unsigned program that is not on the
//!     overlay allow list (Discord, Steam, NVIDIA, OBS, ...).
//! What to look for is `anticheat/list.json` (built in) or the newer list the server sends with its answer (the server's
//! `z_anticheat/launcher_list.json`; saved next to settings.json as `anticheat-list.json`): the list changes without a
//! new launcher.
//!
//! The channel: `POST http://<server>/z_anticheat/hello {v, launcher, version, game}` → `{ok, token, key, interval,
//! require, list}`; then every `interval` seconds `POST /z_anticheat/report {p, s}`: `p` is the report as a JSON string
//! (`{t, n, st, game, v, list, f}`: token, number that only grows, "run" | "bye", game running, launcher version, list
//! version, findings), `s` is HMAC-SHA256 of `p` with the session key (the 64 hex characters as the key bytes). The
//! server (`z_anticheat` server/launcher.lua) ties the session to the player by IP, as the nick (nick.rs), and writes a
//! finding as a line of the «Античит» tab with a signal to the team. No kicks and no bans from these: a client cannot be
//! trusted, and an honest PC must never lose the game because of a guess here. The same session is the player's
//! «launcher is open» when the server requires the launcher (off by default).
//!
//! 7.12 (0.9.0): every answer also carries `code`, a one-time session code (24 hex). The launcher keeps it for z_guard in
//! the game, which reads it from 127.0.0.1 (localcode.rs) and sends it to the server: behind a relay everyone has the
//! relay's IP, the code says whose launcher this is. The code goes when the session goes.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

/// Next to the nick: `http://<host>:<port>/z_anticheat` (the resource's HTTP handler).
pub const PATH: &str = "/z_anticheat";
/// The newer list from the server, next to settings.json.
pub const LIST_FILE: &str = "anticheat-list.json";
const BUILT_IN: &str = include_str!("../../anticheat/list.json");
const PROTOCOL: u32 = 1;
/// How often the supervisor looks whether the game runs (the scan itself goes once per `interval`).
const TICK: Duration = Duration::from_secs(5);
/// After «Играть» the launcher keeps its session while FiveM starts (an update, the game data), even with no game yet.
const AFTER_PLAY: Duration = Duration::from_secs(15 * 60);
/// The game appeared and the session is older than this: a fresh one, so the server ties it to the player at connect.
const FRESH_FOR: Duration = Duration::from_secs(10 * 60);
/// The server has no z_anticheat or switched the reports off (404, 405, 503): ask again after this.
const OFF_PAUSE: Duration = Duration::from_secs(10 * 60);
/// No answer to hello: try again after this.
const RETRY: Duration = Duration::from_secs(30);
const INTERVAL_DEFAULT: u64 = 60;
const MAX_FINDINGS: usize = 16;
/// Bytes of a detail (a path): the server keeps 160.
const DETAIL_MAX: usize = 150;
/// Exe files larger than this are not hashed.
const MAX_HASH_BYTES: u64 = 64 << 20;

// ---------------------------------------------------------------- the list

fn yes() -> bool {
    true
}

/// Which checks run. Missing switches are on; `"modules": false` in the server's list turns a check off for everyone.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct ScanSwitches {
    #[serde(default = "yes")]
    pub programs: bool,
    #[serde(default = "yes")]
    pub drivers: bool,
    #[serde(default = "yes")]
    pub modules: bool,
    #[serde(default = "yes")]
    pub debugger: bool,
    #[serde(default = "yes")]
    pub overlays: bool,
    #[serde(default = "yes")]
    pub hashes: bool,
}

impl Default for ScanSwitches {
    fn default() -> Self {
        ScanSwitches { programs: true, drivers: true, modules: true, debugger: true, overlays: true, hashes: true }
    }
}

/// A list where the server's JSON may say `{}` (an empty Lua table) or carry a broken entry: those are skipped.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Array(a) => a.into_iter().filter_map(|x| serde_json::from_value(x).ok()).collect(),
        _ => Vec::new(),
    })
}

fn lenient_one<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Program {
    pub id: String,
    pub name: String,
    /// "cheat" | "tool"
    pub kind: String,
    #[serde(deserialize_with = "lenient")]
    pub exe: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub title: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub class: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub sha256: Vec<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Driver {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(deserialize_with = "lenient")]
    pub service: Vec<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Module {
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "lenient")]
    pub dll: Vec<String>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct List {
    pub version: u32,
    #[serde(deserialize_with = "lenient_one")]
    pub scan: ScanSwitches,
    #[serde(deserialize_with = "lenient")]
    pub programs: Vec<Program>,
    #[serde(deserialize_with = "lenient")]
    pub drivers: Vec<Driver>,
    #[serde(deserialize_with = "lenient")]
    pub modules: Vec<Module>,
    /// Windows of these programs are not judged by title (a browser tab «Cheat Engine tutorial»).
    #[serde(deserialize_with = "lenient")]
    pub title_ignore: Vec<String>,
    /// Overlays that are fine (Discord, Steam, NVIDIA, OBS, ...).
    #[serde(deserialize_with = "lenient")]
    pub overlay_allow: Vec<String>,
    /// Parts of a path where an unsigned DLL in the game is suspect (Temp, Downloads, Desktop).
    #[serde(deserialize_with = "lenient")]
    pub suspect_dirs: Vec<String>,
}

impl List {
    /// A list with a version, or None.
    pub fn parse(text: &str) -> Option<List> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        Self::from_value(&v)
    }

    pub fn from_value(v: &serde_json::Value) -> Option<List> {
        let list: List = serde_json::from_value(v.clone()).ok()?;
        (list.version >= 1).then_some(list)
    }

    pub fn built_in() -> List {
        List::parse(BUILT_IN).unwrap_or_default()
    }
}

// ---------------------------------------------------------------- matching (no Windows calls: tested as is)

/// `*` stands for any part of the name (also none), case does not matter. A pattern of only `*` or an empty one matches
/// nothing: a broken list must not flag every program.
pub fn glob(pattern: &str, name: &str) -> bool {
    if pattern.chars().all(|c| c == '*') {
        return false;
    }
    let p: Vec<char> = pattern.chars().flat_map(char::to_lowercase).collect();
    let n: Vec<char> = name.chars().flat_map(char::to_lowercase).collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ni));
            pi += 1;
        } else if pi < p.len() && p[pi] == n[ni] {
            pi += 1;
            ni += 1;
        } else if let Some((sp, sn)) = star {
            pi = sp + 1;
            ni = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn any_glob(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|p| glob(p, name))
}

/// The window title starts with `prefix` (case does not matter); a prefix shorter than 3 letters means nothing.
pub fn title_starts(title: &str, prefix: &str) -> bool {
    let p: String = prefix.trim().chars().flat_map(char::to_lowercase).collect();
    if p.chars().count() < 3 {
        return false;
    }
    let t: String = title.trim_start().chars().flat_map(char::to_lowercase).collect();
    t.starts_with(&p)
}

/// What the server takes as an id: letters, digits, `.`, `_`, `-`, at most 48.
pub fn clean_id(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(48)
        .collect();
    if out.is_empty() {
        "?".into()
    } else {
        out
    }
}

fn kind_of(kind: &str) -> &'static str {
    if kind.eq_ignore_ascii_case("cheat") {
        "cheat"
    } else {
        "tool"
    }
}

/// The last `max` bytes of `s` on a character boundary («…» in front when cut): the end of a path says the most.
pub fn tail(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut start = s.len() - max + '…'.len_utf8();
    while !s.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &s[start..])
}

/// The user's folder name out of a path: `C:\Users\Вася\Downloads\x.dll` → `C:\Users\<user>\Downloads\x.dll`; also the
/// profile name wherever else it stands as a folder.
pub fn scrub_path(path: &str, user: Option<&str>) -> String {
    let parts: Vec<&str> = path.split('\\').collect();
    let mut out: Vec<&str> = Vec::with_capacity(parts.len());
    let mut after_users = false;
    for part in &parts {
        let is_user = after_users || user.map_or(false, |u| !u.is_empty() && part.to_lowercase() == u.to_lowercase());
        out.push(if is_user && !part.is_empty() { "<user>" } else { part });
        after_users = part.eq_ignore_ascii_case("users") || part.eq_ignore_ascii_case("documents and settings");
    }
    tail(&out.join("\\"), DETAIL_MAX)
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// One finding for the server: kind (cheat | tool | module | debugger | overlay), list id, a name for the team, a detail.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Finding {
    pub k: &'static str,
    pub id: String,
    pub name: String,
    pub d: String,
}

/// One running process (exe name, pid).
#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub exe: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl Rect {
    pub fn area(&self) -> i64 {
        (self.r - self.l).max(0) as i64 * (self.b - self.t).max(0) as i64
    }

    pub fn overlap(&self, o: &Rect) -> i64 {
        let w = (self.r.min(o.r) - self.l.max(o.l)).max(0) as i64;
        let h = (self.b.min(o.b) - self.t.max(o.t)).max(0) as i64;
        w * h
    }
}

/// One visible top-level window.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Window {
    pub pid: u32,
    pub title: String,
    pub class: String,
    pub rect: Rect,
    pub topmost: bool,
    /// WS_EX_LAYERED or WS_EX_TRANSPARENT: drawn see-through, clicks may go through.
    pub see_through: bool,
}

/// Known programs by exe name, window title (not of browsers, editors, messengers: `titleIgnore`) or class, and by
/// SHA-256 (`hash_of(pid)`, only when the list has hashes).
pub fn match_programs(
    list: &List,
    procs: &[Proc],
    windows: &[Window],
    own_pid: u32,
    hash_of: &mut dyn FnMut(u32) -> Option<String>,
) -> Vec<Finding> {
    let exe_of: HashMap<u32, &str> = procs.iter().map(|p| (p.pid, p.exe.as_str())).collect();
    let mut out = Vec::new();
    for prog in &list.programs {
        let by_exe = procs.iter().find(|p| p.pid != own_pid && any_glob(&prog.exe, &p.exe)).map(|p| p.exe.clone());
        let by_window = || {
            windows.iter().find_map(|w| {
                let exe = exe_of.get(&w.pid).copied().unwrap_or("");
                if w.pid == own_pid || any_glob(&list.title_ignore, exe) {
                    return None;
                }
                let hit = prog.title.iter().any(|t| title_starts(&w.title, t))
                    || prog.class.iter().any(|c| !c.is_empty() && c.eq_ignore_ascii_case(&w.class));
                hit.then(|| format!("{exe}: {}", w.title))
            })
        };
        if let Some(d) = by_exe.or_else(by_window) {
            out.push(Finding { k: kind_of(&prog.kind), id: clean_id(&prog.id), name: prog.name.clone(), d: tail(&d, DETAIL_MAX) });
        }
    }
    let hashed: Vec<&Program> = list.programs.iter().filter(|p| !p.sha256.is_empty()).collect();
    if list.scan.hashes && !hashed.is_empty() {
        for p in procs.iter().filter(|p| p.pid != own_pid) {
            let Some(h) = hash_of(p.pid) else { continue };
            for prog in &hashed {
                let id = clean_id(&prog.id);
                if prog.sha256.iter().any(|x| x.eq_ignore_ascii_case(&h)) && !out.iter().any(|f| f.id == id) {
                    out.push(Finding { k: kind_of(&prog.kind), id, name: prog.name.clone(), d: format!("{} (sha256)", p.exe) });
                }
            }
        }
    }
    out
}

/// Running drivers by service name.
pub fn match_drivers(list: &List, services: &[String]) -> Vec<Finding> {
    list.drivers
        .iter()
        .filter_map(|d| {
            let hit = services.iter().find(|s| any_glob(&d.service, s))?;
            Some(Finding { k: kind_of(&d.kind), id: clean_id(&d.id), name: d.name.clone(), d: hit.clone() })
        })
        .collect()
}

/// DLLs of the game process: known ones by name; unsigned ones from a suspect folder (`own(path)`: FiveM's and GTA's own
/// folders are not judged; `signed(path)`: WinVerifyTrust).
pub fn match_modules(
    list: &List,
    modules: &[String],
    own: &dyn Fn(&str) -> bool,
    signed: &mut dyn FnMut(&str) -> bool,
    user: Option<&str>,
) -> Vec<Finding> {
    let dirs: Vec<String> = list.suspect_dirs.iter().map(|d| d.to_lowercase()).filter(|d| d.len() >= 3).collect();
    let mut out = Vec::new();
    for path in modules {
        let file = file_name(path);
        if let Some(m) = list.modules.iter().find(|m| any_glob(&m.dll, file)) {
            out.push(Finding { k: "module", id: clean_id(&m.id), name: m.name.clone(), d: scrub_path(path, user) });
            continue;
        }
        let low = path.to_lowercase();
        if dirs.iter().any(|d| low.contains(d.as_str())) && !own(path) && !signed(path) {
            out.push(Finding { k: "module", id: "unsigned_dll".into(), name: file.to_string(), d: scrub_path(path, user) });
        }
    }
    out
}

/// See-through top-most windows over at least half of the game window, from programs not on the allow list and not
/// trusted (`trusted(pid)`: signed, or Windows' own).
pub fn match_overlays(
    list: &List,
    game_pid: u32,
    windows: &[Window],
    procs: &[Proc],
    own_pid: u32,
    trusted: &mut dyn FnMut(u32) -> bool,
) -> Vec<Finding> {
    let Some(game) = windows.iter().filter(|w| w.pid == game_pid).max_by_key(|w| w.rect.area()) else {
        return Vec::new();
    };
    let area = game.rect.area();
    if area < 200 * 200 {
        return Vec::new();
    }
    let exe_of: HashMap<u32, &str> = procs.iter().map(|p| (p.pid, p.exe.as_str())).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for w in windows {
        if w.pid == game_pid || w.pid == own_pid || !w.topmost || !w.see_through || w.rect.overlap(&game.rect) * 2 < area {
            continue;
        }
        let exe = exe_of.get(&w.pid).copied().unwrap_or("?");
        if any_glob(&list.overlay_allow, exe) || !seen.insert(w.pid) || trusted(w.pid) {
            continue;
        }
        let d = format!("{} | {}", w.class, w.title);
        out.push(Finding { k: "overlay", id: clean_id(exe), name: exe.to_string(), d: tail(d.trim_end_matches(" | "), DETAIL_MAX) });
    }
    out
}

/// Repeats out, at most MAX_FINDINGS.
fn tidy(mut all: Vec<Finding>) -> Vec<Finding> {
    let mut seen = HashSet::new();
    all.retain(|f| seen.insert((f.k, f.id.clone(), f.name.clone())));
    all.truncate(MAX_FINDINGS);
    all
}

// ---------------------------------------------------------------- the PC (Windows)

/// Caches by file (path, size, time): WinVerifyTrust and SHA-256 are not cheap, the same files come every minute.
fn file_key(path: &str) -> Option<String> {
    let m = std::fs::metadata(path).ok()?;
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Some(format!("{}|{}|{}", path.to_lowercase(), m.len(), t))
}

fn cached<T: Clone>(cache: &'static OnceLock<Mutex<HashMap<String, T>>>, key: String, make: impl FnOnce() -> T) -> T {
    let map = cache.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = map.lock().ok().and_then(|m| m.get(&key).cloned()) {
        return v;
    }
    let v = make();
    if let Ok(mut m) = map.lock() {
        if m.len() > 4096 {
            m.clear();
        }
        m.insert(key, v.clone());
    }
    v
}

/// The file is Windows' own (under %WINDIR% or the Store's WindowsApps): not judged (catalog-signed files do not
/// carry an embedded signature that WinVerifyTrust sees this way).
fn system_file(path: &str) -> bool {
    let low = path.to_lowercase();
    let win = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    (!win.is_empty() && low.starts_with(&format!("{}\\", win.trim_end_matches('\\')))) || low.contains(r"\windowsapps\")
}

#[cfg(windows)]
fn signed(path: &str) -> bool {
    static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    if system_file(path) {
        return true;
    }
    let Some(key) = file_key(path) else { return true };
    cached(&CACHE, key, || crate::fivem::signature_verifies(std::path::Path::new(path)))
}

fn sha256_file(path: &str) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    Some(hex(ctx.finish().as_ref()))
}

fn hash_of_pid(pid: u32) -> Option<String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let path = crate::running::exe_path(pid)?.display().to_string();
    if system_file(&path) || std::fs::metadata(&path).map_or(true, |m| m.len() > MAX_HASH_BYTES) {
        return None;
    }
    let key = file_key(&path)?;
    cached(&CACHE, key, || sha256_file(&path))
}

/// Visible, not minimized top-level windows.
#[cfg(windows)]
pub fn windows_now() -> Vec<Window> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam as *mut Vec<Window>);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 || out.len() > 4000 {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut text = [0u16; 256];
        let n = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32).clamp(0, text.len() as i32) as usize;
        let mut class = [0u16; 128];
        let m = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32).clamp(0, class.len() as i32) as usize;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        out.push(Window {
            pid,
            title: String::from_utf16_lossy(&text[..n]),
            class: String::from_utf16_lossy(&class[..m]),
            rect: Rect { l: r.left, t: r.top, r: r.right, b: r.bottom },
            topmost: ex & WS_EX_TOPMOST != 0,
            see_through: ex & (WS_EX_LAYERED | WS_EX_TRANSPARENT) != 0,
        });
        1
    }

    let mut out: Vec<Window> = Vec::new();
    unsafe {
        EnumWindows(Some(collect), &mut out as *mut Vec<Window> as LPARAM);
    }
    out
}

#[cfg(windows)]
fn wide_str(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let mut n = 0usize;
        while n < 1024 && *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// Service names of the running kernel drivers (an ordinary user may list them).
#[cfg(windows)]
pub fn drivers_now() -> Vec<String> {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_MORE_DATA};
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, EnumServicesStatusExW, OpenSCManagerW, ENUM_SERVICE_STATUS_PROCESSW, SC_ENUM_PROCESS_INFO,
        SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE, SERVICE_DRIVER,
    };
    let mut out = Vec::new();
    unsafe {
        let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_ENUMERATE_SERVICE);
        if scm.is_null() {
            return out;
        }
        // u64: the entries hold pointers, the buffer must be aligned for them
        let mut buf: Vec<u64> = vec![0; 16 * 1024];
        let mut resume = 0u32;
        for _ in 0..16 {
            let (mut needed, mut count) = (0u32, 0u32);
            let ok = EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_DRIVER,
                SERVICE_ACTIVE,
                buf.as_mut_ptr().cast(),
                (buf.len() * 8) as u32,
                &mut needed,
                &mut count,
                &mut resume,
                std::ptr::null(),
            );
            let more = ok == 0 && GetLastError() == ERROR_MORE_DATA;
            let items = std::slice::from_raw_parts(buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(), count as usize);
            out.extend(items.iter().map(|it| wide_str(it.lpServiceName)));
            if !more {
                break;
            }
            if needed as usize > buf.len() * 8 {
                buf = vec![0; (needed as usize).div_ceil(8)];
            }
        }
        CloseServiceHandle(scm);
    }
    out
}

/// Full paths of the DLLs in a process. None: no access (FiveM run as administrator) or it is gone.
#[cfg(windows)]
pub fn modules_of(pid: u32) -> Option<Vec<String>> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_BAD_LENGTH, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
    };
    unsafe {
        let mut snap = INVALID_HANDLE_VALUE;
        for _ in 0..3 {
            snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
            if snap != INVALID_HANDLE_VALUE || GetLastError() != ERROR_BAD_LENGTH {
                break;
            }
        }
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: MODULEENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
        let mut out = Vec::new();
        let mut ok = Module32FirstW(snap, &mut e);
        while ok != 0 && out.len() < 4000 {
            let len = e.szExePath.iter().position(|&c| c == 0).unwrap_or(e.szExePath.len());
            out.push(String::from_utf16_lossy(&e.szExePath[..len]));
            ok = Module32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        Some(out)
    }
}

/// A debugger is attached to the process. None: no access.
#[cfg(windows)]
pub fn debugged(pid: u32) -> Option<bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL};
    use windows_sys::Win32::System::Diagnostics::Debug::CheckRemoteDebuggerPresent;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut on: BOOL = 0;
        let ok = CheckRemoteDebuggerPresent(h, &mut on) != 0;
        CloseHandle(h);
        ok.then_some(on != 0)
    }
}

/// FiveM's own folder (`...\FiveM.app`) and GTA V's (a folder with GTA5.exe): their DLLs are not judged by folder.
fn own_dirs(game_exe: Option<PathBuf>, modules: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(exe) = game_exe {
        let app = exe.ancestors().find(|a| a.file_name().map_or(false, |n| n.eq_ignore_ascii_case("FiveM.app")));
        if let Some(dir) = app.or_else(|| exe.parent()) {
            out.push(format!("{}\\", dir.display().to_string().to_lowercase().trim_end_matches('\\')));
        }
    }
    let mut looked = HashSet::new();
    for m in modules {
        let Some(dir) = std::path::Path::new(m).parent() else { continue };
        let key = dir.display().to_string().to_lowercase();
        if looked.insert(key.clone())
            && ["GTA5.exe", "PlayGTAV.exe", "GTA5_Enhanced.exe"].iter().any(|f| dir.join(f).is_file())
        {
            out.push(format!("{}\\", key.trim_end_matches('\\')));
        }
    }
    out
}

/// One look at the PC. `procs` from running::processes(), `game` the game process.
#[cfg(windows)]
pub fn scan(list: &List, procs: &[Proc], game: Option<u32>) -> Vec<Finding> {
    let own = std::process::id();
    let user = std::env::var("USERNAME").ok();
    let mut all = Vec::new();
    let windows = if list.scan.programs || list.scan.overlays { windows_now() } else { Vec::new() };
    if list.scan.programs {
        all.extend(match_programs(list, procs, &windows, own, &mut hash_of_pid));
    }
    if list.scan.drivers && !list.drivers.is_empty() {
        all.extend(match_drivers(list, &drivers_now()));
    }
    if let Some(pid) = game {
        if list.scan.modules {
            if let Some(mods) = modules_of(pid) {
                let dirs = own_dirs(crate::running::exe_path(pid), &mods);
                let is_own = |p: &str| {
                    let low = p.to_lowercase();
                    dirs.iter().any(|d| low.starts_with(d.as_str()))
                };
                all.extend(match_modules(list, &mods, &is_own, &mut |p: &str| signed(p), user.as_deref()));
            }
        }
        if list.scan.debugger && debugged(pid) == Some(true) {
            all.push(Finding { k: "debugger", id: "remote_debugger".into(), name: "Отладчик подключён к игре".into(), d: String::new() });
        }
        if list.scan.overlays {
            let mut trusted = |p: u32| crate::running::exe_path(p).map_or(true, |path| signed(&path.display().to_string()));
            all.extend(match_overlays(list, pid, &windows, procs, own, &mut trusted));
        }
    }
    tidy(all)
}

#[cfg(not(windows))]
pub fn scan(_list: &List, _procs: &[Proc], _game: Option<u32>) -> Vec<Finding> {
    Vec::new()
}

/// Running processes and the game among them (FiveM_*GTAProcess).
fn processes_now() -> (Vec<Proc>, Option<u32>) {
    let procs: Vec<Proc> = crate::running::processes().into_iter().map(|p| Proc { pid: p.pid, exe: p.exe }).collect();
    let game = procs.iter().find(|p| crate::running::is_game(&p.exe)).map(|p| p.pid);
    (procs, game)
}

// ---------------------------------------------------------------- the channel

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// HMAC-SHA256 of the report with the session key (the key's text as bytes), hex: as `hmac.hmac(key, p)` on the server.
pub fn sign(key: &str, payload: &str) -> String {
    let k = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key.as_bytes());
    hex(ring::hmac::sign(&k, payload.as_bytes()).as_ref())
}

#[derive(Serialize)]
struct Payload<'a> {
    t: &'a str,
    n: u64,
    st: &'a str,
    game: bool,
    v: &'a str,
    list: u32,
    f: &'a [Finding],
}

/// The report text that gets signed: `{"t","n","st","game","v","list","f"}`.
pub fn payload(token: &str, n: u64, bye: bool, game: bool, list: u32, findings: &[Finding]) -> String {
    serde_json::to_string(&Payload {
        t: token,
        n,
        st: if bye { "bye" } else { "run" },
        game,
        v: env!("CARGO_PKG_VERSION"),
        list,
        f: findings,
    })
    .unwrap_or_default()
}

#[derive(Debug, Clone)]
pub struct Session {
    pub base: String,
    pub token: String,
    pub key: String,
    pub seq: u64,
    pub interval: Duration,
    pub started: Instant,
    pub last: Option<Instant>,
    pub saw_game: bool,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Taken.
    Ok,
    /// Token old or not ours, signature or number refused: a new session.
    Renew,
    /// The server does not take reports (no z_anticheat, switched off).
    Pause(Duration),
    /// No answer or too often: next time.
    Retry,
}

fn interval_of(v: &serde_json::Value) -> Option<Duration> {
    v.get("interval").and_then(|x| x.as_u64()).map(|s| Duration::from_secs(s.clamp(20, 600)))
}

/// The session code from an answer: 24 hex characters, anything else is not taken.
fn code_of(v: &serde_json::Value) -> Option<String> {
    v.get("code").and_then(|x| x.as_str()).filter(|c| c.len() == 24 && c.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_lowercase)
}

fn set_code(code: Option<String>) {
    if let Ok(mut g) = state().code.lock() {
        *g = code;
    }
}

/// The current one-time session code for z_guard (localcode.rs), None without a session.
pub fn session_code() -> Option<String> {
    state().code.lock().ok().and_then(|g| g.clone())
}

/// What every answer may carry: `require`, the session code and a newer list.
fn take_answer(v: &serde_json::Value) {
    if let Some(r) = v.get("require").and_then(|x| x.as_bool()) {
        state().require.store(r, Ordering::Relaxed);
    }
    if let Some(c) = code_of(v) {
        set_code(Some(c));
    }
    if let Some(l) = v.get("list") {
        offer_list(l);
    }
}

fn status_outcome(code: u16) -> Outcome {
    match code {
        200 => Outcome::Ok,
        401 | 403 | 409 => Outcome::Renew,
        404 | 405 | 501 | 503 => Outcome::Pause(OFF_PAUSE),
        _ => Outcome::Retry,
    }
}

/// `POST <base>/hello`: a new session.
pub async fn hello(client: &reqwest::Client, base: &str, launcher_id: &str, game: bool) -> Result<Session, Outcome> {
    let body = serde_json::json!({ "v": PROTOCOL, "launcher": launcher_id, "version": env!("CARGO_PKG_VERSION"), "game": game });
    let resp = client.post(format!("{base}/hello")).json(&body).send().await.map_err(|_| Outcome::Retry)?;
    let code = resp.status().as_u16();
    if code != 200 {
        return Err(match status_outcome(code) {
            Outcome::Renew | Outcome::Ok => Outcome::Retry,
            other => other,
        });
    }
    let v: serde_json::Value = resp.json().await.map_err(|_| Outcome::Retry)?;
    let token = v.get("token").and_then(|x| x.as_str()).unwrap_or("");
    let key = v.get("key").and_then(|x| x.as_str()).unwrap_or("");
    if token.is_empty() || token.len() > 200 || key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Outcome::Retry);
    }
    take_answer(&v);
    Ok(Session {
        base: base.to_string(),
        token: token.to_string(),
        key: key.to_string(),
        seq: 0,
        interval: interval_of(&v).unwrap_or(Duration::from_secs(INTERVAL_DEFAULT)),
        started: Instant::now(),
        last: None,
        saw_game: game,
    })
}

/// `POST <base>/report {p, s}`.
pub async fn report(client: &reqwest::Client, s: &mut Session, bye: bool, game: bool, findings: &[Finding]) -> Outcome {
    s.seq += 1;
    s.last = Some(Instant::now());
    let list_version = state().list.read().map_or(0, |l| l.version);
    let p = payload(&s.token, s.seq, bye, game, list_version, findings);
    let body = serde_json::json!({ "p": p, "s": sign(&s.key, &p) });
    let Ok(resp) = client.post(format!("{}/report", s.base)).json(&body).send().await else {
        return Outcome::Retry;
    };
    let outcome = status_outcome(resp.status().as_u16());
    if outcome == Outcome::Ok {
        if let Ok(v) = resp.json::<serde_json::Value>().await {
            if let Some(i) = interval_of(&v) {
                s.interval = i;
            }
            take_answer(&v);
        }
    }
    outcome
}

// ---------------------------------------------------------------- the supervisor

struct State {
    session: tokio::sync::Mutex<Option<Session>>,
    require: AtomicBool,
    code: Mutex<Option<String>>,
    played: Mutex<Option<Instant>>,
    pause_until: Mutex<Option<Instant>>,
    list: RwLock<List>,
    list_path: Mutex<Option<PathBuf>>,
    nudge: tokio::sync::Notify,
}

fn state() -> &'static State {
    static STATE: OnceLock<State> = OnceLock::new();
    STATE.get_or_init(|| State {
        session: tokio::sync::Mutex::new(None),
        require: AtomicBool::new(false),
        code: Mutex::new(None),
        played: Mutex::new(None),
        pause_until: Mutex::new(None),
        list: RwLock::new(List::built_in()),
        list_path: Mutex::new(None),
        nudge: tokio::sync::Notify::new(),
    })
}

/// The list to use: the built-in one, or the saved one from the server when newer.
pub fn init(list_path: Option<PathBuf>) {
    if let Some(saved) = list_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| List::parse(&t)) {
        if let Ok(mut l) = state().list.write() {
            if saved.version > l.version {
                *l = saved;
            }
        }
    }
    if let Ok(mut p) = state().list_path.lock() {
        *p = list_path;
    }
}

/// A list from the server: taken (and saved) only when newer.
fn offer_list(v: &serde_json::Value) {
    let Some(new) = List::from_value(v) else { return };
    let Ok(mut l) = state().list.write() else { return };
    if new.version <= l.version {
        return;
    }
    *l = new;
    drop(l);
    if let Some(path) = state().list_path.lock().ok().and_then(|p| p.clone()) {
        if let Ok(text) = serde_json::to_string_pretty(v) {
            let _ = std::fs::write(path, text);
        }
    }
}

/// The server requires the launcher to stay open while playing (from its last answer).
pub fn required() -> bool {
    state().require.load(Ordering::Relaxed)
}

fn paused() -> bool {
    state().pause_until.lock().ok().and_then(|g| *g).map_or(false, |t| Instant::now() < t)
}

fn pause(for_: Duration) {
    if let Ok(mut g) = state().pause_until.lock() {
        *g = Some(Instant::now() + for_);
    }
}

fn played_recently() -> bool {
    state().played.lock().ok().and_then(|g| *g).map_or(false, |t| t.elapsed() < AFTER_PLAY)
}

/// «Играть» (play): keep a session while FiveM starts, look right away.
pub fn mark_played() {
    if let Ok(mut g) = state().played.lock() {
        *g = Some(Instant::now());
    }
    state().nudge.notify_one();
}

/// «Играть», the nick reached the server: a session at once (so the server already knows the launcher when the player
/// connects, and the window knows whether to say «keep the launcher open»).
pub async fn played(client: &reqwest::Client, base: &str, launcher_id: &str) {
    mark_played();
    let mut guard = state().session.lock().await;
    if guard.as_ref().map_or(false, |s| s.base == base) || paused() {
        return;
    }
    let game = tokio::task::spawn_blocking(processes_now).await.map_or(false, |(_, g)| g.is_some());
    match hello(client, base, launcher_id, game).await {
        Ok(s) => *guard = Some(s),
        Err(Outcome::Pause(d)) => pause(d),
        Err(_) => {}
    }
}

/// Runs for the whole life of the launcher: while the game runs (or FiveM is starting after «Играть»), a report every
/// `interval`; when the game is gone, «bye» and the session ends. `base()` — where the server is now (None: no address);
/// `launcher_id()` — this install's id (settings.json).
pub async fn run<B, BF, I>(client: reqwest::Client, base: B, launcher_id: I)
where
    B: Fn() -> BF,
    BF: std::future::Future<Output = Option<String>>,
    I: Fn() -> String,
{
    loop {
        tokio::select! {
            _ = tokio::time::sleep(TICK) => {}
            _ = state().nudge.notified() => {}
        }
        let Ok((procs, game_pid)) = tokio::task::spawn_blocking(processes_now).await else { continue };
        let game = game_pid.is_some();
        let mut guard = state().session.lock().await;
        if !game && !played_recently() {
            if let Some(mut s) = guard.take() {
                if s.saw_game {
                    let _ = report(&client, &mut s, true, false, &[]).await;
                }
                set_code(None);
            }
            continue;
        }
        if paused() {
            continue;
        }
        // a session made long before the game appeared: a fresh one, the server ties it to the player at connect
        if game && guard.as_ref().map_or(false, |s| !s.saw_game && s.started.elapsed() > FRESH_FOR) {
            *guard = None;
        }
        let due = guard.as_ref().map_or(true, |s| s.last.map_or(true, |t| t.elapsed() >= s.interval));
        if !due {
            continue;
        }
        let Some(base_now) = base().await else { continue };
        if guard.as_ref().map_or(true, |s| s.base != base_now) {
            match hello(&client, &base_now, &launcher_id(), game).await {
                Ok(s) => *guard = Some(s),
                Err(Outcome::Pause(d)) => {
                    pause(d);
                    continue;
                }
                Err(_) => {
                    pause(RETRY);
                    continue;
                }
            }
        }
        let Some(s) = guard.as_mut() else { continue };
        s.saw_game |= game;
        let list = state().list.read().map(|l| l.clone()).unwrap_or_default();
        let findings = tokio::task::spawn_blocking(move || scan(&list, &procs, game_pid)).await.unwrap_or_default();
        match report(&client, s, false, game, &findings).await {
            Outcome::Ok | Outcome::Retry => {}
            Outcome::Renew => {
                *guard = None;
                set_code(None);
            }
            Outcome::Pause(d) => {
                *guard = None;
                set_code(None);
                pause(d);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The same example as tests/z_anticheat/launcher_0212_spec.lua on the server (hmac.hmac(key, p)).
    const KEY: &str = "5f2b1d0c9e8a7b6c5d4e3f2a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b2c";
    const P: &str = r#"{"t":"0123456789abcdef0123456789abcdef.1796000000.00112233445566778899aabbccddeeff","n":1,"st":"run","game":true,"list":1,"f":[{"k":"tool","id":"cheatengine","name":"Cheat Engine","d":"cheatengine-x86_64.exe"}]}"#;

    #[test]
    fn the_session_code_from_an_answer() {
        let ok = serde_json::json!({ "code": "0123456789ABCDEF01234567" });
        assert_eq!(code_of(&ok).as_deref(), Some("0123456789abcdef01234567"));
        for bad in [serde_json::json!({ "code": "short" }), serde_json::json!({ "code": "zz23456789abcdef01234567" }),
            serde_json::json!({ "code": 5 }), serde_json::json!({})] {
            assert_eq!(code_of(&bad), None);
        }
    }

    #[test]
    fn same_signature_as_the_server() {
        assert_eq!(sign(KEY, P), "edc47c454cb54bd4964942ad037ce9c7947008416ad31d0c7ab69d5247c86083");
        // RFC 4231, case 2
        assert_eq!(sign("Jefe", "what do ya want for nothing?"), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn the_report_text() {
        let f = vec![Finding { k: "tool", id: "cheatengine".into(), name: "Cheat Engine".into(), d: "cheatengine-x86_64.exe".into() }];
        let p = payload("tok", 7, false, true, 3, &f);
        let v: serde_json::Value = serde_json::from_str(&p).unwrap();
        assert_eq!(v["t"], "tok");
        assert_eq!(v["n"], 7);
        assert_eq!(v["st"], "run");
        assert_eq!(v["game"], true);
        assert_eq!(v["v"], env!("CARGO_PKG_VERSION"));
        assert_eq!(v["list"], 3);
        assert_eq!(v["f"][0]["k"], "tool");
        assert!(p.starts_with(r#"{"t":"tok","n":7,"st":"run","game":true,"v":"#));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&payload("t", 8, true, false, 1, &[])).unwrap()["st"], "bye");
    }

    #[test]
    fn the_built_in_list() {
        let l = List::built_in();
        assert!(l.version >= 1);
        assert_eq!(l.scan, ScanSwitches::default());
        assert!(l.programs.len() >= 10 && l.drivers.len() >= 2 && l.modules.len() >= 2);
        let names = ["cheatengine", "x64dbg", "extremeinjector", "kdmapper", "eulen", "redengine"];
        for n in names {
            assert!(l.programs.iter().any(|p| p.id == n), "{n}");
        }
        for p in &l.programs {
            assert_eq!(clean_id(&p.id), p.id, "{}", p.id);
            assert!(p.kind == "cheat" || p.kind == "tool", "{}", p.id);
            assert!(!p.exe.is_empty() || !p.title.is_empty(), "{}", p.id);
            for g in p.exe.iter() {
                assert!(!g.chars().all(|c| c == '*'), "{}", p.id);
            }
        }
        assert!(l.drivers.iter().any(|d| d.service.iter().any(|s| glob(s, "KProcessHacker3"))));
        assert!(l.overlay_allow.iter().any(|a| glob(a, "Discord.exe")));
        assert!(l.title_ignore.iter().any(|a| glob(a, "chrome.exe")));
        assert!(l.suspect_dirs.iter().any(|d| d.contains("downloads")));
    }

    #[test]
    fn a_list_from_the_server_may_be_odd() {
        // {} instead of [] (an empty Lua table), a broken entry, a broken scan: the rest stays
        let l = List::parse(r#"{"version":2,"programs":{},"drivers":[{"id":"x","service":["a*"]},5,{"service":"nope"}],"scan":5,"modules":[{"id":"m","dll":["x.dll",7]}]}"#).unwrap();
        assert_eq!(l.version, 2);
        assert!(l.programs.is_empty());
        assert_eq!(l.drivers.len(), 2);
        assert_eq!(l.drivers[0].service, vec!["a*".to_string()]);
        assert!(l.drivers[1].service.is_empty());
        assert_eq!(l.modules[0].dll, vec!["x.dll".to_string()]);
        assert_eq!(l.scan, ScanSwitches::default());
        let off = List::parse(r#"{"version":3,"scan":{"modules":false}}"#).unwrap();
        assert!(!off.scan.modules && off.scan.programs && off.scan.overlays);
        assert!(List::parse(r#"{"version":0}"#).is_none());
        assert!(List::parse("not json").is_none());
    }

    #[test]
    fn names_with_a_star() {
        assert!(glob("cheatengine*.exe", "cheatengine-x86_64.exe"));
        assert!(glob("cheatengine*.exe", "CheatEngine.exe"));
        assert!(!glob("cheatengine*.exe", "cheatengine-x86_64.dll"));
        assert!(glob("speedhack-*.dll", "speedhack-x86_64.dll"));
        assert!(glob("*hack*", "kprocesshacker3"));
        assert!(glob("dbk64", "DBK64"));
        assert!(!glob("dbk64", "dbk64x"));
        assert!(glob("extreme injector*.exe", "Extreme Injector v3.exe"));
        assert!(glob("ksysteminformer*", "KSystemInformer"));
        assert!(!glob("*", "anything.exe"));
        assert!(!glob("", "anything.exe"));
        assert!(!glob("**", "x"));
        assert!(glob("a*b*c", "aXXbYYc") && !glob("a*b*c", "aXXbYY"));
        assert!(glob("загрузчик*.exe", "Загрузчик-1.exe"));
        assert!(title_starts("Cheat Engine 7.5", "Cheat Engine"));
        assert!(title_starts("  cheat engine", "CHEAT ENGINE"));
        assert!(!title_starts("My Cheat Engine notes", "Cheat Engine"));
        assert!(!title_starts("Ex", "Ex"));
    }

    fn p(pid: u32, exe: &str) -> Proc {
        Proc { pid, exe: exe.into() }
    }

    fn w(pid: u32, title: &str) -> Window {
        Window { pid, title: title.into(), ..Default::default() }
    }

    #[test]
    fn known_programs() {
        let l = List::built_in();
        let procs = vec![p(10, "cheatengine-x86_64-SSE4-AVX2.exe"), p(11, "chrome.exe"), p(12, "notes.exe"), p(13, "x64dbg.exe")];
        let windows = vec![w(11, "Cheat Engine tutorial - YouTube"), w(12, "Eulen loader"), w(13, "x64dbg")];
        let mut none = |_: u32| None;
        let f = match_programs(&l, &procs, &windows, 99, &mut none);
        let ids: Vec<&str> = f.iter().map(|x| x.id.as_str()).collect();
        assert!(ids.contains(&"cheatengine") && ids.contains(&"x64dbg") && ids.contains(&"eulen"), "{ids:?}");
        let ce = f.iter().find(|x| x.id == "cheatengine").unwrap();
        assert_eq!((ce.k, ce.d.as_str()), ("tool", "cheatengine-x86_64-SSE4-AVX2.exe"));
        let eulen = f.iter().find(|x| x.id == "eulen").unwrap();
        assert_eq!((eulen.k, eulen.d.as_str()), ("cheat", "notes.exe: Eulen loader"));
        // a browser tab with the name: not judged; our own window neither
        let f = match_programs(&l, &[p(11, "chrome.exe"), p(99, "coldz-launcher.exe")], &[w(11, "Cheat Engine 7.5 - Google"), w(99, "Cheat Engine")], 99, &mut none);
        assert!(f.is_empty(), "{f:?}");
        // by hash, only when the list has hashes
        let mut l2 = l.clone();
        l2.programs.push(Program { id: "menu_x".into(), name: "Menu X".into(), kind: "cheat".into(), sha256: vec!["AB".repeat(32)], ..Default::default() });
        let mut hashes = |pid: u32| (pid == 12).then(|| "ab".repeat(32));
        let f = match_programs(&l2, &procs[1..3], &[], 99, &mut hashes);
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].id.as_str(), f[0].d.as_str()), ("menu_x", "notes.exe (sha256)"));
        l2.scan.hashes = false;
        assert!(match_programs(&l2, &procs[1..3], &[], 99, &mut hashes).is_empty());
    }

    #[test]
    fn running_drivers() {
        let l = List::built_in();
        let f = match_drivers(&l, &["Tcpip".into(), "KProcessHacker3".into(), "CEDRIVER73".into()]);
        let ids: Vec<&str> = f.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, vec!["kprocesshacker", "cheatengine_driver"]);
        assert_eq!(f[0].k, "tool");
        assert!(match_drivers(&l, &["Tcpip".into(), "nvlddmkm".into()]).is_empty());
    }

    #[test]
    fn dlls_in_the_game() {
        let l = List::built_in();
        let mods: Vec<String> = [
            r"C:\Users\Вася\AppData\Local\FiveM\FiveM.app\citizen-resources-core.dll",
            r"C:\Windows\System32\kernel32.dll",
            r"C:\Users\Вася\Downloads\speedhack-x86_64.dll",
            r"C:\Users\Вася\Downloads\menu.dll",
            r"C:\Users\Вася\Desktop\signed.dll",
            r"C:\Users\Вася\Desktop\FiveM\FiveM.app\plugins\reshade.dll",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let own = |p: &str| p.to_lowercase().starts_with(r"c:\users\вася\desktop\fivem\fivem.app\");
        let mut signed = |p: &str| p.ends_with("signed.dll");
        let f = match_modules(&l, &mods, &own, &mut signed, Some("Вася"));
        assert_eq!(f.len(), 2, "{f:?}");
        assert_eq!((f[0].k, f[0].id.as_str()), ("module", "cheatengine_dll"));
        assert_eq!(f[0].d, r"C:\Users\<user>\Downloads\speedhack-x86_64.dll");
        assert_eq!((f[1].id.as_str(), f[1].name.as_str()), ("unsigned_dll", "menu.dll"));
        assert_eq!(f[1].d, r"C:\Users\<user>\Downloads\menu.dll");
    }

    #[test]
    fn paths_without_the_name() {
        assert_eq!(scrub_path(r"C:\Users\Petya\Desktop\x.dll", None), r"C:\Users\<user>\Desktop\x.dll");
        assert_eq!(scrub_path(r"D:\Petya\Games\x.dll", Some("petya")), r"D:\<user>\Games\x.dll");
        assert_eq!(scrub_path(r"D:\Games\x.dll", Some("Petya")), r"D:\Games\x.dll");
        let long = format!(r"C:\Users\Вася\{}\x.dll", "очень-длинная-папка".repeat(20));
        let s = scrub_path(&long, None);
        assert!(s.len() <= DETAIL_MAX && s.starts_with('…') && s.ends_with(r"\x.dll"), "{s}");
        assert_eq!(tail("abc", 10), "abc");
    }

    fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect {
        Rect { l, t, r, b }
    }

    #[test]
    fn windows_over_the_game() {
        let l = List::built_in();
        let game = Window { pid: 5, title: "FiveM".into(), class: "grcWindow".into(), rect: rect(0, 0, 1920, 1080), ..Default::default() };
        let over = |pid: u32, r: Rect| Window { pid, title: "x".into(), class: "C".into(), rect: r, topmost: true, see_through: true };
        let procs = vec![p(5, "FiveM_b3258_GTAProcess.exe"), p(6, "esp.exe"), p(7, "Discord.exe"), p(8, "small.exe"), p(9, "signed.exe")];
        let windows = vec![
            game.clone(),
            over(6, rect(0, 0, 1920, 1080)),
            over(7, rect(0, 0, 1920, 1080)),
            over(8, rect(0, 0, 300, 300)),
            over(9, rect(0, 0, 1920, 1080)),
            Window { topmost: false, ..over(6, rect(0, 0, 1920, 1080)) },
        ];
        let mut trusted = |pid: u32| pid == 9;
        let f = match_overlays(&l, 5, &windows, &procs, 99, &mut trusted);
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!((f[0].k, f[0].id.as_str(), f[0].name.as_str(), f[0].d.as_str()), ("overlay", "esp.exe", "esp.exe", "C | x"));
        // no game window: nothing
        assert!(match_overlays(&l, 42, &windows, &procs, 99, &mut trusted).is_empty());
        assert_eq!(rect(0, 0, 10, 10).overlap(&rect(5, 5, 20, 20)), 25);
        assert_eq!(rect(0, 0, 10, 10).overlap(&rect(20, 20, 30, 30)), 0);
    }

    #[test]
    fn at_most_sixteen_without_repeats() {
        let one = Finding { k: "cheat", id: "a".into(), name: "A".into(), d: String::new() };
        let mut all = vec![one.clone(), one.clone()];
        for i in 0..30 {
            all.push(Finding { id: format!("x{i}"), ..one.clone() });
        }
        let t = tidy(all);
        assert_eq!(t.len(), MAX_FINDINGS);
        assert_eq!(t.iter().filter(|f| f.id == "a").count(), 1);
        assert_eq!(clean_id("Évil Menu!.exe"), "vilmenu.exe");
        assert_eq!(clean_id("!!!"), "?");
    }

    /// A server that answers `replies` in turn and hands back each request (head and body).
    async fn fake_server(replies: Vec<(u16, String)>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let mut seen = Vec::new();
            for (status, body) in replies {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = sock.read(&mut buf).await.unwrap();
                    req.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&req).to_string();
                    if let Some(head_end) = text.find("\r\n\r\n") {
                        let len = text[..head_end]
                            .lines()
                            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                            .unwrap_or(0);
                        if req.len() >= head_end + 4 + len {
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(reply.as_bytes()).await.unwrap();
                seen.push(String::from_utf8_lossy(&req).to_string());
            }
            seen
        });
        (format!("http://127.0.0.1:{}{PATH}", addr.port()), task)
    }

    fn body_of(req: &str) -> serde_json::Value {
        serde_json::from_str(&req[req.find("\r\n\r\n").unwrap() + 4..]).unwrap()
    }

    #[test]
    fn hello_then_a_signed_report() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let key = "a".repeat(64);
            let hello_reply = format!(r#"{{"ok":true,"token":"tok.1.sig","key":"{key}","interval":45,"require":true,"list":{{"version":1}}}}"#);
            let (base, server) = fake_server(vec![
                (200, hello_reply),
                (200, r#"{"ok":true,"bound":true,"interval":90,"require":false}"#.into()),
                (401, r#"{"ok":false,"reason":"token"}"#.into()),
                (503, r#"{"ok":false,"reason":"off"}"#.into()),
            ])
            .await;
            let client = reqwest::Client::new();
            let mut s = hello(&client, &base, "launcher-1", true).await.unwrap();
            assert_eq!((s.token.as_str(), s.interval, s.seq, s.saw_game), ("tok.1.sig", Duration::from_secs(45), 0, true));
            assert!(required());
            let f = vec![Finding { k: "cheat", id: "eulen".into(), name: "Eulen".into(), d: "eulen.exe".into() }];
            assert_eq!(report(&client, &mut s, false, true, &f).await, Outcome::Ok);
            assert_eq!((s.seq, s.interval), (1, Duration::from_secs(90)));
            assert!(!required());
            assert_eq!(report(&client, &mut s, false, true, &[]).await, Outcome::Renew);
            assert_eq!(report(&client, &mut s, true, false, &[]).await, Outcome::Pause(OFF_PAUSE));
            let seen = server.await.unwrap();
            assert!(seen[0].starts_with("POST /z_anticheat/hello "));
            let h = body_of(&seen[0]);
            assert_eq!((h["v"].as_u64(), h["launcher"].as_str(), h["game"].as_bool()), (Some(1), Some("launcher-1"), Some(true)));
            assert!(seen[1].starts_with("POST /z_anticheat/report "));
            // the server checks exactly this: HMAC of the p text with the key from hello
            let r = body_of(&seen[1]);
            let p = r["p"].as_str().unwrap();
            assert_eq!(r["s"].as_str().unwrap(), sign(&key, p));
            let inner: serde_json::Value = serde_json::from_str(p).unwrap();
            assert_eq!((inner["t"].as_str(), inner["n"].as_u64(), inner["f"][0]["id"].as_str()), (Some("tok.1.sig"), Some(1), Some("eulen")));
            assert_eq!(serde_json::from_str::<serde_json::Value>(body_of(&seen[3])["p"].as_str().unwrap()).unwrap()["st"], "bye");
        });
    }

    #[test]
    fn hello_refused_or_odd() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (base, _s) = fake_server(vec![
                (404, "{}".into()),
                (200, r#"{"ok":true,"token":"t","key":"short"}"#.into()),
                (500, "{}".into()),
            ])
            .await;
            let client = reqwest::Client::new();
            assert_eq!(hello(&client, &base, "x", false).await.unwrap_err(), Outcome::Pause(OFF_PAUSE));
            assert_eq!(hello(&client, &base, "x", false).await.unwrap_err(), Outcome::Retry);
            assert_eq!(hello(&client, &base, "x", false).await.unwrap_err(), Outcome::Retry);
            // nobody there
            assert_eq!(hello(&client, "http://127.0.0.1:9/z_anticheat", "x", false).await.unwrap_err(), Outcome::Retry);
        });
    }

    /// The real PC: the scan runs and finds nothing on the build machine that names cheats (no assertion about the
    /// result beyond "it ran", the PC is whatever it is).
    #[test]
    fn the_real_scan_runs() {
        let (procs, game) = processes_now();
        let _ = scan(&List::built_in(), &procs, game);
        #[cfg(windows)]
        {
            assert!(!procs.is_empty());
            assert!(!windows_now().is_empty() || std::env::var_os("CI").is_some());
            let _ = drivers_now();
            assert!(modules_of(std::process::id()).map_or(false, |m| !m.is_empty()));
            assert_eq!(debugged(std::process::id()), Some(false));
        }
    }
}
