//! FiveM could not sign in: «Failed to connect to authentication services» (0.9.5, 11.12.2026).
//!
//! What was: a player's video, 11.12. «Связь с серверами» all green (the launcher's own checks of the sign-in names
//! went straight), so «Играть» did not turn on «Вход через сервер COLDZ»; FiveM started and showed «Ошибка
//! подключения. Failed to connect to authentication services in a reasonable timespan, please try again later.», the
//! same on every retry. The provider lets the launcher's short checks through and cuts FiveM's own sign-in (README 7г);
//! the fix is the box «Всегда входить через сервер COLDZ», which the player did not know about.
//!
//! Now the watcher of the start (trapretry.rs `watch`) also reads FiveM's log for this error; the window then offers one
//! click: tick the box, close FiveM, «Играть» again (app.js `onFivemSigninFail`). Nothing is done without the click: the
//! Windows prompt of the sign-in through the COLDZ server must follow the player's own click.
//!
//! 0.9.9 (Alexander 18.12: «всё, что сейчас кнопки и галочки, должно происходить само»): the click is asked only of a
//! player who turned the sign-in through the COLDZ server off himself (signinauto.rs `refused`). Everybody else: the
//! launcher remembers it is needed on this PC, closes FiveM and presses «Играть» itself, which turns it on (the Windows
//! prompt comes after the line that announces it, as with «Error updating FiveM» in 0.9.8); it was on already — again after
//! a pause, through the next relay that answers. At most trapretry.rs `MAX_AUTO` times (README 8).
//!
//! What FiveM writes (a player's `CitizenFX_log_2026-12-07T203718.log`, E:/COLDZ-work/краши_0712): while it waits, a
//! progress line every ~0.1 s, `UV loop: httpClient/ OnConnectionProgress: Connecting to authentication services. Please
//! wait..` (a slow but working sign-in writes it too: not the failure), then once
//! `UV loop: httpClient/ OnConnectionError: Failed to connect to authentication services in a reasonable timespan, please
//! try again later.` Other `OnConnectionError` lines of our PCs («Failed to connect to server after 3 attempts», «Failed
//! to fetch server variables. Failed to connect to <ip> port …», «Connection rejected by server: …») are not the
//! sign-in.

/// The longest piece of the line that goes into the launcher's log.
const LINE_MAX: usize = 300;

/// This line of FiveM's log is the failed sign-in. Case does not matter; the waiting line (`OnConnectionProgress:
/// Connecting to authentication services`) is not it.
pub fn fail_in_line(line: &str) -> bool {
    let low = line.to_ascii_lowercase();
    low.contains("authentication services") && (low.contains("failed to connect") || low.contains("onconnectionerror"))
}

/// The failed sign-in anywhere in this text (the end of the log): the line, trimmed for the launcher's log.
pub fn fail_in(text: &str) -> Option<String> {
    let line = text.lines().find(|l| fail_in_line(l))?.trim();
    // from FiveM's own words on: the time and thread columns say nothing to support
    let from = line.find("OnConnectionError").unwrap_or(0);
    let cut: String = line[from..].chars().take(LINE_MAX).collect();
    Some(cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    // a player's CitizenFX_log_2026-12-07T203718.log, line 373
    const FAIL: &str = "[     55625] [b3889_GTAProce]  UV loop: httpClient/ OnConnectionError: Failed to connect to authentication services in a reasonable timespan, please try again later.";
    const WAIT: &str = "[     50484] [b3889_GTAProce]  UV loop: httpClient/ OnConnectionProgress: Connecting to authentication services. Please wait..";

    #[test]
    fn the_failure_line() {
        assert!(fail_in_line(FAIL));
        // the text of FiveM's window, as a player would paste it, and in other case
        assert!(fail_in_line("Failed to connect to authentication services in a reasonable timespan, please try again later."));
        assert!(fail_in_line("FAILED TO CONNECT TO AUTHENTICATION SERVICES"));
        assert!(fail_in_line("OnConnectionError: Authentication services did not answer"));
    }

    #[test]
    fn not_the_failure() {
        // the waiting line: a slow sign-in that may still work
        assert!(!fail_in_line(WAIT));
        // other connection errors of our own PCs' logs: the server, not the sign-in
        for l in [
            "[  1234] [b3889_GTAProce]  UV loop: httpClient/ OnConnectionError: Failed to connect to server after 3 attempts.",
            "OnConnectionError: Failed to fetch server variables. Failed to connect to 100.33.115.202 port 30160 after 2050 ms: Connection refused - CURL error code 7 (Couldn't connect to server)",
            "OnConnectionError: Connection rejected by server: The server is starting up.",
            "OnConnectionError: Failed handshake to server http://127.0.0.1:30224/ - transfer closed with outstanding read data remaining - CURL error code 18 (Transferred a partial file).",
            "[    118047] [    DumpServer]                 6020/ Early-exit trap",
            "",
        ] {
            assert!(!fail_in_line(l), "{l}");
        }
    }

    #[test]
    fn whole_log() {
        let log = format!("{WAIT}\n{WAIT}\n{FAIL}\n[118047] [    DumpServer] 6020/ Early-exit trap\n");
        assert_eq!(
            fail_in(&log).as_deref(),
            Some("OnConnectionError: Failed to connect to authentication services in a reasonable timespan, please try again later.")
        );
        assert_eq!(fail_in(&format!("{WAIT}\n{WAIT}\n")), None);
        assert_eq!(fail_in(""), None);
        // a very long line is cut, at a character
        let long = format!("Failed to connect to authentication services {}", "ж".repeat(1000));
        assert_eq!(fail_in(&long).unwrap().chars().count(), LINE_MAX);
    }
}
