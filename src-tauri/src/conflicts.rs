//! 0.7.3: что мешает «Помощи со связью» (zapret.rs) и выгружается перед ней, с предупреждением в окне.
//!
//! Александр 01.12: «при запуске лаунчера надо чтобы он выгружал все впны и выгружал другие запреты и загружал наш запрет и
//! надо сделать предупреждение что будут выгружены такие то такие то штуки». Два WinDivert с разными правилами портят
//! пакеты друг другу, а VPN уводит FiveM мимо нашей помощи (и проверка связи видит его как прокси).
//!
//! Только из вшитого списка (`KNOWN`): программы VPN и обхода по имени процесса, их службы по имени. Ничего другого лаунчер не
//! трогает. Окно показывает найденное по именам и ждёт «Выключить и включить помощь». Выгружает повышенная копия
//! (`--coldz-net … --stop-others`): она сама находит их заново по тому же списку (из папки игрока список не берёт),
//! останавливает службы и закрывает процессы. Когда помощь выключается (лаунчер закрыт, галочка снята), копия запускает
//! обратно службы, которые остановила (свой zapret игрока, службу VPN). Программы VPN без службы (окно в трее) сами не
//! вернутся: игрок включит их сам, окно об этом предупреждает.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// VPN или прокси-клиент.
    Vpn,
    /// Другая программа того же рода, что наша помощь (zapret, GoodbyeDPI и т. п.).
    Dpi,
}

/// Известная программа: имя в окне, её процессы (имена exe, без регистра) и службы (имя или префикс с `*` на конце).
pub struct Known {
    pub name: &'static str,
    pub kind: Kind,
    pub processes: &'static [&'static str],
    pub services: &'static [&'static str],
    /// Службу после выключения помощи запускать обратно (драйвер WinDivert — нет: его поднимет сама программа).
    pub restore: bool,
}

pub const KNOWN: &[Known] = &[
    // свои «запреты» игрока
    Known { name: "zapret", kind: Kind::Dpi, processes: &["winws.exe"], services: &["zapret", "zapret_discord_youtube", "winws1", "winws2"], restore: true },
    Known { name: "GoodbyeDPI", kind: Kind::Dpi, processes: &["goodbyedpi.exe"], services: &["GoodbyeDPI"], restore: true },
    Known { name: "ByeDPI", kind: Kind::Dpi, processes: &["ciadpi.exe", "byedpi.exe"], services: &["ByeDPI"], restore: true },
    Known { name: "SpoofDPI", kind: Kind::Dpi, processes: &["spoofdpi.exe"], services: &[], restore: false },
    Known { name: "WinDivert", kind: Kind::Dpi, processes: &[], services: &["WinDivert", "WinDivert14"], restore: false },
    // VPN и прокси-клиенты
    Known { name: "AmneziaVPN", kind: Kind::Vpn, processes: &["amneziavpn.exe", "amneziavpn-service.exe"], services: &["AmneziaVPN-service", "AmneziaWGTunnel$*"], restore: true },
    Known { name: "WireGuard", kind: Kind::Vpn, processes: &["wireguard.exe"], services: &["WireGuardTunnel$*", "WireGuardManager"], restore: true },
    Known { name: "OpenVPN", kind: Kind::Vpn, processes: &["openvpn.exe", "openvpn-gui.exe", "openvpnconnect.exe"], services: &["OpenVPNService", "OpenVPNServiceInteractive", "ovpnagent", "agent_ovpnconnect"], restore: true },
    Known { name: "Outline", kind: Kind::Vpn, processes: &["outline.exe", "outlineservice.exe"], services: &["OutlineService"], restore: true },
    Known { name: "v2rayN", kind: Kind::Vpn, processes: &["v2rayn.exe", "xray.exe", "v2ray.exe", "sing-box.exe"], services: &[], restore: false },
    Known { name: "Hiddify", kind: Kind::Vpn, processes: &["hiddify.exe", "hiddifycli.exe", "hiddifyservice.exe"], services: &["HiddifyTunnelService"], restore: true },
    Known { name: "NekoBox", kind: Kind::Vpn, processes: &["nekoray.exe", "nekobox.exe", "throne.exe", "nekobox_core.exe"], services: &[], restore: false },
    Known { name: "Clash", kind: Kind::Vpn, processes: &["clash-verge.exe", "clash for windows.exe", "mihomo.exe", "clash-meta.exe", "verge-mihomo.exe", "flclash.exe"], services: &["clash_verge_service"], restore: true },
    Known { name: "Happ", kind: Kind::Vpn, processes: &["happ.exe"], services: &[], restore: false },
    Known { name: "Karing", kind: Kind::Vpn, processes: &["karing.exe"], services: &[], restore: false },
    Known { name: "Cloudflare WARP", kind: Kind::Vpn, processes: &["cloudflare warp.exe", "warp-svc.exe"], services: &["CloudflareWARP"], restore: true },
    Known { name: "ProtonVPN", kind: Kind::Vpn, processes: &["protonvpn.exe", "protonvpn.client.exe"], services: &["ProtonVPN Service", "ProtonVPN WireGuard"], restore: true },
    Known { name: "NordVPN", kind: Kind::Vpn, processes: &["nordvpn.exe"], services: &["nordvpn-service"], restore: true },
    Known { name: "ExpressVPN", kind: Kind::Vpn, processes: &["expressvpn.exe"], services: &["ExpressVpnService"], restore: true },
    Known { name: "Windscribe", kind: Kind::Vpn, processes: &["windscribe.exe"], services: &["WindscribeService"], restore: true },
    Known { name: "AdGuard VPN", kind: Kind::Vpn, processes: &["adguardvpn.exe"], services: &["AdGuard VPN Service"], restore: true },
    Known { name: "Psiphon", kind: Kind::Vpn, processes: &["psiphon3.exe", "psiphon-tunnel-core.exe"], services: &[], restore: false },
    Known { name: "Planet VPN", kind: Kind::Vpn, processes: &["planetvpn.exe"], services: &["PlanetVPNService"], restore: true },
    Known { name: "Hotspot Shield", kind: Kind::Vpn, processes: &["hsscp.exe", "hotspotshield.exe"], services: &["hshld"], restore: true },
    Known { name: "Lantern", kind: Kind::Vpn, processes: &["lantern.exe"], services: &[], restore: false },
];

/// Совпадает ли имя службы с образцом (`префикс*` или точное, без регистра).
pub fn service_matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.len() >= prefix.len() && name[..prefix.len()].eq_ignore_ascii_case(prefix),
        None => pattern.eq_ignore_ascii_case(name),
    }
}

/// Найденное: имя программы, что именно (процессы, службы), вернём ли службы.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub name: String,
    pub kind: Kind,
    pub processes: Vec<String>,
    pub services: Vec<String>,
    pub restore: bool,
}

/// Что из `KNOWN` сейчас работает: по списку процессов и запущенных служб.
pub fn find_in(processes: &[String], services: &[String]) -> Vec<Found> {
    let mut out = Vec::new();
    for k in KNOWN {
        let procs: Vec<String> = processes.iter().filter(|p| k.processes.iter().any(|kp| kp.eq_ignore_ascii_case(p))).cloned().collect();
        let svcs: Vec<String> = services.iter().filter(|s| k.services.iter().any(|ks| service_matches(ks, s))).cloned().collect();
        if procs.is_empty() && svcs.is_empty() {
            continue;
        }
        let mut procs = procs;
        procs.sort();
        procs.dedup();
        out.push(Found { name: k.name.into(), kind: k.kind, processes: procs, services: svcs, restore: k.restore });
    }
    out
}

/// Сейчас на этом ПК.
pub fn find() -> Vec<Found> {
    let procs: Vec<String> = crate::running::processes().into_iter().map(|p| p.exe).collect();
    find_in(&procs, &win::running_services())
}

/// Без драйвера WinDivert (он сам по себе не программа: в окне его не показываем, но выгружаем вместе с остальными).
pub fn for_window(found: &[Found]) -> Vec<Found> {
    found.iter().filter(|f| f.name != "WinDivert").cloned().collect()
}

/// Выгружает найденное (повышенная копия): службы останавливает, процессы закрывает. Возвращает службы, которые надо
/// запустить обратно потом.
pub fn stop_all(found: &[Found]) -> Vec<String> {
    let mut restore = Vec::new();
    // сначала службы обхода и VPN (они сами гасят свои процессы), драйвер WinDivert последним
    let mut order: Vec<&Found> = found.iter().filter(|f| f.name != "WinDivert").collect();
    order.extend(found.iter().filter(|f| f.name == "WinDivert"));
    for f in order {
        for s in &f.services {
            if win::stop_service(s) && f.restore {
                restore.push(s.clone());
            }
        }
        if !f.processes.is_empty() {
            let names: Vec<String> = f.processes.iter().map(|p| p.to_ascii_lowercase()).collect();
            crate::running::close_matching(|exe| names.contains(&exe.to_ascii_lowercase()));
        }
    }
    restore
}

/// Запускает обратно службы, которые остановила `stop_all`.
pub fn restore_all(services: &[String]) {
    for s in services {
        win::start_service(s);
    }
}

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_MORE_DATA};
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, ControlService, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
        StartServiceW, ENUM_SERVICE_STATUS_PROCESSW, SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_CONNECT,
        SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE, SERVICE_CONTROL_STOP, SERVICE_KERNEL_DRIVER, SERVICE_QUERY_STATUS,
        SERVICE_START, SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32,
    };

    struct H(SC_HANDLE);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseServiceHandle(self.0) };
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn from_wide(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0;
        unsafe {
            while *p.add(n) != 0 {
                n += 1;
            }
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, n)).to_string_lossy().into_owned()
        }
    }

    fn manager(access: u32) -> Option<H> {
        let h = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), access) };
        (!h.is_null()).then_some(H(h))
    }

    /// Имена запущенных служб и драйверов (обычному пользователю тоже можно).
    pub fn running_services() -> Vec<String> {
        let Some(m) = manager(SC_MANAGER_ENUMERATE_SERVICE | SC_MANAGER_CONNECT) else { return Vec::new() };
        let mut out = Vec::new();
        let mut buf: Vec<u8> = vec![0; 256 * 1024];
        let mut resume: u32 = 0;
        loop {
            let (mut needed, mut count) = (0u32, 0u32);
            let ok = unsafe {
                EnumServicesStatusExW(
                    m.0,
                    SC_ENUM_PROCESS_INFO,
                    SERVICE_WIN32 | SERVICE_KERNEL_DRIVER,
                    SERVICE_ACTIVE,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &mut needed,
                    &mut count,
                    &mut resume,
                    std::ptr::null(),
                )
            };
            let err = unsafe { GetLastError() };
            let items = buf.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW;
            for i in 0..count as usize {
                out.push(from_wide(unsafe { (*items.add(i)).lpServiceName }));
            }
            // ERROR_MORE_DATA: ещё порция (с того же `resume`); иначе всё
            if ok != 0 || err != ERROR_MORE_DATA || out.len() > 100_000 {
                break;
            }
            if needed as usize > buf.len() {
                buf.resize(needed as usize, 0);
            }
        }
        out
    }

    fn state(s: &H) -> u32 {
        let mut st: SERVICE_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { QueryServiceStatus(s.0, &mut st) } == 0 {
            return 0;
        }
        st.dwCurrentState
    }

    /// Останавливает службу и ждёт до 10 с. True: была запущена и остановилась.
    pub fn stop_service(name: &str) -> bool {
        let Some(m) = manager(SC_MANAGER_CONNECT) else { return false };
        let s = H(unsafe { OpenServiceW(m.0, wide(name).as_ptr(), SERVICE_STOP | SERVICE_QUERY_STATUS) });
        if s.0.is_null() || state(&s) == SERVICE_STOPPED {
            return false;
        }
        let mut st: SERVICE_STATUS = unsafe { std::mem::zeroed() };
        unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut st) };
        for _ in 0..40 {
            if state(&s) == SERVICE_STOPPED {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        false
    }

    pub fn start_service(name: &str) {
        let Some(m) = manager(SC_MANAGER_CONNECT) else { return };
        let s = H(unsafe { OpenServiceW(m.0, wide(name).as_ptr(), SERVICE_START) });
        if !s.0.is_null() {
            unsafe { StartServiceW(s.0, 0, std::ptr::null()) };
        }
    }
}

#[cfg(not(windows))]
mod win {
    pub fn running_services() -> Vec<String> {
        Vec::new()
    }
    pub fn stop_service(_name: &str) -> bool {
        false
    }
    pub fn start_service(_name: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_only_known_programs() {
        let procs: Vec<String> = ["explorer.exe", "AmneziaVPN.exe", "winws.exe", "Discord.exe", "v2rayN.exe", "xray.exe"].iter().map(|s| s.to_string()).collect();
        let svcs: Vec<String> = ["zapret", "WireGuardTunnel$home", "WinDivert", "Spooler", "AmneziaVPN-service"].iter().map(|s| s.to_string()).collect();
        let f = find_in(&procs, &svcs);
        let names: Vec<&str> = f.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["zapret", "WinDivert", "AmneziaVPN", "WireGuard", "v2rayN"]);
        let amnezia = f.iter().find(|x| x.name == "AmneziaVPN").unwrap();
        assert_eq!(amnezia.processes, ["AmneziaVPN.exe"]);
        assert_eq!(amnezia.services, ["AmneziaVPN-service"]);
        assert_eq!(f.iter().find(|x| x.name == "WireGuard").unwrap().services, ["WireGuardTunnel$home"]);
        // Discord, explorer, печать — не наши
        assert!(!names.contains(&"Discord"));
        // драйвер в окне не показываем
        assert!(!for_window(&f).iter().any(|x| x.name == "WinDivert"));
        assert!(find_in(&["explorer.exe".into()], &["Spooler".into()]).is_empty());
    }

    /// Только чтение: службы и процессы этого ПК (ничего не выгружает). `cargo test -- --ignored this_pc`.
    #[test]
    #[ignore]
    fn this_pc() {
        let svcs = win::running_services();
        println!("служб запущено: {}", svcs.len());
        assert!(svcs.len() > 20, "{}", svcs.len());
        println!("найдено: {:?}", find());
    }

    #[test]
    fn service_patterns() {
        assert!(service_matches("WireGuardTunnel$*", "wireguardtunnel$work"));
        assert!(!service_matches("WireGuardTunnel$*", "WireGuard"));
        assert!(service_matches("zapret", "ZAPRET"));
        assert!(!service_matches("zapret", "zapret2"));
    }

    #[test]
    fn table_is_sane() {
        for k in KNOWN {
            assert!(k.processes.iter().all(|p| p.ends_with(".exe") && *p == p.to_ascii_lowercase()), "{}", k.name);
            // наш собственный лаунчер и игра в списке не стоят никогда
            assert!(!k.processes.iter().any(|p| p.contains("coldz") || p.contains("fivem") || p.contains("gta")), "{}", k.name);
        }
    }
}
