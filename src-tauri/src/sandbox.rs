//! 0.8.0: a test run of the launcher that cannot change this PC (README 7р, docs/ПРАВИЛА.md). Only for checks by the
//! developers: the variable `COLDZ_SANDBOX=<folder>`. Players never have it: for them nothing changes.
//!
//! With it set (any non-empty value; a folder that does not exist only means nothing is found there):
//!   * the game's files come from the folder: `<folder>\CitizenFX\gta5_settings.xml` and `fivem.cfg` (gfx.rs,
//!     texbudget.rs), FiveM's data `<folder>\FiveM\FiveM.app\data` (texfix.rs);
//!   * 0.9.1: the GTA folder FiveM uses (README 7ы) is read from and written to `<folder>\FiveM\FiveM.app\CitizenFX.ini`;
//!     the other copies of GTA 5 on this PC are not looked for;
//!   * a FiveM process counts as running only with `COLDZ_SANDBOX_RUNNING=1` (the real processes are not looked at:
//!     the developer's own FiveM may be open);
//!   * «Играть» is dry: the graphics and the texture budget are written into the folder, FiveM is not started, nothing
//!     is handed to Windows (no link, no handler in the registry, no CitizenFX.ini, no game file download);
//!   * nothing that changes Windows runs: the sign-in through the COLDZ server (hosts), the help with the connection
//!     (winws), «Удалить FiveM», «Закрыть FiveM», updates; the nick is not sent to the server;
//!   * the window shows without taking the focus; with `COLDZ_SANDBOX_HIDDEN=1` it is not shown at all (a check through
//!     WebView2's debugging port while someone plays on this PC).

use std::path::PathBuf;

const VAR: &str = "COLDZ_SANDBOX";

/// The sandbox is on: the variable is set to anything non-empty (fails closed: a wrong folder still means «on»).
pub fn on() -> bool {
    std::env::var_os(VAR).is_some_and(|v| !v.is_empty())
}

/// The sandbox folder. None: a normal run.
pub fn root() -> Option<PathBuf> {
    std::env::var_os(VAR).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// In the sandbox: «FiveM is running» only when the developer says so (`COLDZ_SANDBOX_RUNNING=1`).
pub fn fivem_running() -> bool {
    on() && std::env::var_os("COLDZ_SANDBOX_RUNNING").is_some_and(|v| v == "1")
}

/// In the sandbox: the window stays hidden (`COLDZ_SANDBOX_HIDDEN=1`).
pub fn hidden() -> bool {
    on() && std::env::var_os("COLDZ_SANDBOX_HIDDEN").is_some_and(|v| v == "1")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test` never runs with the variable: every other test sees a normal launcher.
    #[test]
    fn off_in_tests() {
        assert!(!on(), "COLDZ_SANDBOX is set for cargo test");
        assert_eq!(root(), None);
        assert!(!fivem_running() && !hidden());
    }
}
