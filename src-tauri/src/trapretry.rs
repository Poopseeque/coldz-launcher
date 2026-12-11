//! Automatic re-join after FiveM's «Early-exit trap» (10.12.2026).
//!
//! What was: players got «Early-exit trap» while loading into COLDZ: 5–24 a day since 5.12, ~22 players a week
//! (z_chat_leaves on the live server). Three player dumps and one from our own dev PC (local server, Steam copy, nothing
//! injected) show the same thing: the game's main thread jumps to an address in the first page of the game image
//! (`c0000005 at 0x1400010xx`, FiveM's trap stubs) in plain game init (CVehicleMetadataMgr, CExtraContentWrapper), and
//! FiveM's protection ends the game. A race inside FiveM: the same player joins on the 2nd or 3rd try, the same client
//! on our PC a minute later. Report to Cfx: E:/COLDZ-work/cfx_report_1012.
//!
//! The launcher cannot fix it, it can hide it: after «Играть» started FiveM it watches FiveM's own log of that start;
//! a trap there — it closes FiveM (the crash window keeps its processes alive, a new start would be «stuck») and the
//! window presses «Играть» again, at most [`MAX_AUTO`] times in a row (app.js `fivem-trap`). Anything else (a real crash,
//! the player closing FiveM) is left alone.
//!
//! 0.9.5: the same watcher also sees FiveM's failed sign-in (signinfail.rs) and stops there: no automatic «Играть», the
//! window asks the player (lib.rs `fivem-signin-fail`).
//!
//! The pure part (what a log line means, which log belongs to this start) is tested here; the loop only reads files.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// Automatic re-joins after one «Играть» pressed by the player (the window counts them).
pub const MAX_AUTO: u32 = 3;
/// How long after a start the log is watched: most traps come 1–3 min after the join starts, some after 5 min.
pub const WATCH_FOR: Duration = Duration::from_secs(15 * 60);
const POLL: Duration = Duration::from_secs(2);
/// The trap is in the log, the crash dump may still be written: wait for FiveM to say it is captured, at most this.
const DUMP_WAIT: Duration = Duration::from_secs(10);
/// FiveM is gone and no trap came: watching stops (the player closed it). Not at once: FiveM.exe hands over to the
/// game process while starting.
const GONE_GRACE: Duration = Duration::from_secs(60);
/// Read only the end of the log (FiveM's logs grow to a few MB in a session).
const TAIL: u64 = 96 * 1024;

/// The trap in one line of FiveM's log: the signature to report (`0x140001050`, `Early-exit trap`), None — not the trap.
/// FiveM writes it twice: the game thread (`Error: An exception occurred (c0000005 at 0x140001050) during ...`) and the
/// crash window's text (`Early-exit trap`). Only addresses inside 0x140001000..0x140001fff count: the game never runs
/// code there (the image header page), any other address is an ordinary crash and is not retried.
pub fn trap_in_line(line: &str) -> Option<String> {
    if line.contains("Early-exit trap") {
        return Some("Early-exit trap".into());
    }
    let at = line.find("c0000005 at 0x")? + "c0000005 at ".len();
    let addr: String = line[at..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    let hex = addr.strip_prefix("0x")?;
    let v = u64::from_str_radix(hex, 16).ok()?;
    (0x1_4000_1000..=0x1_4000_1fff).contains(&v).then_some(addr)
}

/// The trap anywhere in this text (the end of the log).
pub fn trap_in(text: &str) -> Option<String> {
    text.lines().find_map(trap_in_line)
}

/// FiveM's crash handler has written the dump: closing FiveM now loses nothing.
pub fn dump_captured(text: &str) -> bool {
    text.contains("Process crash captured")
}

/// The log of this start: the newest `CitizenFX_log_*.log` written since `since` (a start makes a new file).
pub fn log_of_start(logs: &[(PathBuf, SystemTime)], since: SystemTime) -> Option<PathBuf> {
    logs.iter()
        .filter(|(p, at)| {
            *at >= since
                && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("CitizenFX_log_") && n.ends_with(".log"))
        })
        .max_by_key(|(_, at)| *at)
        .map(|(p, _)| p.clone())
}

fn list_logs(dir: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let at = m.created().ok().max(m.modified().ok())?;
            Some((e.path(), at))
        })
        .collect()
}

fn read_tail(p: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(p) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(TAIL)));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Only the newest watcher acts: a new «Играть» (by the player or automatic) makes the older one stop.
fn generation() -> &'static AtomicU64 {
    static GEN: AtomicU64 = AtomicU64::new(0);
    &GEN
}

/// Stops any watcher (the player pressed «Играть» himself while one runs, or the launcher starts a new one).
pub fn new_generation() -> u64 {
    generation().fetch_add(1, Ordering::SeqCst) + 1
}

/// The watcher of generation `gen` is still the newest.
pub fn is_current(gen: u64) -> bool {
    generation().load(Ordering::SeqCst) == gen
}

/// What the watcher saw in the log of the start.
#[derive(Debug, PartialEq, Eq)]
pub enum Seen {
    /// The trap, its signature, once FiveM wrote the dump (or [`DUMP_WAIT`] passed).
    Trap(String),
    /// 0.9.5: FiveM could not sign in (signinfail.rs), FiveM's line. Left open: the window asks the player first.
    SigninFail(String),
}

/// Watches the log of the FiveM start made at `since` (blocking: run it on its own thread). `current`: this watcher is
/// still the newest ([`is_current`]); `fivem_alive`: any FiveM process runs. Returns the first thing seen ([`Seen`]),
/// once per start; None: nothing within [`WATCH_FOR`], FiveM closed, or a newer start took over.
pub fn watch(logs_dir: &Path, since: SystemTime, current: impl Fn() -> bool, fivem_alive: impl Fn() -> bool) -> Option<Seen> {
    let started = Instant::now();
    let mut found: Option<(String, Instant)> = None;
    while started.elapsed() < WATCH_FOR {
        std::thread::sleep(POLL);
        if !current() {
            return None;
        }
        // a second earlier than the start: FiveM may create its log in the same second the launcher noted
        let log = log_of_start(&list_logs(logs_dir), since - Duration::from_secs(2));
        let text = log.as_deref().map(read_tail).unwrap_or_default();
        if let Some((sig, at)) = &found {
            if dump_captured(&text) || at.elapsed() >= DUMP_WAIT {
                return Some(Seen::Trap(sig.clone()));
            }
            continue;
        }
        // 0.9.5: the failed sign-in first: a trap after it (a player 7.12, a minute later) is not retried, «Играть» again
        // would fail the same way; the window offers the sign-in through the COLDZ server instead
        if let Some(line) = crate::signinfail::fail_in(&text) {
            return Some(Seen::SigninFail(line));
        }
        if let Some(sig) = trap_in(&text) {
            if dump_captured(&text) {
                return Some(Seen::Trap(sig));
            }
            found = Some((sig, Instant::now()));
            continue;
        }
        if started.elapsed() >= GONE_GRACE && !fivem_alive() {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trap_lines() {
        // our dev PC, 10.12.2026 02:05 UTC
        let l = "[     41578] [b3889_GTAProce]             MainThrd/ Error: An exception occurred (c0000005 at 0x140001050) during execution of the INIT_BEFORE_MAP_LOADED function for CVehicleMetadataMgr. The game will be terminated.";
        assert_eq!(trap_in_line(l).as_deref(), Some("0x140001050"));
        // a player's crash window text
        assert_eq!(trap_in_line("[    130688] [    DumpServer]                17288/ Early-exit trap").as_deref(), Some("Early-exit trap"));
        // the live server's disconnect reason
        assert_eq!(
            trap_in_line("An exception occurred (c0000005 at 0x14000101c) during execution of the INIT_SESSION function for CExtraContentWrapper. The game will be terminated.").as_deref(),
            Some("0x14000101c")
        );
        assert_eq!(trap_in_line("(c0000005 at 0x140001fff)").as_deref(), Some("0x140001fff"));
    }

    #[test]
    fn ordinary_crashes_are_not_the_trap() {
        // a real crash in game code: not retried (it would come back every time)
        assert_eq!(trap_in_line("An exception occurred (c0000005 at 0x1416cdb27) during execution of the INIT_SESSION function"), None);
        assert_eq!(trap_in_line("(c0000005 at 0x140000fff)"), None);
        assert_eq!(trap_in_line("(c0000005 at 0x140002000)"), None);
        assert_eq!(trap_in_line("RAGE error: ERR_STR_INFO_2"), None);
        assert_eq!(trap_in_line("DirectX encountered an unrecoverable error: DXGI_ERROR_DEVICE_REMOVED"), None);
        assert_eq!(trap_in_line("c0000005 at 0xZZ"), None);
        assert_eq!(trap_in_line(""), None);
    }

    #[test]
    fn whole_log() {
        let log = "[1] MainThrd/ loading\n[2] MainThrd/ Error: An exception occurred (c0000005 at 0x140001050) during x\n[3] [    DumpServer] Process crash captured. Crash dialog content:\n";
        assert_eq!(trap_in(log).as_deref(), Some("0x140001050"));
        assert!(dump_captured(log));
        assert!(!dump_captured("[1] loading"));
        assert_eq!(trap_in("[1] loading\n[2] connected\n"), None);
    }

    #[test]
    fn log_of_this_start() {
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let s = |n: u64| t0 + Duration::from_secs(n);
        let logs = vec![
            (PathBuf::from("CitizenFX_log_old.log"), t0 - Duration::from_secs(600)),
            (PathBuf::from("CitizenFX_log_a.log"), s(3)),
            (PathBuf::from("CitizenFX_log_b.log"), s(40)),
            (PathBuf::from("other.txt"), s(90)),
        ];
        assert_eq!(log_of_start(&logs, t0), Some(PathBuf::from("CitizenFX_log_b.log")));
        // only an old log: nothing of this start yet
        assert_eq!(log_of_start(&logs[..1], t0), None);
    }

    #[test]
    fn newer_start_stops_the_watcher() {
        let g = new_generation();
        assert!(is_current(g));
        new_generation();
        assert!(!is_current(g));
        let dir = std::env::temp_dir().join(format!("coldz_trap_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // the first poll sees it is not current and returns at once (after one POLL)
        assert_eq!(watch(&dir, SystemTime::now(), || false, || true), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trap_then_dump_in_a_real_file() {
        let dir = std::env::temp_dir().join(format!("coldz_trap_file_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let since = SystemTime::now();
        std::fs::write(
            dir.join("CitizenFX_log_2026-12-10T020508.log"),
            "[41578] MainThrd/ Error: An exception occurred (c0000005 at 0x140001050) during execution\n[43625] [    DumpServer] Process crash captured. Crash dialog content:\n",
        )
        .unwrap();
        assert_eq!(watch(&dir, since, || true, || true), Some(Seen::Trap("0x140001050".into())));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 0.9.5: FiveM could not sign in (a player's log 7.12: the trap came a minute after it): the sign-in, not the trap
    #[test]
    fn signin_fail_in_a_real_file() {
        let dir = std::env::temp_dir().join(format!("coldz_signin_file_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let since = SystemTime::now();
        std::fs::write(
            dir.join("CitizenFX_log_2026-12-11T193000.log"),
            "[50484] [b3889_GTAProce]  UV loop: httpClient/ OnConnectionProgress: Connecting to authentication services. Please wait..\n\
             [55625] [b3889_GTAProce]  UV loop: httpClient/ OnConnectionError: Failed to connect to authentication services in a reasonable timespan, please try again later.\n\
             [118047] [    DumpServer]                 6020/ Early-exit trap\n\
             [118047] [    DumpServer]                 6020/ Process crash captured. Crash dialog content:\n",
        )
        .unwrap();
        assert_eq!(
            watch(&dir, since, || true, || true),
            Some(Seen::SigninFail(
                "OnConnectionError: Failed to connect to authentication services in a reasonable timespan, please try again later.".into()
            ))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
