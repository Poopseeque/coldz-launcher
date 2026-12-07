//! 7.12 (0.9.0, README 7у): the one-time session code for z_guard in the game. Behind a relay every player has the relay's
//! IP, so the server cannot tell by IP whose launcher a session is («Требовать лаунчер» had a hole there). The server
//! gives the launcher a code with every anticheat answer (anticheat.rs); this tiny HTTP responder on 127.0.0.1 hands it
//! to the z_guard NUI page (`https://cfx-nui-z_guard`), which sends it to the server, and the server ties the player to
//! the session by the code. IP stays the fallback.
//!
//! `GET http://127.0.0.1:<port>/coldz/session` → `{"app":"coldz-launcher","v":1,"code":"<24 hex or empty>"}`, the first
//! free port of [`PORTS`] (z_guard tries them in order). Only 127.0.0.1, nothing from the network. Answered only to a
//! page of FiveM (Origin `https://cfx-nui-*` or `nui://*`) or to a request without Origin; a web page in a browser gets
//! 403, and Host must be 127.0.0.1 or localhost (no DNS rebinding). CORS and Private Network Access headers so CEF lets
//! the page read the answer. The code proves nothing about cheats: it only says «this launcher is this player's».

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::time::Duration;

/// The ports z_guard tries, in this order (resources/[z]/z_guard/web/lcode.html).
pub const PORTS: [u16; 3] = [41730, 41731, 41732];
pub const PATH: &str = "/coldz/session";
const MAX_HEAD: usize = 8192;

/// Start the responder on the first free port (a thread for the life of the launcher). None: all ports taken.
pub fn start(code: fn() -> Option<String>) -> Option<u16> {
    for port in PORTS {
        if let Ok(l) = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)) {
            std::thread::Builder::new().name("coldz-localcode".into()).spawn(move || serve(l, code)).ok()?;
            return Some(port);
        }
    }
    None
}

fn serve(l: TcpListener, code: fn() -> Option<String>) {
    for conn in l.incoming() {
        let Ok(s) = conn else { continue };
        // one at a time is plenty (one game, a request a minute at most); a slow client cannot hold it long
        let _ = handle(s, code);
    }
}

fn handle(mut s: TcpStream, code: fn() -> Option<String>) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))?;
    let port = s.local_addr().map(|a| a.port()).unwrap_or(0);
    let mut head = Vec::new();
    let mut buf = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < MAX_HEAD {
        let n = s.read(&mut buf)?;
        if n == 0 {
            break;
        }
        head.extend_from_slice(&buf[..n]);
    }
    let reply = answer(&String::from_utf8_lossy(&head), port, code().as_deref());
    s.write_all(&reply)?;
    s.flush()
}

/// A FiveM page: its Origin, if allowed. Ok(None) — no Origin (not a browser page); Err — someone else's page.
fn origin_of(o: Option<&str>) -> Result<Option<&str>, ()> {
    match o {
        None => Ok(None),
        Some(o) => {
            let nui = o.strip_prefix("https://cfx-nui-").map_or(false, |r| {
                !r.is_empty() && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            });
            if nui || o.starts_with("nui://") {
                Ok(Some(o))
            } else {
                Err(())
            }
        }
    }
}

fn host_ok(host: Option<&str>, port: u16) -> bool {
    let Some(h) = host else { return false };
    let h = h.trim().to_ascii_lowercase();
    let (name, p) = match h.rsplit_once(':') {
        Some((n, p)) => (n.to_string(), p.parse::<u16>().ok()),
        None => (h.clone(), None),
    };
    (name == "127.0.0.1" || name == "localhost") && p.map_or(true, |p| p == port)
}

/// The whole answer to one request (head text), served on `port`, with the current code.
pub fn answer(head: &str, port: u16, code: Option<&str>) -> Vec<u8> {
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split(' ');
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut host = None;
    let mut origin = None;
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "host" => host = Some(v.trim()),
                "origin" => origin = Some(v.trim()),
                _ => {}
            }
        }
    }
    let path = target.split('?').next().unwrap_or("");
    if !host_ok(host, port) {
        return reply(421, None, false, "");
    }
    let Ok(allow) = origin_of(origin) else { return reply(403, None, false, "") };
    if path != PATH {
        return reply(404, allow, false, "");
    }
    match method {
        "OPTIONS" => reply(204, allow, true, ""),
        "GET" => {
            let body = serde_json::json!({ "app": "coldz-launcher", "v": 1, "code": code.unwrap_or("") }).to_string();
            reply(200, allow, false, &body)
        }
        _ => reply(405, allow, false, ""),
    }
}

fn reply(status: u16, origin: Option<&str>, preflight: bool, body: &str) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Misdirected Request",
    };
    let mut h = format!("HTTP/1.1 {status} {reason}\r\nCache-Control: no-store\r\nConnection: close\r\nVary: Origin\r\n");
    if let Some(o) = origin {
        h += &format!("Access-Control-Allow-Origin: {o}\r\nAccess-Control-Allow-Private-Network: true\r\n");
        if preflight {
            h += "Access-Control-Allow-Methods: GET\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Max-Age: 600\r\n";
        }
    }
    if !body.is_empty() {
        h += "Content-Type: application/json; charset=utf-8\r\n";
    }
    h += &format!("Content-Length: {}\r\n\r\n{body}", body.len());
    h.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "0123456789abcdef01234567";

    fn ask(head: &str) -> String {
        String::from_utf8(answer(head, 41730, Some(CODE))).unwrap()
    }

    #[test]
    fn gives_the_code_to_a_fivem_page() {
        let r = ask("GET /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:41730\r\nOrigin: https://cfx-nui-z_guard\r\n\r\n");
        assert!(r.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(r.contains("Access-Control-Allow-Origin: https://cfx-nui-z_guard\r\n"));
        assert!(r.contains("Access-Control-Allow-Private-Network: true\r\n"));
        assert!(r.contains("Cache-Control: no-store\r\n"));
        let body: serde_json::Value = serde_json::from_str(&r[r.find("\r\n\r\n").unwrap() + 4..]).unwrap();
        assert_eq!(body, serde_json::json!({ "app": "coldz-launcher", "v": 1, "code": CODE }));
        // nui:// and no Origin at all (not a browser page) are fine too
        assert!(ask("GET /coldz/session HTTP/1.1\r\nHost: localhost:41730\r\nOrigin: nui://z_guard\r\n\r\n").contains(" 200 "));
        assert!(ask("GET /coldz/session?x=1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").contains(" 200 "));
    }

    #[test]
    fn preflight_for_private_network_access() {
        let r = ask("OPTIONS /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:41730\r\nOrigin: https://cfx-nui-z_guard\r\n\
                     Access-Control-Request-Private-Network: true\r\n\r\n");
        assert!(r.starts_with("HTTP/1.1 204 "));
        assert!(r.contains("Access-Control-Allow-Private-Network: true\r\n"));
        assert!(r.contains("Access-Control-Allow-Methods: GET\r\n"));
    }

    #[test]
    fn refuses_web_pages_other_hosts_and_paths() {
        // a site in a browser
        let r = ask("GET /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:41730\r\nOrigin: https://evil.example\r\n\r\n");
        assert!(r.starts_with("HTTP/1.1 403 "));
        assert!(!r.contains(CODE));
        assert!(!r.contains("Access-Control-Allow-Origin"));
        assert!(ask("GET /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:41730\r\nOrigin: https://cfx-nui-\r\n\r\n").contains(" 403 "));
        assert!(ask("GET /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:41730\r\nOrigin: https://cfx-nui-x.evil.example\r\n\r\n").contains(" 403 "));
        // DNS rebinding: a name that points at 127.0.0.1
        assert!(ask("GET /coldz/session HTTP/1.1\r\nHost: evil.example:41730\r\n\r\n").contains(" 421 "));
        assert!(ask("GET /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:9999\r\n\r\n").contains(" 421 "));
        assert!(ask("GET /coldz/session HTTP/1.1\r\n\r\n").contains(" 421 "));
        assert!(ask("GET /other HTTP/1.1\r\nHost: 127.0.0.1:41730\r\n\r\n").contains(" 404 "));
        assert!(ask("POST /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:41730\r\n\r\n").contains(" 405 "));
    }

    #[test]
    fn no_session_empty_code() {
        let r = String::from_utf8(answer("GET /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:41730\r\n\r\n", 41730, None)).unwrap();
        assert!(r.ends_with(r#"{"app":"coldz-launcher","code":"","v":1}"#) || r.contains(r#""code":"""#));
    }

    #[test]
    fn a_real_socket_on_127_0_0_1() {
        // a free port of its own (the real ports may be taken by a running launcher)
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        fn code() -> Option<String> {
            Some(CODE.to_string())
        }
        std::thread::spawn(move || serve(l, code));
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET /coldz/session HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://cfx-nui-z_guard\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 200 OK"));
        assert!(out.contains(CODE));
    }
}
