//! 0.9.9 (Александр 18.12.2026: «Да, убирай окно»): one Windows permission for good, README 9.
//!
//! Until 0.9.8 every «Играть» that turned the sign-in through the COLDZ server on asked Windows («Run as administrator»,
//! hosts.rs). Now the first such prompt does two things: the elevated copy writes the block as before and, asked with
//! `--coldz-install`, also
//!   1. makes `C:\Program Files\COLDZ\helper` (the folder of Program Files taken from HKLM, not from the environment) with
//!      its own protected DACL: SYSTEM and Administrators full, Users read and run (`DIR_SDDL`), on that folder and on
//!      `C:\Program Files\COLDZ`; reads the DACL back and goes on only when nobody else may write there (`sddl_safe`);
//!   2. copies its own exe there as `coldz-helper.exe` and registers the task `\COLDZ\helper-<user SID>`: no triggers,
//!      «run with highest privileges» for this Windows user, started only on demand, the action strictly that exe in
//!      quotes with `--coldz-task $(Arg0)` (`task_xml`); the user may read and run the task, not change it (`task_sddl`);
//!   3. writes `version.txt` (`VERSION`) last: a helper counts as there only with it.
//! The installer is not run as administrator (`installMode: currentUser`, passive updates), so it cannot do this itself.
//!
//! Later the launcher (lib.rs `signin_enable`) starts that task through the Task Scheduler's COM interface (no schtasks.exe,
//! no console window) when `version.txt` says at least `NEED` and the task is there (`choose`); any error of that way, and
//! the old way with the Windows prompt follows at once (which installs the helper again). The helper (`task_main`) then
//! lives like hosts.rs `guard`: watches the launcher's process (pid and start time), takes the block out when it ends, is
//! asked to (the «stop» event) or Windows logs off, and ends. Nothing runs while the launcher is closed.
//!
//! What the elevated side trusts (the task can be started by any program of this Windows user):
//!   * from the request (`parse_request`, strict: six words, anything else is refused) only: on or off; the launcher's
//!     pid and start time; the 32 hex digits of the events it made; the path of its news.json (or `-`); the ids of the
//!     groups of `signin.rescue` it needs (or `-`);
//!   * the names only from the news.json at that path when its minisign signature checks with the built-in key (size
//!     limits, `MAX_NEWS`), else from the news.json built into the exe; the group ids only pick groups of that list;
//!   * the address only from the launcher's own listener: the loopback address of `tunnel::LOCAL` on which the process
//!     with that pid listens on port 443 (`pick_listener`);
//!   * the hosts file through the system folder Windows names (hosts.rs `path`), every line `valid_block_line`.
//! The worst another program can do with the task: turn the launcher's block on (only these names, only to the loopback
//! address a process of this user listens on) or off. README 9 has the model of threats.

use std::path::{Path, PathBuf};

/// What the helper of this exe can do (written to `version.txt`). Raise it when the code the task runs changes.
pub const VERSION: u32 = 1;
/// The least helper this launcher uses; an older one is replaced at the next Windows prompt.
pub const NEED: u32 = 1;
pub const EXE_NAME: &str = "coldz-helper.exe";
pub const TASK_FOLDER: &str = "\\COLDZ";
const VERSION_FILE: &str = "version.txt";
/// news.json is ~400 KB in December 2026.
const MAX_NEWS: u64 = 2 * 1024 * 1024;
const MAX_SIG: u64 = 4096;
const MAX_RESCUE_IDS: usize = 8;

/// The folder (Program Files\COLDZ) and the helper's own one: SYSTEM and Administrators full, Users read and run, nothing
/// inherited from above. The owner: Administrators.
pub const DIR_SDDL: &str = "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";
/// TrustedInstaller (may own files under Program Files).
const TRUSTED_INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

/// The task of this Windows user.
pub fn task_name(sid: &str) -> String {
    format!("helper-{sid}")
}

/// The task: SYSTEM and Administrators full, the user read and run (not write: then any program of his could change the
/// action and run its own exe elevated).
pub fn task_sddl(sid: &str) -> String {
    format!("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FRFX;;;{sid})")
}

/// The folder of tasks: the same, every signed-in user may see it.
pub const TASK_FOLDER_SDDL: &str = "D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;AU)";

// ---------------------------------------------------------------- the request

/// What the task is asked (`--coldz-task <six words>`).
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Take the launcher's block out (a launcher that lost its helper; nothing else is touched).
    Off,
    On { watch: crate::hosts::Watch, news: Option<PathBuf>, rescue: Vec<String> },
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 24 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A local absolute path to a file named news.json: `X:\...\news.json`, no `..`, no quotes, no streams, not too long.
pub fn valid_news_path(s: &str) -> Option<PathBuf> {
    let b = s.as_bytes();
    let ok = s.len() <= 260
        && b.len() > 12
        && b[0].is_ascii_alphabetic()
        && &b[1..3] == b":\\"
        && !s[2..].contains(':')
        && !s.contains('"')
        && !s.contains('/')
        && !s.contains("\\\\")
        && !s.split('\\').any(|part| part == ".." || part == ".")
        && !s.chars().any(|c| c.is_control())
        && s.to_ascii_lowercase().ends_with("\\news.json");
    ok.then(|| PathBuf::from(s))
}

/// Strict: exactly six words; `off - - - - -` or `on <pid> <created> <32 hex> <news.json|-> <ids|->`.
pub fn parse_request(args: &[String]) -> Option<Request> {
    let [what, pid, created, name, news, rescue] = args else { return None };
    match what.as_str() {
        "off" => [pid, created, name, news, rescue].iter().all(|a| *a == "-").then_some(Request::Off),
        "on" => {
            // Watch::parse alone would accept more words after the three
            let digits = |s: &str| !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_digit());
            if !digits(pid) || !digits(created) {
                return None;
            }
            let watch = crate::hosts::Watch::parse(&[pid.clone(), created.clone(), name.clone()])?;
            let news = if news == "-" { None } else { Some(valid_news_path(news)?) };
            let rescue: Vec<String> =
                if rescue == "-" { Vec::new() } else { rescue.split(',').map(str::to_string).collect() };
            let unique = rescue.iter().enumerate().all(|(i, a)| !rescue[..i].contains(a));
            (rescue.len() <= MAX_RESCUE_IDS && unique && rescue.iter().all(|r| valid_id(r)))
                .then_some(Request::On { watch, news, rescue })
        }
        _ => None,
    }
}

/// The request as one string: the task's `$(Arg0)` (the path in quotes: it may have spaces, never quotes).
pub fn request_line(r: &Request) -> String {
    match r {
        Request::Off => "off - - - - -".to_string(),
        Request::On { watch, news, rescue } => {
            let news = news.as_ref().map_or("-".to_string(), |p| format!("\"{}\"", p.display()));
            let rescue = if rescue.is_empty() { "-".to_string() } else { rescue.join(",") };
            format!("on {} {} {} {news} {rescue}", watch.pid, watch.created, watch.name)
        }
    }
}

// ---------------------------------------------------------------- the names

/// news.json at `path` when it is not too big and its signature checks with the built-in key (an empty key: never).
pub fn read_signed(path: &Path) -> Option<serde_json::Value> {
    let pubkey = crate::config().news_pubkey.clone();
    if pubkey.trim().is_empty() {
        return None;
    }
    let small = |p: &Path, max: u64| std::fs::metadata(p).ok().filter(|m| m.is_file() && m.len() <= max).is_some();
    let sig_path = path.with_extension("json.sig");
    if !small(path, MAX_NEWS) || !small(&sig_path, MAX_SIG) {
        return None;
    }
    let body = std::fs::read(path).ok().filter(|b| b.len() as u64 <= MAX_NEWS)?;
    let sig = std::fs::read(&sig_path).ok().filter(|b| b.len() as u64 <= MAX_SIG)?;
    let sig = String::from_utf8(sig).ok()?;
    crate::check_news(body, &sig, &pubkey).map(|n| n.value)
}

/// The sign-in setup the helper believes: from the signed news.json, else the news.json built in; as lib.rs
/// `effective_signin` makes it from the same file.
pub fn trusted_setup(news: Option<&Path>) -> crate::signin::Setup {
    let value = news.and_then(read_signed).unwrap_or_else(|| serde_json::from_str(crate::BUNDLED_NEWS).unwrap_or_default());
    let from_news = value.get("signin").filter(|s| s.is_object()).and_then(|s| serde_json::from_value(s.clone()).ok());
    let mut setup: crate::signin::Setup = from_news.unwrap_or_else(|| crate::config().signin.clone());
    if setup.rescue.is_none() {
        setup.rescue = crate::config().signin.rescue.clone();
    }
    crate::signin::clean(&setup)
}

/// The names to write: every group, and the groups of `rescue` named by id. None: an id that is not in the list.
pub fn names(setup: &crate::signin::Setup, rescue: &[String]) -> Option<Vec<String>> {
    let mut out = crate::signin::all_hosts(setup);
    for id in rescue {
        let g = setup.rescue.iter().flatten().find(|g| &g.id == id)?;
        out.extend(g.hosts.iter().filter(|h| !out.contains(h)).cloned().collect::<Vec<_>>());
    }
    Some(out)
}

/// The launcher's side: the ids of the `rescue` groups that carry any of `wanted`.
pub fn rescue_ids(setup: &crate::signin::Setup, wanted: &[String]) -> Vec<String> {
    setup
        .rescue
        .iter()
        .flatten()
        .filter(|g| g.hosts.iter().any(|h| wanted.contains(h)))
        .map(|g| g.id.clone())
        .take(MAX_RESCUE_IDS)
        .collect()
}

/// The loopback address the launcher (`pid`) listens on, port 443: one of `tunnel::LOCAL`, and only one.
pub fn pick_listener(rows: &[(std::net::Ipv4Addr, u16, u32)], pid: u32) -> Option<std::net::Ipv4Addr> {
    let mut found: Vec<std::net::Ipv4Addr> = rows
        .iter()
        .filter(|(ip, port, owner)| *owner == pid && *port == crate::tunnel::PORT && crate::tunnel::LOCAL.contains(ip))
        .map(|(ip, _, _)| *ip)
        .collect();
    found.dedup();
    (found.len() == 1).then(|| found[0])
}

// ---------------------------------------------------------------- the task and the folder

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// The task's definition: no triggers, this user, highest privileges, on demand only, the exe in quotes.
pub fn task_xml(sid: &str, exe: &Path, dir: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>COLDZ Launcher</Author>
    <Description>COLDZ Launcher: sign-in through the COLDZ server without a Windows prompt. Started only by the launcher; removed in its settings or with it.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{command}</Command>
      <Arguments>--coldz-task $(Arg0)</Arguments>
      <WorkingDirectory>{dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#,
        sid = xml_escape(sid),
        command = xml_escape(&command(exe)),
        dir = xml_escape(&dir.display().to_string()),
    )
}

/// The exe as the task's action names it: in quotes.
pub fn command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// The task's XML names exactly one action, and its command is `exe` in quotes. Windows gives the XML back in its own
/// writing (18.12.2026, the first run with real rights: the quotes come back as `"`, not as the `&quot;` it was
/// registered with; comparing the escaped text never matched, the task was «not there» and Windows asked every time).
pub fn task_runs(xml: &str, exe: &Path) -> bool {
    let (open, close) = ("<Command>", "</Command>");
    if xml.matches(open).count() != 1 || xml.matches("<Exec>").count() != 1 {
        return false;
    }
    let Some(from) = xml.find(open).map(|i| i + open.len()) else { return false };
    let Some(len) = xml[from..].find(close) else { return false };
    xml_unescape(xml[from..from + len].trim()) == command(exe)
}

/// A user's SID as text: `S-1-5-21-…`.
pub fn valid_sid(s: &str) -> bool {
    s.len() <= 184 && s.starts_with("S-1-") && s[4..].split('-').all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
}

/// Rights that let somebody change what is in a folder or file (or its rights).
const WRITE_BITS: u32 = 0x0000_0002 // FILE_WRITE_DATA / ADD_FILE
    | 0x0000_0004 // FILE_APPEND_DATA / ADD_SUBDIRECTORY
    | 0x0000_0010 // FILE_WRITE_EA
    | 0x0000_0040 // FILE_DELETE_CHILD
    | 0x0000_0100 // FILE_WRITE_ATTRIBUTES
    | 0x0001_0000 // DELETE
    | 0x0004_0000 // WRITE_DAC
    | 0x0008_0000 // WRITE_OWNER
    | 0x0100_0000 // ACCESS_SYSTEM_SECURITY
    | 0x0200_0000 // MAXIMUM_ALLOWED
    | 0x1000_0000 // GENERIC_ALL
    | 0x4000_0000; // GENERIC_WRITE

fn trusted_sid(sid: &str) -> bool {
    matches!(sid, "SY" | "BA" | "S-1-5-18" | "S-1-5-32-544" | TRUSTED_INSTALLER)
}

/// The rights of an ACE allow nothing but reading and running.
fn read_only(rights: &str) -> bool {
    if let Some(hex) = rights.strip_prefix("0x") {
        return u32::from_str_radix(hex, 16).is_ok_and(|m| m & WRITE_BITS == 0);
    }
    rights.len() % 2 == 0
        && rights.as_bytes().chunks(2).all(|c| matches!(c, b"FR" | b"FX" | b"GR" | b"GX" | b"RC"))
}

/// The security of the helper's folder or file, as Windows gives it back (owner and DACL in SDDL): owned by SYSTEM,
/// Administrators or TrustedInstaller, and every ACE that allows anything to somebody else allows only reading and running.
pub fn sddl_safe(sddl: &str) -> bool {
    let Some(rest) = sddl.strip_prefix("O:") else { return false };
    let Some(d) = rest.find("D:") else { return false };
    let owner = rest[..d].split("G:").next().unwrap_or("");
    if !trusted_sid(owner) {
        return false;
    }
    let dacl = &rest[d + 2..];
    // the DACL ends where the SACL starts
    let dacl = dacl.find("S:").map_or(dacl, |s| &dacl[..s]);
    let Some(first) = dacl.find('(') else { return false }; // an empty DACL: nobody, but nothing to run from either
    if dacl[..first].contains("NO_ACCESS_CONTROL") {
        return false;
    }
    let mut aces = 0;
    for ace in dacl[first..].split(')').filter(|a| !a.is_empty()) {
        let Some(body) = ace.strip_prefix('(') else { return false };
        let f: Vec<&str> = body.split(';').collect();
        if f.len() < 6 {
            return false;
        }
        let (kind, rights, sid) = (f[0], f[2], f[5]);
        let fine = match kind {
            "D" => true,
            "A" => trusted_sid(sid) || read_only(rights),
            _ => false,
        };
        if !fine {
            return false;
        }
        aces += 1;
    }
    aces > 0
}

/// How «Играть» turns the sign-in on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The task: no Windows prompt.
    Task,
    /// The Windows prompt, which also gives the permission for good (installs or updates the helper).
    PromptInstall,
    /// The Windows prompt as before: the portable launcher, a standard user (an administrator's password in the prompt:
    /// the elevated copy would be another account), a launcher already run as administrator, a test run.
    Prompt,
}

/// `installed` — `version.txt`; `task` — the task is there with our exe; `split_admin` — this user is an administrator
/// whose launcher runs without the rights (the Windows prompt answers «Да» with his own account).
pub fn choose(installed: Option<u32>, task: bool, portable: bool, split_admin: bool) -> Way {
    if portable || !split_admin {
        return Way::Prompt;
    }
    if task && installed.is_some_and(|v| v >= NEED) {
        Way::Task
    } else {
        Way::PromptInstall
    }
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
pub fn state() -> (Option<u32>, bool) {
    (None, false)
}
#[cfg(not(windows))]
pub fn split_admin() -> bool {
    false
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::hosts::win::{launcher_of, open_event, owned, raw, start_elevated, wide, Ask, Asked};
    use crate::hosts::{Helper, Refused};
    use std::os::windows::io::OwnedHandle;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{LocalFree, ERROR_ALREADY_EXISTS, HANDLE};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SetNamedSecurityInfoW,
        SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation, TokenElevationType,
        TokenElevationTypeLimited, TokenUser, ACL, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Threading::{
        CreateMutexW, GetCurrentProcess, OpenProcessToken, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    };

    /// How long the launcher waits for the helper of the task to say the block is in (Windows starts tasks within a
    /// second; an antivirus may look at the exe first).
    const TASK_READY: Duration = Duration::from_secs(20);
    /// `uninstall` in the elevated copy.
    const REMOVE_TIMEOUT: Duration = Duration::from_secs(120);

    // ------------------------------------------------------------ small things

    unsafe fn from_wide_ptr(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }

    /// Only the system folder and the exe's own folder for DLLs loaded from now on (the helper's folder is admin-only).
    pub fn harden_dlls() {
        use windows_sys::Win32::System::LibraryLoader::{
            SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
        };
        unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR) };
    }

    /// `C:\Program Files` from HKLM (not `%ProgramFiles%`: the environment belongs to the user).
    pub fn program_files() -> Option<PathBuf> {
        let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion")
            .ok()?;
        let dir: String = key.get_value("ProgramFilesDir").ok()?;
        let b = dir.as_bytes();
        let ok = b.len() >= 4
            && b[0].is_ascii_alphabetic()
            && &b[1..3] == b":\\"
            && !dir.contains('%')
            && !dir.contains('"')
            && !dir.split('\\').any(|p| p == "..");
        ok.then(|| PathBuf::from(dir.trim_end_matches('\\')))
    }

    pub fn root_dir() -> Option<PathBuf> {
        program_files().map(|p| p.join("COLDZ"))
    }

    pub fn helper_dir() -> Option<PathBuf> {
        root_dir().map(|p| p.join("helper"))
    }

    pub fn helper_exe() -> Option<PathBuf> {
        helper_dir().map(|d| d.join(EXE_NAME))
    }

    /// `version.txt` of the helper, None: there is none.
    pub fn installed_version() -> Option<u32> {
        let f = helper_dir()?.join(VERSION_FILE);
        let raw = std::fs::read(f).ok().filter(|b| b.len() <= 16)?;
        String::from_utf8(raw).ok()?.trim().parse().ok()
    }

    fn token_of(process: HANDLE) -> Option<OwnedHandle> {
        let mut t: HANDLE = std::ptr::null_mut();
        let ok = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut t) };
        if ok == 0 {
            return None;
        }
        unsafe { owned(t) }
    }

    /// The SID of the user a process runs as.
    pub fn user_sid_of(process: HANDLE) -> Option<String> {
        let token = token_of(process)?;
        unsafe {
            let mut len = 0u32;
            GetTokenInformation(raw(&token), TokenUser, std::ptr::null_mut(), 0, &mut len);
            if len == 0 || len > 4096 {
                return None;
            }
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            if GetTokenInformation(raw(&token), TokenUser, buf.as_mut_ptr() as _, len, &mut len) == 0 {
                return None;
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut s: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut s) == 0 {
                return None;
            }
            let out = from_wide_ptr(s);
            LocalFree(s as _);
            valid_sid(&out).then_some(out)
        }
    }

    pub fn current_sid() -> Option<String> {
        user_sid_of(unsafe { GetCurrentProcess() })
    }

    /// An administrator whose launcher runs without the rights (UAC's split token).
    pub fn split_admin() -> bool {
        let Some(token) = token_of(unsafe { GetCurrentProcess() }) else { return false };
        let mut kind: i32 = 0;
        let mut len = 0u32;
        let ok = unsafe {
            GetTokenInformation(raw(&token), TokenElevationType, &mut kind as *mut i32 as _, 4, &mut len)
        };
        ok != 0 && kind == TokenElevationTypeLimited
    }

    /// Owner and DACL of a file or folder as SDDL.
    pub fn sddl_of(path: &Path) -> Option<String> {
        let name = wide(path.as_os_str());
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        unsafe {
            let err = GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                what,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut sd,
            );
            if err != 0 || sd.is_null() {
                return None;
            }
            let mut s: *mut u16 = std::ptr::null_mut();
            let ok = ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, SDDL_REVISION_1, what, &mut s, std::ptr::null_mut());
            let out = (ok != 0).then(|| from_wide_ptr(s));
            if !s.is_null() {
                LocalFree(s as _);
            }
            LocalFree(sd as _);
            out
        }
    }

    /// A security descriptor made from SDDL (freed by the caller with LocalFree).
    unsafe fn sd_from(sddl: &str) -> Option<PSECURITY_DESCRIPTOR> {
        let w = wide(std::ffi::OsStr::new(sddl));
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let ok = ConvertStringSecurityDescriptorToSecurityDescriptorW(w.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut());
        (ok != 0 && !sd.is_null()).then_some(sd)
    }

    /// Owner: Administrators (a file an elevated administrator makes may be owned by his own account, and an owner may
    /// always change the rights: then his programs without the rights could too).
    fn own_by_admins(path: &Path) -> Result<(), String> {
        unsafe {
            let sd = sd_from("O:BA").ok_or("SDDL")?;
            let (mut owner, mut defaulted): (PSID, i32) = (std::ptr::null_mut(), 0);
            GetSecurityDescriptorOwner(sd, &mut owner, &mut defaulted);
            let name = wide(path.as_os_str());
            let err = SetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                owner,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
            );
            LocalFree(sd as _);
            if err == 0 {
                Ok(())
            } else {
                Err(format!("владелец {}: {err}", path.display()))
            }
        }
    }

    fn is_plain_dir(path: &Path) -> bool {
        use std::os::windows::fs::MetadataExt;
        const REPARSE: u32 = 0x400;
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && m.file_attributes() & REPARSE == 0)
    }

    /// Makes `dir` (or takes the one there), sets `DIR_SDDL` on it (children inherit it), reads it back.
    fn secure_dir(dir: &Path) -> Result<(), String> {
        if !dir.exists() {
            std::fs::create_dir(dir).map_err(|e| format!("папка {}: {e}", dir.display()))?;
        }
        if !is_plain_dir(dir) {
            return Err(format!("{} не обычная папка", dir.display()));
        }
        unsafe {
            let sd = sd_from(DIR_SDDL).ok_or("SDDL")?;
            let (mut present, mut defaulted) = (0, 0);
            let mut dacl: *mut ACL = std::ptr::null_mut();
            let mut owner: PSID = std::ptr::null_mut();
            GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted);
            GetSecurityDescriptorOwner(sd, &mut owner, &mut defaulted);
            let name = wide(dir.as_os_str());
            let err = SetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                owner,
                std::ptr::null_mut(),
                dacl,
                std::ptr::null(),
            );
            LocalFree(sd as _);
            if err != 0 {
                return Err(format!("права {}: {err}", dir.display()));
            }
        }
        match sddl_of(dir) {
            Some(s) if sddl_safe(&s) => Ok(()),
            other => Err(format!("права {} после установки: {other:?}", dir.display())),
        }
    }

    // ------------------------------------------------------------ the Task Scheduler (COM)

    pub(crate) mod sched {
        use super::*;
        use windows::core::BSTR;
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
        use windows::Win32::System::TaskScheduler::{
            ITaskFolder, ITaskService, TaskScheduler, TASK_CREATE_OR_UPDATE, TASK_ENUM_HIDDEN, TASK_LOGON_INTERACTIVE_TOKEN,
        };
        use windows::Win32::System::Variant::{VARIANT, VT_BSTR};

        pub(crate) fn text(s: &str) -> VARIANT {
            let mut x = VARIANT::default();
            unsafe {
                (*x.Anonymous.Anonymous).vt = VT_BSTR;
                (*x.Anonymous.Anonymous).Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from(s));
            }
            x
        }

        /// `run` with the Task Scheduler connected (COM for this thread only while it runs).
        pub(crate) fn with<T>(run: impl FnOnce(&ITaskService) -> windows::core::Result<T>) -> windows::core::Result<T> {
            unsafe {
                let com = CoInitializeEx(None, COINIT_MULTITHREADED);
                let out = (|| {
                    let svc: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
                    let none = VARIANT::default();
                    svc.Connect(&none, &none, &none, &none)?;
                    run(&svc)
                })();
                if com.is_ok() {
                    CoUninitialize();
                }
                out
            }
        }

        fn folder(svc: &ITaskService) -> windows::core::Result<ITaskFolder> {
            unsafe { svc.GetFolder(&BSTR::from(TASK_FOLDER)) }
        }

        /// The task of `sid` is there and runs our exe.
        pub(crate) fn exists(sid: &str, exe: &Path) -> bool {
            with(|svc| unsafe {
                let task = folder(svc)?.GetTask(&BSTR::from(task_name(sid)))?;
                let xml = task.Xml()?.to_string();
                Ok(task.Enabled()?.as_bool() && task_runs(&xml, exe))
            })
            .unwrap_or(false)
        }

        /// Starts the task of `sid` with `line` as `$(Arg0)`.
        pub(crate) fn run(sid: &str, line: &str) -> windows::core::Result<()> {
            with(|svc| unsafe {
                let task = folder(svc)?.GetTask(&BSTR::from(task_name(sid)))?;
                task.Run(&text(line)).map(|_| ())
            })
        }

        /// Elevated: the folder of tasks and the task of `sid`.
        pub(crate) fn register(sid: &str, xml: &str) -> windows::core::Result<()> {
            with(|svc| unsafe {
                let f = match folder(svc) {
                    Ok(f) => f,
                    Err(_) => svc.GetFolder(&BSTR::from("\\"))?.CreateFolder(&BSTR::from("COLDZ"), &text(TASK_FOLDER_SDDL))?,
                };
                let none = VARIANT::default();
                f.RegisterTask(
                    &BSTR::from(task_name(sid)),
                    &BSTR::from(xml),
                    TASK_CREATE_OR_UPDATE.0,
                    &none,
                    &none,
                    TASK_LOGON_INTERACTIVE_TOKEN,
                    &text(&task_sddl(sid)),
                )
                .map(|_| ())
            })
        }

        /// Elevated: the task of `sid` out. Ok(true): no task of anybody is left in the folder (it is gone too).
        pub(crate) fn unregister(sid: &str) -> windows::core::Result<bool> {
            with(|svc| unsafe {
                let Ok(f) = folder(svc) else { return Ok(true) };
                let _ = f.DeleteTask(&BSTR::from(task_name(sid)), 0);
                let left = f.GetTasks(TASK_ENUM_HIDDEN.0)?.Count()?;
                if left == 0 {
                    let _ = svc.GetFolder(&BSTR::from("\\"))?.DeleteFolder(&BSTR::from("COLDZ"), 0);
                }
                Ok(left == 0)
            })
        }
    }

    // ------------------------------------------------------------ the launcher's side

    /// `version.txt` and whether the task of this user is there with our exe.
    pub fn state() -> (Option<u32>, bool) {
        let version = installed_version();
        let task = match (version, current_sid(), helper_exe()) {
            (Some(_), Some(sid), Some(exe)) => sched::exists(&sid, &exe),
            _ => false,
        };
        (version, task)
    }

    /// The block through the task (no Windows prompt): Ok — the helper says it is in and stays.
    pub fn request_on(news: Option<&Path>, rescue: &[String]) -> Result<Helper, Refused> {
        let sid = current_sid().ok_or(Refused::Failed)?;
        let ask = Ask::new()?;
        let line = request_line(&Request::On { watch: ask.watch.clone(), news: news.map(Path::to_path_buf), rescue: rescue.to_vec() });
        sched::run(&sid, &line).map_err(|_| Refused::Failed)?;
        ask.wait_task(TASK_READY)
    }

    /// The block out through the task (the launcher lost its helper). Ok: it is out.
    pub fn request_off() -> Result<(), Refused> {
        let sid = current_sid().ok_or(Refused::Failed)?;
        sched::run(&sid, &request_line(&Request::Off)).map_err(|_| Refused::Failed)?;
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            if crate::hosts::installed().is_none() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        Err(Refused::Failed)
    }

    /// «Убрать» in «Настройки», and the uninstaller (`--coldz-helper-remove`): one Windows prompt; the elevated copy takes
    /// the block, the task and the folder out. Blocks while the prompt is open.
    pub fn remove(owner: isize) -> Result<(), Refused> {
        let process = start_elevated("--coldz-uninstall", owner)?;
        let waited = unsafe { WaitForSingleObject(raw(&process), REMOVE_TIMEOUT.as_millis() as u32) };
        if waited == 0 && crate::hosts::win::exit_code(&process) == 0 {
            Ok(())
        } else {
            Err(Refused::Failed)
        }
    }

    /// `--coldz-helper-remove` (the uninstaller's hook, not elevated): asks Windows only when there is something to take out.
    /// Always 0: a «Нет» must not stop the uninstaller.
    pub fn remove_main() -> i32 {
        if installed_version().is_some() || state().1 {
            let _ = remove(0);
        }
        0
    }

    // ------------------------------------------------------------ the elevated side

    /// `--coldz-install` after the block is in (hosts.rs `guard_then`): only for the user the launcher runs as.
    pub fn install_for(launcher: HANDLE) -> Result<(), String> {
        let sid = current_sid().ok_or("свой SID")?;
        if user_sid_of(launcher).as_deref() != Some(sid.as_str()) {
            return Err("окно Windows подтвердил другой пользователь".into());
        }
        let root = root_dir().ok_or("Program Files")?;
        let dir = root.join("helper");
        secure_dir(&root)?;
        secure_dir(&dir)?;
        let me = std::env::current_exe().map_err(|e| format!("свой exe: {e}"))?;
        let exe = dir.join(EXE_NAME);
        let fresh = dir.join(format!("{EXE_NAME}.new"));
        std::fs::copy(&me, &fresh).map_err(|e| format!("копия: {e}"))?;
        // an older helper may run (another user's launcher): it can be renamed, not overwritten
        if exe.exists() && std::fs::remove_file(&exe).is_err() {
            let _ = std::fs::rename(&exe, dir.join(format!("{EXE_NAME}.old-{}", std::process::id())));
        }
        std::fs::rename(&fresh, &exe).map_err(|e| format!("замена: {e}"))?;
        own_by_admins(&exe)?;
        match sddl_of(&exe) {
            Some(s) if sddl_safe(&s) => {}
            other => return Err(format!("права exe: {other:?}")),
        }
        sched::register(&sid, &task_xml(&sid, &exe, &dir)).map_err(|e| format!("задание: {e}"))?;
        let version = dir.join(VERSION_FILE);
        std::fs::write(&version, format!("{VERSION}\r\n")).map_err(|e| format!("версия: {e}"))?;
        own_by_admins(&version)?;
        // what older helpers left behind
        if let Ok(list) = std::fs::read_dir(&dir) {
            for e in list.flatten() {
                if e.file_name().to_string_lossy().starts_with(&format!("{EXE_NAME}.old-")) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(())
    }

    /// `--coldz-uninstall` (elevated): the block, the task of this user, and the helper's folder when no task of anybody is
    /// left (`Program Files\COLDZ` only if it is empty then).
    pub fn uninstall_main() -> i32 {
        harden_dlls();
        let mut code = crate::hosts::remove_block(&crate::hosts::path(), 8);
        let Some(sid) = current_sid() else { return 4 };
        match sched::unregister(&sid) {
            Ok(true) => {
                // only the helper's own folder; `Program Files\COLDZ` itself goes only when nothing else is in it
                // (something of the player's may live there: never a recursive delete of it)
                if let (Some(root), Some(dir)) = (root_dir(), helper_dir()) {
                    if is_plain_dir(&root) && is_plain_dir(&dir) && std::fs::remove_dir_all(&dir).is_err() {
                        // the exe of a helper still running: Windows takes it out at the next start
                        delete_at_reboot(&dir);
                    }
                    if is_plain_dir(&root) {
                        let _ = std::fs::remove_dir(&root);
                    }
                }
            }
            Ok(false) => {}
            Err(_) => code = 4,
        }
        if state_for(&sid) {
            code = 4;
        }
        code
    }

    fn state_for(sid: &str) -> bool {
        helper_exe().is_some_and(|exe| sched::exists(sid, &exe))
    }

    fn delete_at_reboot(root: &Path) {
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
        let mut paths: Vec<PathBuf> = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            if let Ok(list) = std::fs::read_dir(&d) {
                for e in list.flatten() {
                    if is_plain_dir(&e.path()) {
                        stack.push(e.path());
                    } else {
                        paths.push(e.path());
                    }
                }
            }
            paths.push(d);
        }
        // files first, then the folders, deepest first
        paths.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
        for p in paths {
            let w = wide(p.as_os_str());
            unsafe { MoveFileExW(w.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
        }
    }

    #[cfg(test)]
    pub(crate) fn listeners_for_test() -> Vec<(std::net::Ipv4Addr, u16, u32)> {
        listeners()
    }

    /// The TCP listeners of IPv4: (address, port, pid).
    fn listeners() -> Vec<(std::net::Ipv4Addr, u16, u32)> {
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
        };
        const AF_INET: u32 = 2;
        let mut size = 0u32;
        unsafe { GetExtendedTcpTable(std::ptr::null_mut(), &mut size, 0, AF_INET, TCP_TABLE_OWNER_PID_LISTENER, 0) };
        for _ in 0..3 {
            let mut buf = vec![0u32; (size as usize).div_ceil(4) + 64];
            let mut len = (buf.len() * 4) as u32;
            let r = unsafe {
                GetExtendedTcpTable(buf.as_mut_ptr() as _, &mut len, 0, AF_INET, TCP_TABLE_OWNER_PID_LISTENER, 0)
            };
            if r != 0 {
                size = len;
                continue;
            }
            let n = buf[0] as usize;
            let rows = unsafe { std::slice::from_raw_parts(buf.as_ptr().add(1) as *const MIB_TCPROW_OWNER_PID, n.min(buf.len() / 6)) };
            return rows
                .iter()
                .map(|r| {
                    let ip = std::net::Ipv4Addr::from(r.dwLocalAddr.to_ne_bytes());
                    let port = u16::from_be((r.dwLocalPort & 0xffff) as u16);
                    (ip, port, r.dwOwningPid)
                })
                .collect();
        }
        Vec::new()
    }

    /// The mutex that tells the launcher the helper runs (helper.rs, hosts.rs `Helper::alive`): this user may wait on it.
    fn alive_mutex(name: &str, sid: &str) -> Option<OwnedHandle> {
        let sddl = format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00100000;;;{sid})S:(ML;;NW;;;ME)");
        unsafe {
            let sd = sd_from(&sddl)?;
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let w = wide(std::ffi::OsStr::new(name));
            let h = CreateMutexW(&sa, 1, w.as_ptr());
            let taken = windows_sys::Win32::Foundation::GetLastError() == ERROR_ALREADY_EXISTS;
            LocalFree(sd as _);
            let h = owned(h)?;
            (!taken).then_some(h)
        }
    }

    /// `--coldz-task <six words>`: what the scheduled task runs (elevated). Exit codes as hosts.rs `guard`, and 6 = the
    /// launcher does not listen on a loopback address of its own.
    pub fn task_main(args: &[String]) -> i32 {
        harden_dlls();
        let file = crate::hosts::path();
        let (watch, news, rescue) = match parse_request(args) {
            Some(Request::Off) => return crate::hosts::remove_block(&file, 8),
            Some(Request::On { watch, news, rescue }) => (watch, news, rescue),
            None => return 2,
        };
        let failed = |code: i32| {
            if let Some(e) = open_event(&watch.event("failed"), EVENT_MODIFY_STATE) {
                unsafe { SetEvent(raw(&e)) };
            }
            code
        };
        let launcher = match launcher_of(&watch, false) {
            Asked::Launcher(h) => h,
            _ => return failed(5),
        };
        // the task runs as the user who registered it; his launcher only
        let Some(sid) = current_sid() else { return failed(5) };
        if user_sid_of(raw(&launcher)).as_deref() != Some(sid.as_str()) {
            return failed(5);
        }
        let Some(ip) = pick_listener(&listeners(), watch.pid) else { return failed(6) };
        let setup = trusted_setup(news.as_deref());
        let Some(names) = names(&setup, &rescue).filter(|n| !n.is_empty()) else { return failed(3) };
        let block = crate::signin::block(&ip.to_string(), &names);
        let Some(alive) = alive_mutex(&watch.event("alive"), &sid) else { return failed(5) };
        let code = crate::hosts::win::stay(&file, &block, launcher, &watch, |_| {});
        drop(alive);
        if code != 0 {
            failed(code)
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::Watch;

    fn a(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    const NAME: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_request_is_strict() {
        let news = "C:\\Users\\Иван Петров\\AppData\\Roaming\\com.coldz.launcher\\cache\\news.json";
        let on = parse_request(&a(&["on", "4242", "133000000000000000", NAME, news, "update,cfx2"])).unwrap();
        let watch = Watch { pid: 4242, created: 133000000000000000, name: NAME.into() };
        assert_eq!(
            on,
            Request::On { watch: watch.clone(), news: Some(PathBuf::from(news)), rescue: a(&["update", "cfx2"]) }
        );
        assert_eq!(parse_request(&a(&["on", "4242", "1", NAME, "-", "-"])).unwrap(), Request::On {
            watch: Watch { pid: 4242, created: 1, name: NAME.into() },
            news: None,
            rescue: vec![]
        });
        assert_eq!(parse_request(&a(&["off", "-", "-", "-", "-", "-"])), Some(Request::Off));
        // the line the launcher hands the task is read back the same way (the command line splits it at spaces
        // outside quotes)
        let line = request_line(&on);
        assert_eq!(line, format!("on 4242 133000000000000000 {NAME} \"{news}\" update,cfx2"));
        let split: Vec<String> = {
            let mut out = Vec::new();
            let mut cur = String::new();
            let mut quoted = false;
            for c in line.chars() {
                match c {
                    '"' => quoted = !quoted,
                    ' ' if !quoted => out.push(std::mem::take(&mut cur)),
                    _ => cur.push(c),
                }
            }
            out.push(cur);
            out
        };
        assert_eq!(parse_request(&split), Some(on));
        assert_eq!(request_line(&Request::Off), "off - - - - -");

        let good = ["on", "4242", "1", NAME, news, "-"];
        let with = |i: usize, v: &str| {
            let mut x = a(&good);
            x[i] = v.to_string();
            x
        };
        for bad in [
            a(&[]),
            a(&["on"]),
            a(&good[..5]),
            [a(&good), a(&["extra"])].concat(),
            a(&["off", "-", "-", "-", "-"]),
            a(&["off", "1", "-", "-", "-", "-"]),
            a(&["off", "-", "-", "-", "-", "x"]),
            with(0, "ON"),
            with(0, "run"),
            with(1, "0"),
            with(1, "x"),
            with(1, "-1"),
            with(1, "+5"),
            with(1, "99999999999"),
            with(2, "1.5"),
            with(2, ""),
            with(3, "..\\evil"),
            with(3, &NAME.to_uppercase()),
            with(4, "news.json"),
            with(4, "C:\\x\\news.json\" --coldz-uninstall"),
            with(4, "C:\\Windows\\System32\\drivers\\etc\\hosts"),
            with(4, "C:\\x\\..\\news.json"),
            with(4, "\\\\server\\share\\news.json"),
            with(4, "C:/x/news.json"),
            with(4, "C:\\x\\news.json:stream"),
            with(4, "C:\\x\\news.json.sig"),
            with(4, "C:\\x\\\\news.json"),
            with(4, &format!("C:\\{}\\news.json", "a".repeat(260))),
            with(5, "Update"),
            with(5, "a,a"),
            with(5, "a,,b"),
            with(5, "a b"),
            with(5, "1.2.3.4"),
            with(5, "scui.rockstargames.com"),
            with(5, "a,b,c,d,e,f,g,h,i"),
        ] {
            assert_eq!(parse_request(&bad), None, "{bad:?}");
        }
    }

    fn setup() -> crate::signin::Setup {
        use crate::signin::{Group, Setup, Tunnel};
        crate::signin::clean(&Setup {
            groups: vec![Group {
                id: "rockstar".into(),
                check: vec!["https://scui.rockstargames.com/".into()],
                hosts: vec!["scui.rockstargames.com".into(), "rsg.sc".into()],
            }],
            tunnels: vec![Tunnel { address: "1.2.3.4:443".into(), sha256: "ab".repeat(32) }],
            rescue: Some(vec![Group { id: "update".into(), check: vec![], hosts: vec!["cfx-content.akamaized.net".into()] }]),
        })
    }

    #[test]
    fn names_only_from_the_list() {
        let s = setup();
        assert_eq!(names(&s, &[]).unwrap(), ["scui.rockstargames.com", "rsg.sc"]);
        assert_eq!(names(&s, &a(&["update"])).unwrap(), ["scui.rockstargames.com", "rsg.sc", "cfx-content.akamaized.net"]);
        // an id that is not in the list: refused, not ignored
        assert_eq!(names(&s, &a(&["evil"])), None);
        assert_eq!(rescue_ids(&s, &a(&["cfx-content.akamaized.net", "other.example"])), ["update"]);
        assert!(rescue_ids(&s, &a(&["other.example"])).is_empty());
        // no news.json: the one built in, as the launcher reads it without a cache
        let built_in = trusted_setup(None);
        assert!(!crate::signin::all_hosts(&built_in).is_empty());
        assert!(crate::signin::all_hosts(&built_in).iter().all(|h| crate::signin::valid_host(h)));
    }

    /// A news.json with another `signin` but no good signature is not believed: the built-in list instead.
    #[test]
    fn unsigned_news_is_not_believed() {
        let dir = std::env::temp_dir().join(format!("coldz-helper-news-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let news = dir.join("news.json");
        let evil = r#"{"items":[],"signin":{"groups":[{"id":"x","check":["https://evil.example/"],"hosts":["evil.example"]}],"tunnels":[{"address":"1.2.3.4:443","sha256":""}]}}"#;
        std::fs::write(&news, evil).unwrap();
        let built_in = crate::signin::all_hosts(&trusted_setup(None));
        // no signature at all, a wrong one, a huge file
        assert_eq!(crate::signin::all_hosts(&trusted_setup(Some(&news))), built_in);
        std::fs::write(dir.join("news.json.sig"), "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZQpSVVF4").unwrap();
        assert_eq!(crate::signin::all_hosts(&trusted_setup(Some(&news))), built_in);
        assert!(read_signed(&news).is_none());
        std::fs::write(&news, vec![b' '; (MAX_NEWS + 1) as usize]).unwrap();
        assert!(read_signed(&news).is_none());
        assert!(!built_in.iter().any(|h| h == "evil.example"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The news.json built into the launcher is signed (scripts/sign-news.py) — the copy a launcher writes to its cache
    /// is checked the same way: with its own .sig next to it, the helper reads it.
    #[test]
    fn signed_news_is_read() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("news");
        let (Ok(body), Ok(sig)) = (std::fs::read(root.join("news.json")), std::fs::read(root.join("news.json.sig"))) else {
            return; // no signature in this tree
        };
        let dir = std::env::temp_dir().join(format!("coldz-helper-signed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("news.json"), &body).unwrap();
        std::fs::write(dir.join("news.json.sig"), &sig).unwrap();
        let read = read_signed(&dir.join("news.json"));
        // a bit changed: not believed any more
        let mut changed = body.clone();
        if let Some(b) = changed.iter_mut().find(|b| **b == b'a') {
            *b = b'b';
        }
        std::fs::write(dir.join("news.json"), &changed).unwrap();
        let after = read_signed(&dir.join("news.json"));
        let _ = std::fs::remove_dir_all(&dir);
        if crate::config().news_pubkey.trim().is_empty() {
            assert!(read.is_none());
        } else {
            assert!(read.is_some(), "the signed news.json of the tree");
        }
        assert!(after.is_none());
    }

    #[test]
    fn the_listener_of_the_launcher_only() {
        use std::net::Ipv4Addr;
        let lo = Ipv4Addr::new(127, 0, 0, 1);
        let other = Ipv4Addr::new(127, 88, 0, 1);
        assert_eq!(pick_listener(&[(lo, 443, 10), (lo, 80, 11)], 10), Some(lo));
        assert_eq!(pick_listener(&[(lo, 443, 11), (other, 443, 10)], 10), Some(other));
        // another program on 443, another port, an address not of tunnel::LOCAL, two of them
        assert_eq!(pick_listener(&[(lo, 443, 11)], 10), None);
        assert_eq!(pick_listener(&[(lo, 8443, 10)], 10), None);
        assert_eq!(pick_listener(&[(Ipv4Addr::new(127, 0, 0, 2), 443, 10)], 10), None);
        assert_eq!(pick_listener(&[(Ipv4Addr::new(0, 0, 0, 0), 443, 10)], 10), None);
        assert_eq!(pick_listener(&[(lo, 443, 10), (other, 443, 10)], 10), None);
        assert_eq!(pick_listener(&[], 10), None);
    }

    #[test]
    fn the_task_definition() {
        let sid = "S-1-5-21-1004336348-1177238915-682003330-1001";
        let dir = PathBuf::from("C:\\Program Files\\COLDZ\\helper");
        let xml = task_xml(sid, &dir.join(EXE_NAME), &dir);
        assert!(xml.contains("<Command>&quot;C:\\Program Files\\COLDZ\\helper\\coldz-helper.exe&quot;</Command>"));
        assert!(xml.contains("<Arguments>--coldz-task $(Arg0)</Arguments>"));
        assert!(xml.contains(&format!("<UserId>{sid}</UserId>")));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>") && xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(xml.contains("<AllowStartOnDemand>true</AllowStartOnDemand>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        // started only on demand: no triggers at all, one action
        assert!(!xml.contains("<Triggers") && !xml.contains("Trigger>"));
        assert_eq!(xml.matches("<Exec>").count(), 1);
        assert_eq!(command(&dir.join(EXE_NAME)), "\"C:\\Program Files\\COLDZ\\helper\\coldz-helper.exe\"");
        // a path with XML in it stays text
        // the task is found by its command both as we write it and as Windows gives it back (quotes as they are)
        let exe = dir.join(EXE_NAME);
        assert!(task_runs(&xml, &exe));
        let back = "<Actions Context=\"Author\">\r\n    <Exec>\r\n      <Command>\"C:\\Program Files\\COLDZ\\helper\\coldz-helper.exe\"</Command>\r\n      <Arguments>--coldz-task $(Arg0)</Arguments>\r\n    </Exec>\r\n  </Actions>";
        assert!(task_runs(back, &exe));
        assert!(!task_runs(back, &dir.join("other.exe")));
        assert!(!task_runs(&back.replace("\"C:", "C:").replace("exe\"<", "exe<"), &exe), "without the quotes");
        assert!(!task_runs(&format!("{back}{back}"), &exe), "two actions");
        assert!(!task_runs("<Task/>", &exe));
        let odd_exe = Path::new("C:\\a&b<c>\\x.exe");
        assert!(task_runs(&task_xml(sid, odd_exe, Path::new("C:\\a&b<c>")), odd_exe));
        let odd = task_xml(sid, Path::new("C:\\a&b<c>\\x.exe"), Path::new("C:\\a&b<c>"));
        assert!(odd.contains("C:\\a&amp;b&lt;c&gt;\\x.exe") && !odd.contains("a&b<c>"));
        // the user may read and run the task, not change it
        assert_eq!(task_sddl(sid), format!("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FRFX;;;{sid})"));
        assert!(valid_sid(sid) && !valid_sid("S-1-5-21-x") && !valid_sid("BA") && !valid_sid("S-1-5-21-1)(A;;FA;;;WD"));
    }

    #[test]
    fn folder_rights() {
        // what Windows gives back after DIR_SDDL
        assert!(sddl_safe("O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)"));
        // a file inside: inherited
        assert!(sddl_safe("O:BAD:AI(A;ID;FA;;;SY)(A;ID;FA;;;BA)(A;ID;0x1200a9;;;BU)"));
        assert!(sddl_safe("O:S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464D:P(A;;FA;;;SY)(A;;FRFX;;;BU)"));
        // owned by the user, written by users or everybody, modify for authenticated users, a write bit hidden in hex,
        // the creator owner, no DACL at all
        for bad in [
            "O:S-1-5-21-1-2-3-1001D:PAI(A;OICI;FA;;;SY)",
            "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BU)",
            "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;GA;;;WD)",
            "O:BAD:AI(A;OICIID;0x1301bf;;;AU)",
            "O:BAD:AI(A;;0x1200ab;;;BU)",
            "O:BAD:AI(A;;FRFW;;;BU)",
            "O:BAD:AI(A;OICIIO;GA;;;CO)",
            "O:BAD:NO_ACCESS_CONTROL",
            "O:BAD:",
            "O:BAD:(OA;;FA;;;BU)",
            "D:(A;;FA;;;SY)",
            "",
        ] {
            assert!(!sddl_safe(bad), "{bad}");
        }
        assert!(sddl_safe(DIR_SDDL.replace("D:PAI", "D:PAI").as_str()));
    }

    #[test]
    fn which_way_play_goes() {
        // installed and the task there: no prompt
        assert_eq!(choose(Some(NEED), true, false, true), Way::Task);
        assert_eq!(choose(Some(NEED + 5), true, false, true), Way::Task);
        // older helper, no task, no helper at all: the prompt, which installs it
        assert_eq!(choose(Some(NEED - 1), true, false, true), Way::PromptInstall);
        assert_eq!(choose(Some(NEED), false, false, true), Way::PromptInstall);
        assert_eq!(choose(None, false, false, true), Way::PromptInstall);
        // portable, a standard user (or one already elevated): as before
        assert_eq!(choose(Some(NEED), true, true, true), Way::Prompt);
        assert_eq!(choose(None, false, true, true), Way::Prompt);
        assert_eq!(choose(Some(NEED), true, false, false), Way::Prompt);
        assert_eq!(choose(None, false, false, false), Way::Prompt);
    }

    /// This PC without any rights: the folder, the SID, the state (reads the Task Scheduler), our own listener.
    #[cfg(windows)]
    #[test]
    fn looks_at_this_pc_without_rights() {
        let pf = program_files().expect("ProgramFilesDir");
        assert!(pf.is_absolute() && helper_exe().unwrap().starts_with(&pf));
        assert!(valid_sid(&current_sid().expect("SID")));
        let (version, task) = state();
        eprintln!("helper: {version:?}, task: {task}, split admin: {}", split_admin());
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let rows = win::listeners_for_test();
        assert!(rows.iter().any(|(ip, p, pid)| *ip == std::net::Ipv4Addr::LOCALHOST && *p == port && *pid == std::process::id()), "{rows:?}");
    }

    /// The elevated side reads nothing from the environment and starts no programs (hosts.rs `flush_dns` names
    /// ipconfig.exe by the system folder); the order of its checks.
    #[test]
    fn the_elevated_side_trusts_nothing_around_it() {
        let me = include_str!("helper.rs").replace("\r\n", "\n");
        let code = &me[..me.find("#[cfg(test)]\nmod tests").unwrap()];
        for bad in ["env::var", "temp_dir", "Command::new", "%ProgramFiles%\"", "home_dir", "current_dir"] {
            assert!(!code.contains(bad), "{bad}");
        }
        let task = &code[code.find("pub fn task_main(").unwrap()..];
        let at = |what: &str| task.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("harden_dlls();") < at("parse_request(args)"));
        assert!(at("parse_request(args)") < at("launcher_of(&watch, false)"));
        assert!(at("launcher_of(&watch, false)") < at("user_sid_of(raw(&launcher))"));
        assert!(at("user_sid_of(raw(&launcher))") < at("pick_listener(&listeners(), watch.pid)"));
        assert!(at("pick_listener(&listeners(), watch.pid)") < at("trusted_setup(news.as_deref())"));
        assert!(at("names(&setup, &rescue)") < at("crate::signin::block(&ip.to_string(), &names)"));
        assert!(at("crate::signin::block(&ip.to_string(), &names)") < at("crate::hosts::win::stay("));
        let install = &code[code.find("pub fn install_for(").unwrap()..];
        let install = &install[..install.find("\n    }\n").unwrap()];
        let at = |what: &str| install.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("user_sid_of(launcher)") < at("secure_dir(&root)?;"));
        assert!(at("secure_dir(&dir)?;") < at("std::fs::copy(&me, &fresh)"));
        assert!(at("sddl_safe(&s)") < at("sched::register("));
        assert!(at("sched::register(") < at("dir.join(VERSION_FILE)"));
    }

    // ------------------------------------------------------------ with real rights (README 9). Not run by `cargo test`:
    // each one is started by hand, in this order, on a PC where Windows may ask and the hosts file may change for a few
    // seconds (not while somebody plays: the sign-in names point at the test for that time). `COLDZ_EXE` — a built launcher
    // (the elevated copy must be the launcher, not the test program):
    //   set COLDZ_EXE=...\target\release\COLDZ Launcher.exe
    //   cargo test admin_ -- --ignored --test-threads=1 --nocapture

    #[cfg(windows)]
    fn launcher_exe() -> PathBuf {
        PathBuf::from(std::env::var("COLDZ_EXE").expect("COLDZ_EXE: the built launcher"))
    }

    /// The test program plays the launcher: it listens where the launcher would.
    #[cfg(windows)]
    fn listen() -> (std::net::TcpListener, std::net::IpAddr) {
        assert!(crate::hosts::installed().is_none(), "the hosts file has the launcher's block now: close the launcher first");
        crate::tunnel::bind_local().expect("127.0.0.1:443 or 127.88.0.1:443")
    }

    /// 1. One Windows prompt («Да»): the block as before, and the permission for good.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn admin_1_install_through_the_prompt() {
        use crate::hosts::win::{start_elevated_exe, Ask};
        assert!(split_admin(), "an administrator without the rights (UAC on)");
        let (_l, ip) = listen();
        let names = names(&trusted_setup(None), &[]).unwrap();
        let dir = std::env::temp_dir().join(format!("coldz-helper-admin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("hosts-block.txt");
        std::fs::write(&file, crate::signin::block(&ip.to_string(), &names)).unwrap();
        let ask = Ask::new().unwrap();
        let params = format!("--coldz-hosts \"{}\" {} --coldz-install", file.display(), ask.watch.args());
        let process = start_elevated_exe(&launcher_exe(), &params, 0).expect("the prompt");
        let helper = ask.wait(process, std::time::Duration::from_secs(60)).expect("ready").expect("stays");
        assert_eq!(crate::hosts::installed().map(|(a, n)| (a, n.len())), Some((ip.to_string(), names.len())));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < until && state() != (Some(VERSION), true) {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        eprintln!("state: {:?}", state());
        assert!(helper.stop(std::time::Duration::from_secs(12)));
        assert!(crate::hosts::installed().is_none());
        assert_eq!(state(), (Some(VERSION), true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 1s. As 1 with a name nobody uses in place of the sign-in names: the only one of the two that may run while
    /// somebody plays on this PC (18.12.2026: the owner was in the game). 2, 4 and 5 follow it as usual; 3 writes the
    /// real names and waits until nobody plays.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn admin_1s_install_with_a_spare_name() {
        use crate::hosts::win::{process_created, start_elevated_exe, Ask};
        use std::os::windows::io::AsRawHandle;
        assert!(split_admin(), "an administrator without the rights (UAC on)");
        let (_l, ip) = listen();
        let names = vec!["selftest.coldz.invalid".to_string()];
        let dir = std::env::temp_dir().join(format!("coldz-helper-admin-{}", std::process::id()));
        let sandbox = dir.join("sb");
        std::fs::create_dir_all(sandbox.join("CitizenFX")).unwrap();
        std::fs::create_dir_all(sandbox.join("FiveM").join("FiveM.app").join("data")).unwrap();
        let file = dir.join("hosts-block.txt");
        std::fs::write(&file, crate::signin::block(&ip.to_string(), &names)).unwrap();
        // the elevated copy stays only for a launcher that is its own exe (hosts.rs `launcher`): the built launcher
        // itself runs hidden in the sandbox, the test program asks in its name (the events are this program's)
        struct Kill(std::process::Child);
        impl Drop for Kill {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let launcher = Kill(std::process::Command::new(launcher_exe())
            .env("COLDZ_SANDBOX", &sandbox)
            .env("COLDZ_SANDBOX_HIDDEN", "1")
            .env("WEBVIEW2_USER_DATA_FOLDER", dir.join("wv"))
            .spawn()
            .expect("the built launcher"));
        std::thread::sleep(std::time::Duration::from_secs(3));
        let mut ask = Ask::new().unwrap();
        ask.watch.pid = launcher.0.id();
        ask.watch.created = process_created(launcher.0.as_raw_handle() as _).expect("the launcher runs");
        let params = format!("--coldz-hosts \"{}\" {} --coldz-install", file.display(), ask.watch.args());
        let process = start_elevated_exe(&launcher_exe(), &params, 0).expect("the prompt");
        let helper = ask.wait(process, std::time::Duration::from_secs(60)).expect("ready").expect("stays");
        assert_eq!(crate::hosts::installed(), Some((ip.to_string(), names.clone())));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < until && state() != (Some(VERSION), true) {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        eprintln!("state: {:?}", state());
        assert!(helper.stop(std::time::Duration::from_secs(12)));
        assert!(crate::hosts::installed().is_none());
        assert_eq!(state(), (Some(VERSION), true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 2. The rights of the folder, the exe and the task (no prompt: only reads).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn admin_2_rights_of_the_folder_and_the_task() {
        let (Some(root), Some(dir), Some(exe)) = (root_dir(), helper_dir(), helper_exe()) else { panic!("Program Files") };
        for p in [root, dir.clone(), exe.clone(), dir.join(VERSION_FILE)] {
            let s = sddl_of(&p).expect("SDDL");
            eprintln!("{}: {s}", p.display());
            assert!(sddl_safe(&s), "{}", p.display());
        }
        // what the task says about itself
        let sid = current_sid().unwrap();
        let xml = win::sched::with(|svc| unsafe {
            use windows::core::BSTR;
            svc.GetFolder(&BSTR::from(TASK_FOLDER))?.GetTask(&BSTR::from(task_name(&sid)))?.Xml().map(|x| x.to_string())
        })
        .expect("the task");
        eprintln!("{xml}");
        assert!(task_runs(&xml, &exe) && xml.contains("HighestAvailable") && !xml.contains("Trigger>"));
        // this user may not change it: registering it again without the rights is refused (a path in the admin-only
        // folder, in case this runs elevated by mistake)
        assert!(split_admin(), "run this one without the rights");
        let again = win::sched::register(&sid, &task_xml(&sid, &dir.join("nothing.exe"), &dir));
        assert!(again.is_err(), "the user changed the task");
        // nor write into the folder
        assert!(std::fs::write(dir.join("planted.dll"), b"x").is_err(), "the user wrote into the helper's folder");
    }

    /// 3. «Играть» with the permission: the task writes the block without a prompt and takes it out when asked; also
    /// when «the launcher» ends.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn admin_3_task_writes_and_stays() {
        let (l, ip) = listen();
        let want = names(&trusted_setup(None), &[]).unwrap();
        let h = request_on(None, &[]).expect("the task");
        let (at, names) = crate::hosts::installed().expect("the block");
        assert_eq!(at, ip.to_string());
        assert!(!crate::hosts_differ(&names, &want));
        assert!(h.alive());
        assert!(h.stop(std::time::Duration::from_secs(12)));
        assert!(!h.alive() && crate::hosts::installed().is_none());
        // the off request: nothing there, nothing happens
        assert!(request_off().is_ok());
        drop(l);
    }

    /// 4. Requests from «another program»: a made-up pid, a pid that does not listen on 443, a pid of another program,
    /// foreign words, a news.json without the signature: nothing is written.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn admin_4_task_refuses_strangers() {
        let before = crate::hosts::read();
        assert!(crate::hosts::installed().is_none(), "close the launcher first");
        let sid = current_sid().unwrap();
        let me = crate::hosts::win::Ask::new().unwrap().watch;
        let explorer_like = std::process::Command::new(crate::hosts::system_dir().join("ping.exe")).args(["-n", "20", "127.0.0.1"]).spawn().unwrap();
        for line in [
            format!("on 4 1 {NAME} - -"),
            // this test program, which listens nowhere
            format!("on {} {} {} - -", me.pid, me.created, me.name),
            format!("on {} 1 {NAME} - -", explorer_like.id()),
            format!("on {} {} {} \"C:\\Windows\\System32\\drivers\\etc\\hosts\" -", me.pid, me.created, me.name),
            "on 1 2 3 4 5 6 7".to_string(),
            "evil".to_string(),
            "on 1 2 3 \"C:\\x\\news.json\" --coldz-uninstall".to_string(),
        ] {
            let _ = win::sched::run(&sid, &line);
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
        assert_eq!(crate::hosts::read(), before);
        let mut p = explorer_like;
        let _ = p.kill();
    }

    /// 5. «Убрать» (one Windows prompt): the task and the folder are gone.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn admin_5_remove_through_the_prompt() {
        let process = crate::hosts::win::start_elevated_exe(&launcher_exe(), "--coldz-uninstall", 0).expect("the prompt");
        unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(crate::hosts::win::raw(&process), 120_000) };
        assert_eq!(crate::hosts::win::exit_code(&process), 0);
        assert_eq!(state(), (None, false));
        assert!(!helper_dir().unwrap().exists() || installed_version().is_none());
    }
}
