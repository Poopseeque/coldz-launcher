//! 0.9.0 (7.12, README 7ф-7х): what the launcher tells the COLDZ server and asks it around «Играть».
//!
//! * Launch statistics (`POST /z_menu/launch`): one record per «Играть» `{version, route, zapret, tunnel, lang, result,
//!   fail_kind, u}`. No nick, no IP kept by the server, no PC name. `u` is 16 hex characters of SHA-256 of this install's
//!   id and the UTC date: the server only counts different launchers per day, tomorrow `u` is another and does not link.
//!   Alexander 7.12: in a week, how many go through the reserve servers and the connection helper.
//! * The queue (`POST /z_menu/queue {launcher}`): when the server is full, «Вы N-й в очереди, ~M мин» (a subscriber:
//!   «очередь без ожидания»).
//! * The clan (`POST /z_menu/clan {launcher}`): who of the player's clan plays now. The server knows the player by the
//!   install id (z_anticheat ties it to the license by the session code or the player's own IP) or by the launcher's IP.
//!
//! The server side: winter-server `z_menu` server/launcherapi.lua (tests/z_menu/launcher9_0712_spec.lua).

use serde::Serialize;

pub const LAUNCH_PATH: &str = "/z_menu/launch";
pub const QUEUE_PATH: &str = "/z_menu/queue";
pub const CLAN_PATH: &str = "/z_menu/clan";

/// Why «Играть» did not reach FiveM: the window's error keys the server counts (others: "other").
const FAILS: [&str; 8] = ["fivem_missing", "fivem_stuck", "link_blocked", "launch_failed", "no_address", "nick", "net", "cancelled"];
const LANGS: [&str; 4] = ["ru", "en", "es", "pt-BR"];

/// The anonymous id of the day: SHA-256("<install id>|<YYYY-MM-DD>"), first 16 hex characters.
pub fn daily_id(launcher_id: &str, day: &str) -> String {
    let d = ring::digest::digest(&ring::digest::SHA256, format!("{launcher_id}|{day}").as_bytes());
    d.as_ref().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// 'YYYY-MM-DD' (UTC) of a unix time.
pub fn day_of(secs: u64) -> String {
    crate::fivem::utc_stamp(secs)[..10].to_string()
}

/// The record of one «Играть». `fail` — the window's error key when it did not reach FiveM.
pub fn launch_body(launcher_id: &str, now: u64, reserve: bool, zapret: bool, tunnel: bool, lang: &str, fail: Option<&str>) -> serde_json::Value {
    let onoff = |b: bool| if b { "on" } else { "off" };
    let mut v = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "route": if reserve { "reserve" } else { "main" },
        "zapret": onoff(zapret),
        "tunnel": onoff(tunnel),
        "lang": if LANGS.contains(&lang) { lang } else { "other" },
        "result": if fail.is_some() { "fail" } else { "ok" },
        "u": daily_id(launcher_id, &day_of(now)),
    });
    if let Some(f) = fail {
        v["fail_kind"] = serde_json::Value::from(if FAILS.contains(&f) { f } else { "other" });
    }
    v
}

/// The queue line: Some only when the server is full or players are waiting.
#[derive(Serialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    /// The place the player would get now (1 = next).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
    /// About how many minutes; None when the server cannot tell yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    /// A subscriber: the queue without waiting (z_donate perk).
    pub priority: bool,
    /// The server is full.
    pub full: bool,
}

pub fn parse_queue(v: &serde_json::Value) -> Option<Queue> {
    if v.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        return None;
    }
    let full = v.get("full").and_then(|x| x.as_bool()).unwrap_or(false);
    let num = |k: &str| v.get(k).and_then(|x| x.as_u64()).filter(|n| *n > 0 && *n < 10_000).map(|n| n as u32);
    let position = num("position");
    if !full && position.is_none() {
        return None;
    }
    Some(Queue { position, minutes: num("minutes"), priority: v.get("priority").and_then(|x| x.as_bool()).unwrap_or(false), full })
}

/// Who of the player's clan plays now: Some only with a clan and somebody online.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Clan {
    pub name: String,
    pub online: Vec<String>,
}

pub fn parse_clan(v: &serde_json::Value) -> Option<Clan> {
    if v.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        return None;
    }
    let name = v.get("clan").and_then(|x| x.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty())?;
    let online: Vec<String> = v
        .get("online")?
        .as_array()?
        .iter()
        .filter_map(|x| x.as_str())
        .map(|s| s.chars().filter(|c| !c.is_control()).take(24).collect::<String>())
        .filter(|s| !s.trim().is_empty())
        .take(8)
        .collect();
    if online.is_empty() {
        return None;
    }
    Some(Clan { name: name.chars().take(32).collect(), online })
}

/// `POST <base><path> <body>` → the JSON answer (None: no answer, not 200, not JSON).
pub async fn post_json(client: &reqwest::Client, url: &str, body: &serde_json::Value) -> Option<serde_json::Value> {
    let resp = client.post(url).json(body).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json().await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_has_no_nick_ip_or_pc_name() {
        let v = launch_body("0123456789abcdef0123456789abcdef", 1_796_000_000, true, true, false, "pt-BR", None);
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(sorted, ["lang", "result", "route", "tunnel", "u", "version", "zapret"]);
        assert_eq!(v["route"], "reserve");
        assert_eq!(v["zapret"], "on");
        assert_eq!(v["tunnel"], "off");
        assert_eq!(v["result"], "ok");
        assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
        // the install id itself never leaves
        assert!(!v.to_string().contains("0123456789abcdef0123456789abcdef"));
        let f = launch_body("x", 0, false, false, true, "de", Some("link_blocked"));
        assert_eq!((f["result"].as_str(), f["fail_kind"].as_str(), f["lang"].as_str()), (Some("fail"), Some("link_blocked"), Some("other")));
        assert_eq!(launch_body("x", 0, false, false, false, "ru", Some("chars")).get("fail_kind").unwrap(), "other");
    }

    #[test]
    fn the_daily_id_changes_every_day() {
        let a = daily_id("abc", "2026-12-07");
        assert_eq!(a.len(), 16);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(a, daily_id("abc", "2026-12-07"));
        assert_ne!(a, daily_id("abc", "2026-12-08"));
        assert_ne!(a, daily_id("abd", "2026-12-07"));
        assert_eq!(day_of(1_796_000_000), "2026-11-30");
        // the same as the server checks: 16 hex
        assert_eq!(daily_id("", "1970-01-01").len(), 16);
    }

    #[test]
    fn queue_answers() {
        let q = parse_queue(&serde_json::json!({"ok": true, "full": true, "known": true, "position": 8, "minutes": 4, "priority": false})).unwrap();
        assert_eq!(q, Queue { position: Some(8), minutes: Some(4), priority: false, full: true });
        // full, the server cannot count (no qbx_core patch)
        assert_eq!(parse_queue(&serde_json::json!({"ok": true, "full": true, "known": false})).unwrap().position, None);
        assert!(parse_queue(&serde_json::json!({"ok": true, "full": false, "queue": 0})).is_none());
        assert!(parse_queue(&serde_json::json!({"ok": false})).is_none());
        assert!(parse_queue(&serde_json::json!({"ok": true, "full": true, "position": 0})).unwrap().position.is_none());
        let p = parse_queue(&serde_json::json!({"ok": true, "full": true, "position": 2, "priority": true})).unwrap();
        assert!(p.priority);
    }

    #[test]
    fn clan_answers() {
        let c = parse_clan(&serde_json::json!({"ok": true, "clan": "Север", "online": ["Лёд", "Иней", "", 5]})).unwrap();
        assert_eq!(c, Clan { name: "Север".into(), online: vec!["Лёд".into(), "Иней".into()] });
        assert!(parse_clan(&serde_json::json!({"ok": true, "clan": false})).is_none());
        assert!(parse_clan(&serde_json::json!({"ok": true, "clan": "Север", "online": []})).is_none());
        assert!(parse_clan(&serde_json::json!({"ok": true, "clan": false, "known": false})).is_none());
        let long = parse_clan(&serde_json::json!({"ok": true, "clan": "x", "online": ["a\u{0007}".repeat(40)]})).unwrap();
        assert_eq!(long.online[0].chars().count(), 24);
        assert!(!long.online[0].contains('\u{0007}'));
    }
}
