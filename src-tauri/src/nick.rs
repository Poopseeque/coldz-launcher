//! Nickname on the COLDZ server (13.11.2026, Alexander: "set a nickname in the launcher that will then be the
//! nickname on the server"; "it can be changed any time, any nick — we are not an RP server").
//!
//! The launcher cannot reliably change the FiveM nickname itself: the "Nickname" field of FiveM's own menu lives in
//! FiveM's browser storage and always wins over `cl_nickname` in `%APPDATA%\CitizenFX\fivem.cfg`, and the query part
//! of `fivem://connect/<address>?...` never reaches the server (FiveM reads only `streamerMode` from it). So the
//! launcher tells OUR server directly, right before starting FiveM:
//!
//!   POST http://<server address>/z_menu/nick   {"nick": "...", "launcher": "<id of this install>"}
//!
//! The server (winter-server, resources/[z]/z_menu/server/nick.lua) checks the same rules plus staff words
//! ("admin", "создатель"...), answers at once, keeps the nick for 10 minutes for the player's IP and gives it to the
//! character when the player from that IP enters. An empty nick means "use my FiveM name".

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Same as the server (z_menu config `nick.maxBytes`, `nickMaxBytes`): 40 bytes of UTF-8 —
/// 20 Cyrillic or 40 Latin letters.
pub const MAX_BYTES: usize = 40;

/// Path of the server endpoint (resource z_menu, `SetHttpHandler`, path `/nick`).
pub const ENDPOINT_PATH: &str = "/z_menu/nick";

/// Latin and Cyrillic letters, digits, space, '-' and '_' (z_menu/shared/nick.lua `allowed`).
fn allowed(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || c == ' '
        || c == '-'
        || c == '_'
        || ('\u{410}'..='\u{44F}').contains(&c)
        || c == 'Ё'
        || c == 'ё'
}

fn letter_or_digit(c: char) -> bool {
    allowed(c) && !matches!(c, ' ' | '-' | '_')
}

/// Runs of spaces become one space, spaces at the ends are cut.
pub fn normalize(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The nick as the server will see it, or why it is not allowed: "chars" (other symbols, or no letter/digit at all)
/// or "long" (more than 40 bytes). An empty result is fine: "use my FiveM name". Staff words are checked by the server.
pub fn check(raw: &str) -> Result<String, &'static str> {
    let nick = normalize(raw);
    if nick.is_empty() {
        return Ok(nick);
    }
    if !nick.chars().all(allowed) || !nick.chars().any(letter_or_digit) {
        return Err("chars");
    }
    if nick.len() > MAX_BYTES {
        return Err("long");
    }
    Ok(nick)
}

/// `http://host:port/z_menu/nick`
pub fn endpoint(host: &str, port: u16) -> String {
    format!("http://{host}:{port}{ENDPOINT_PATH}")
}

// ---------------------------------------------------------------- what the launcher remembers

/// `<app config dir>\settings.json`: the last nick and a random id of this install (the server uses it only to tell
/// two launchers behind one IP apart).
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub nick: String,
    pub launcher_id: String,
    /// 0.3.2: FiveM.exe chosen by hand ("Choose FiveM.exe manually"), "" — search by itself (fivem.rs).
    pub fivem_path: String,
    /// 0.3.5: the address of the last route that answered (route.rs): the main server or a reserve route. A reserve
    /// route that answered last time is preferred among the reserve routes; the main server is always checked first.
    pub last_route: String,
    /// 0.4.0: the reserve route for the FiveM sign-in (signin.rs): "on" — the player turned it on (the launcher
    /// turns it on again at start while the sign-in hosts are cut), "" or "off" — not in use.
    pub signin_route: String,
    /// 0.5.0: the window's size and place at the last close (window.rs).
    pub window: Option<crate::window::Geometry>,
    /// 0.5.0: «Сворачивать в трей»: minimize hides the window to the tray icon next to the clock.
    pub tray: bool,
    /// 0.6.0: «Помощь со связью с FiveM» (zapret.rs): «Играть» starts winws first (one Windows prompt).
    pub netfix: bool,
    /// 0.7.6: «Бюджет текстур FiveM под видеокарту» turned off by the player (texbudget.rs). False (the default, also
    /// for settings.json of older versions): «Играть» raises FiveM's texture budget for the graphics card.
    pub tex_budget_off: bool,
    /// 0.8.0: «Бюджет текстур» in «Графика»: "auto" | "manual" | "off"; "" (settings of 0.7.6) — by `tex_budget_off`
    /// (texbudget.rs `mode_of`). `tex_budget_off` is kept in step, so an older launcher reads the same choice.
    pub tex_budget_mode: String,
    /// 0.8.0: the level of «Вручную», 0..20 (5 % a step, as FiveM's slider).
    pub tex_budget_level: u32,
    /// 0.8.0: «Графика при входе» (gfx.rs): "potato" | "medium" | "good"; "" — «Не трогать» (the default).
    pub gfx_preset: String,
    /// 0.9.0: the first-run wizard (GTA 5, FiveM, connection) was gone through or closed: it does not open by itself again
    /// (it still opens from «Настройки»).
    pub wizard_done: bool,
    /// 0.9.2: «Всегда входить через сервер COLDZ» (signin.rs): «Играть» turns the sign-in through the COLDZ server on even
    /// when the sign-in answers straight (the game closes a few minutes after the sign-in when the player's network lets only
    /// some addresses through). False for settings.json of older versions.
    /// 0.9.9: what the box says only when the player chose himself (`signin_chosen`, signinauto.rs `chosen`).
    pub signin_always: bool,
    /// 0.9.9: the player clicked «Всегда входить через сервер COLDZ» himself: `signin_always` is his choice, on or off, and
    /// the launcher's own rules (signinauto.rs) do not count. False until he clicks; settings.json of 0.9.2–0.9.8 with
    /// `signinAlways: true` count as chosen (signinauto.rs `chosen`).
    pub signin_chosen: bool,
    /// 0.9.9: the sign-in through the COLDZ server has been needed on this PC once (the check said `via`, FiveM could not sign
    /// in or could not update): «Играть» turns it on by itself from then on (lib.rs `mark_signin_needed`).
    pub signin_needed: bool,
    /// 0.9.9: the player took the Windows permission back in «Настройки» (helper.rs): the prompt does not give it again
    /// until he allows it there.
    pub helper_off: bool,
}

pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(s).unwrap_or_default())
}

/// 32 hex characters. Not a secret: only tells launchers apart, so std's randomly keyed hasher is enough.
pub fn new_launcher_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut out = String::with_capacity(32);
    for part in 0..2u8 {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(nanos);
        h.write_u32(std::process::id());
        h.write_u8(part);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

// ---------------------------------------------------------------- the server's answer

/// What the UI gets after "Play".
#[derive(Serialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NickResult {
    /// "ok" — the server took the nick; "rejected" — it did not (see `reason`), FiveM is not started;
    /// "unreachable" — no answer (old server, no internet): FiveM starts anyway with the nick the player had.
    pub status: &'static str,
    /// The nick as sent ("" = FiveM name).
    pub nick: String,
    /// "chars" | "long" | "reserved" | "often" | "bad" | "empty"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl NickResult {
    pub fn unreachable(nick: &str) -> Self {
        NickResult { status: "unreachable", nick: nick.to_string(), reason: None }
    }
}

const REASONS: [&str; 6] = ["chars", "long", "reserved", "often", "bad", "empty"];

/// HTTP status + JSON body of the server -> result. Unknown reasons become "bad", any other status — "unreachable"
/// (404: the server has no nickname support yet).
pub fn interpret(status: u16, body: Option<&serde_json::Value>, sent: &str) -> NickResult {
    let rejected = |reason: &str| NickResult {
        status: "rejected",
        nick: sent.to_string(),
        reason: Some(if REASONS.contains(&reason) { reason } else { "bad" }.to_string()),
    };
    match (status, body) {
        (429, _) => rejected("often"),
        (200, Some(b)) if b.get("ok").and_then(|v| v.as_bool()) == Some(true) => {
            NickResult { status: "ok", nick: sent.to_string(), reason: None }
        }
        (200, Some(b)) => rejected(b.get("reason").and_then(|r| r.as_str()).unwrap_or("bad")),
        _ => NickResult::unreachable(sent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn same_rules_as_the_server() {
        for ok in ["Снег", "John_Doe-1", "Вася Pupkin", "ЁжЁ", "X", "7", "Observer"] {
            assert_eq!(check(ok), Ok(ok.to_string()), "{ok}");
        }
        assert_eq!(check("  Вася   Пупкин  "), Ok("Вася Пупкин".into()));
        assert_eq!(check("a\tb"), Ok("a b".into()));
        assert_eq!(check("   "), Ok(String::new()));
        for bad in ["★Ivan★", "中文", "---___", "a.b", "<b>", "Ник!"] {
            assert_eq!(check(bad), Err("chars"), "{bad}");
        }
        assert_eq!(check(&"Ж".repeat(20)), Ok("Ж".repeat(20)));
        assert_eq!(check(&"Ж".repeat(21)), Err("long"));
        assert_eq!(check(&"a".repeat(40)), Ok("a".repeat(40)));
        assert_eq!(check(&"a".repeat(41)), Err("long"));
    }

    #[test]
    fn endpoint_url() {
        assert_eq!(endpoint("92.118.11.28", 28683), "http://92.118.11.28:28683/z_menu/nick");
    }

    #[test]
    fn server_answers() {
        let ok = interpret(200, Some(&json!({ "ok": true, "nick": "Снег" })), "Снег");
        assert_eq!(ok, NickResult { status: "ok", nick: "Снег".into(), reason: None });
        let reserved = interpret(200, Some(&json!({ "ok": false, "reason": "reserved" })), "Админ");
        assert_eq!(reserved.status, "rejected");
        assert_eq!(reserved.reason.as_deref(), Some("reserved"));
        let weird = interpret(200, Some(&json!({ "ok": false, "reason": "<script>" })), "x");
        assert_eq!(weird.reason.as_deref(), Some("bad"));
        assert_eq!(interpret(429, None, "x").reason.as_deref(), Some("often"));
        assert_eq!(interpret(404, Some(&json!({ "ok": false, "reason": "path" })), "x").status, "unreachable");
        assert_eq!(interpret(500, None, "x").status, "unreachable");
        assert_eq!(interpret(200, None, "x").status, "unreachable");
    }

    #[test]
    fn settings_round_trip_and_ids() {
        let dir = std::env::temp_dir().join(format!("coldz-nick-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(load(&path), Settings::default());
        let s = Settings { nick: "Снег".into(), launcher_id: new_launcher_id(), fivem_path: r"D:\Игры\FiveM\FiveM.exe".into(), last_route: "177.3.198.34:30120".into(), signin_route: "on".into(), window: Some(crate::window::Geometry { x: 10.0, y: 20.0, w: 1200.0, h: 700.0, maximized: false }), tray: true, netfix: true, tex_budget_off: true, tex_budget_mode: "manual".into(), tex_budget_level: 14, gfx_preset: "potato".into(), wizard_done: true, signin_always: true, signin_chosen: true, signin_needed: true, helper_off: true };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"fivemPath\""));
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"texBudgetOff\": true"));
        // 0.8.0: the graphics and the budget mode
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"gfxPreset\": \"potato\"") && text.contains("\"texBudgetMode\": \"manual\"") && text.contains("\"texBudgetLevel\": 14"));
        // settings.json of 0.7.6: «Не трогать» and the mode by the old switch
        std::fs::write(&path, r#"{"nick":"Снег","texBudgetOff":true}"#).unwrap();
        let old = load(&path);
        assert_eq!((old.gfx_preset.as_str(), old.tex_budget_mode.as_str(), old.tex_budget_level, old.tex_budget_off), ("", "", 0, true));
        // 0.7.6: settings.json of 0.7.5 (no texBudgetOff): the texture budget switch is on
        std::fs::write(&path, r#"{"nick":"Снег","tray":true,"netfix":false}"#).unwrap();
        assert!(!load(&path).tex_budget_off);
        // settings.json of 0.3.0–0.3.1 (no fivemPath) still loads: the nick and id stay
        std::fs::write(&path, r#"{"nick":"Снег","launcherId":"abc"}"#).unwrap();
        assert_eq!(load(&path), Settings { nick: "Снег".into(), launcher_id: "abc".into(), ..Default::default() });
        // 0.9.9: settings.json of 0.9.2–0.9.8: the ticked box was the player's choice (true/true), the unticked one only the
        // default (not chosen: the launcher's rules apply)
        std::fs::write(&path, r#"{"nick":"Снег","signinAlways":true}"#).unwrap();
        let ticked = load(&path);
        assert!(crate::signinauto::chosen(ticked.signin_chosen, ticked.signin_always) && ticked.signin_always && !ticked.signin_needed);
        assert_eq!(crate::signinauto::decide(ticked.signin_chosen, ticked.signin_always, false, false), (true, crate::signinauto::Reason::Chosen));
        std::fs::write(&path, r#"{"nick":"Снег","signinAlways":false,"wizardDone":true}"#).unwrap();
        let unticked = load(&path);
        assert!(!crate::signinauto::chosen(unticked.signin_chosen, unticked.signin_always));
        assert_eq!(crate::signinauto::decide(unticked.signin_chosen, unticked.signin_always, false, true), (true, crate::signinauto::Reason::Region));
        // saved by 0.9.9: both new keys are written
        save(&path, &Settings { signin_chosen: true, signin_needed: true, ..Default::default() }).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"signinChosen\": true") && text.contains("\"signinNeeded\": true") && text.contains("\"signinAlways\": false"));
        std::fs::write(&path, "{broken").unwrap();
        assert_eq!(load(&path), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);

        let (a, b) = (new_launcher_id(), new_launcher_id());
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
