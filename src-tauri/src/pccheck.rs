//! 0.8.0: «Проверка компьютера» (README 7р): the graphics cards and their video memory, the memory, the processor, the
//! free space on the FiveM disk, and one line: which preset of «Графика при входе» (gfx.rs) fits this PC. Only reads.
//!
//! Which card the game uses: the game writes the name of the card it ran on into its own settings file
//! (`gta5_settings.xml`: `<VideoCardDescription>`, `<AdapterIndex>`). A PC with two cards (the owner's: RTX 5090 32 GB
//! and RTX 2080 8 GB; laptops: a built-in one and a real one) shows both, the game's card marked; «Играть» goes by that
//! card (texbudget.rs «Авто», the texture quality of gfx.rs). The game has not run here yet: the card with the most
//! video memory (as in 0.7.6).
//!
//! The rule of the recommendation (the card the game uses):
//!   * «Картошка»: video memory under 4 GB, or memory under 8 GB, or fewer than 4 processor threads;
//!   * «Хорошо»: 8 GB of video memory and more, 16 GB of memory and more, 8 threads and more;
//!   * «Средне»: everything else (also when the video memory is unknown).
//!
//! The limits have slack for what Windows reports: a 4 GB card shows 3.9–4 GiB, 8 GB of memory 7.8–7.9 GiB.

use crate::gfx::Preset;
use crate::support::Drive;
use serde::Serialize;
use std::path::Path;

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
/// Under this video memory: «Картошка» (the same limit as «Нормальное» textures in gfx.rs).
pub const POTATO_VRAM: u64 = crate::gfx::SMALL_VRAM;
/// From this video memory: «Хорошо» may be (the middle step of the texture budget).
pub const GOOD_VRAM: u64 = crate::texbudget::MID_FROM;
/// Memory: 8 GB machines report 7.8–7.9 GiB, 16 GB ones 15.8–15.9 GiB.
pub const POTATO_RAM: u64 = 7_680 * MIB;
pub const GOOD_RAM: u64 = 15_360 * MIB;
pub const POTATO_THREADS: u32 = 4;
pub const GOOD_THREADS: u32 = 8;
/// Another card with this much more video memory than the game's: the game may run on the weaker one (laptops).
const WEAKER_BY: u64 = GIB;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub name: String,
    /// Dedicated video memory, bytes.
    pub vram: u64,
    /// The game ran on this card last time.
    pub game: bool,
}

/// The graphics cards (DXGI; software adapters skipped), in DXGI's order.
#[cfg(windows)]
pub fn adapters() -> Vec<Adapter> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return Vec::new() };
    let mut out = Vec::new();
    for i in 0..16u32 {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
            continue;
        }
        let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_string();
        out.push(Adapter { name, vram: desc.DedicatedVideoMemory as u64, game: false });
    }
    out
}

#[cfg(not(windows))]
pub fn adapters() -> Vec<Adapter> {
    Vec::new()
}

/// Marks the card the game ran on: its name is the game's `VideoCardDescription`. Two cards with that name: the one at
/// the game's `AdapterIndex`. No name in the file: the index alone. A name no card has (the card was changed since):
/// nothing marked.
pub fn mark_game(list: &mut [Adapter], card: Option<&str>, index: Option<u32>) {
    let at_index = index.map(|i| i as usize).filter(|i| *i < list.len());
    let pick = match card.map(str::trim).filter(|c| !c.is_empty()) {
        None => at_index,
        Some(c) => {
            let same: Vec<usize> = (0..list.len()).filter(|&i| list[i].name.eq_ignore_ascii_case(c)).collect();
            match same.len() {
                0 => None,
                1 => Some(same[0]),
                _ => at_index.filter(|i| same.contains(i)).or(Some(same[0])),
            }
        }
    };
    if let Some(i) = pick {
        list[i].game = true;
    }
}

/// The card «Играть» goes by: the game's, else the one with the most video memory.
pub fn main_card(list: &[Adapter]) -> Option<&Adapter> {
    list.iter().find(|a| a.game).or_else(|| list.iter().filter(|a| a.vram > 0).max_by_key(|a| a.vram))
}

/// The game runs on a card with clearly less video memory than another card of this PC.
pub fn weaker_card(list: &[Adapter]) -> bool {
    let Some(game) = list.iter().find(|a| a.game) else { return false };
    list.iter().any(|a| !a.game && a.vram >= game.vram.saturating_add(WEAKER_BY))
}

/// The cards of this PC with the game's one marked (its settings file is only read).
pub fn cards() -> Vec<Adapter> {
    let mut list = adapters();
    let file = crate::gfx::settings_path().and_then(|p| std::fs::read(p).ok());
    let b = file.as_deref().unwrap_or_default();
    mark_game(&mut list, crate::gfx::video_card(b).as_deref(), crate::gfx::adapter_index(b));
    list
}

/// The video memory of the card «Играть» goes by. None: no card answered.
pub fn game_vram() -> Option<u64> {
    main_card(&cards()).map(|a| a.vram).filter(|v| *v > 0)
}

/// The memory of this PC, bytes (0: unknown): as installed (64 GB, not the 63.1 GiB Windows keeps for programs), else
/// what Windows has.
#[cfg(windows)]
pub fn ram() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut kb: u64 = 0;
        if GetPhysicallyInstalledSystemMemory(&mut kb) != 0 && kb > 0 {
            return kb * 1024;
        }
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return 0;
        }
        m.ullTotalPhys
    }
}

#[cfg(not(windows))]
pub fn ram() -> u64 {
    0
}

/// The processor's name as Windows shows it ("" when unknown).
#[cfg(windows)]
pub fn cpu_name() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|k| k.get_value::<String, _>("ProcessorNameString"))
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

#[cfg(not(windows))]
pub fn cpu_name() -> String {
    String::new()
}

/// Processor threads (0: unknown).
pub fn threads() -> u32 {
    std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(0)
}

/// The rule above. Unknown memory or threads (0) do not count against the PC.
pub fn recommend(vram: Option<u64>, ram: u64, threads: u32) -> Preset {
    let weak = vram.is_some_and(|v| v < POTATO_VRAM) || (ram > 0 && ram < POTATO_RAM) || (threads > 0 && threads < POTATO_THREADS);
    if weak {
        Preset::Potato
    } else if vram.is_some_and(|v| v >= GOOD_VRAM) && ram >= GOOD_RAM && threads >= GOOD_THREADS {
        Preset::Good
    } else {
        Preset::Medium
    }
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub adapters: Vec<Adapter>,
    /// The video memory «Играть» goes by (the game's card, else the biggest), bytes; 0: unknown.
    pub vram: u64,
    /// The highest texture budget level that fits that card (texbudget.rs `safe_max`).
    pub safe_level: u32,
    pub ram: u64,
    pub cpu: String,
    pub threads: u32,
    /// The disk FiveM keeps its cache on.
    pub disk: Option<Drive>,
    /// Less than `support::LOW_DISK_BYTES` free there.
    pub disk_low: bool,
    /// "potato" | "medium" | "good"
    pub recommend: &'static str,
    /// The game runs on the weaker of two cards (`weaker_card`).
    pub weaker_card: bool,
}

/// Everything for the window. `fivem_exe`: the FiveM.exe the launcher found (its disk); without it the usual
/// `%LOCALAPPDATA%\FiveM`.
pub fn report(fivem_exe: Option<&Path>) -> Report {
    let adapters = cards();
    let vram = main_card(&adapters).map_or(0, |a| a.vram);
    let (ram, threads) = (ram(), threads());
    let place = fivem_exe
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("FiveM")));
    let disk = place.as_deref().and_then(crate::support::drive_of);
    Report {
        weaker_card: weaker_card(&adapters),
        safe_level: crate::texbudget::safe_max(vram),
        recommend: recommend((vram > 0).then_some(vram), ram, threads).key(),
        disk_low: disk.as_ref().is_some_and(|d| d.total > 0 && d.free < crate::support::LOW_DISK_BYTES),
        adapters,
        vram,
        ram,
        cpu: cpu_name(),
        threads,
        disk,
    }
}

/// Lines for system.txt of the support report.
pub fn report_lines(r: &Report) -> Vec<String> {
    let gb = |b: u64| format!("{:.1} ГБ", b as f64 / GIB as f64);
    let mut v: Vec<String> = r
        .adapters
        .iter()
        .map(|a| {
            let box_gb = crate::texbudget::gigabytes(a.vram);
            format!("Видеокарта: {} ({box_gb} ГБ, Windows: {}){}", a.name, gb(a.vram), if a.game { ", на ней игра" } else { "" })
        })
        .collect();
    if r.adapters.is_empty() {
        v.push("Видеокарта: не узнать".into());
    }
    v.push(format!("Память: {}; процессор: {} (потоков: {})", gb(r.ram), if r.cpu.is_empty() { "?" } else { &r.cpu }, r.threads));
    v.push(format!("Рекомендуемая графика: {}{}", r.recommend, if r.weaker_card { "; игра на более слабой видеокарте" } else { "" }));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, gib: u64) -> Adapter {
        Adapter { name: name.into(), vram: gib * GIB, game: false }
    }

    /// The owner's PC: two cards. The game's file names the card; DXGI's order does not matter.
    #[test]
    fn the_games_card() {
        let two = || vec![card("NVIDIA GeForce RTX 5090", 32), card("NVIDIA GeForce RTX 2080", 8)];
        let mut l = two();
        mark_game(&mut l, Some("NVIDIA GeForce RTX 5090"), Some(0));
        assert_eq!(l.iter().map(|a| a.game).collect::<Vec<_>>(), [true, false]);
        assert_eq!(main_card(&l).unwrap().vram, 32 * GIB);
        assert!(!weaker_card(&l));
        // the game on the 2080 (the monitor on it): the budget goes by 8 GB, and the window says the game is on the weaker one
        let mut l = two();
        mark_game(&mut l, Some(" nvidia geforce rtx 2080 "), Some(0));
        assert_eq!(main_card(&l).unwrap().name, "NVIDIA GeForce RTX 2080");
        assert!(weaker_card(&l));
        // the card was changed since the game ran: nothing marked, the biggest counts
        let mut l = two();
        mark_game(&mut l, Some("AMD Radeon RX 580"), Some(1));
        assert!(l.iter().all(|a| !a.game));
        assert_eq!(main_card(&l).unwrap().vram, 32 * GIB);
        assert!(!weaker_card(&l));
        // no name in the file: the index; a wrong index: nothing
        let mut l = two();
        mark_game(&mut l, None, Some(1));
        assert!(l[1].game && !l[0].game);
        let mut l = two();
        mark_game(&mut l, None, Some(7));
        assert!(l.iter().all(|a| !a.game));
        // two of the same card: the one at the index
        let mut l = vec![card("Radeon RX 6600", 8), card("Radeon RX 6600", 8)];
        mark_game(&mut l, Some("Radeon RX 6600"), Some(1));
        assert!(!l[0].game && l[1].game);
        // a laptop: the game on the built-in card (512 MB), the real one has 6 GB
        let mut l = vec![card("Intel(R) UHD Graphics", 0), card("NVIDIA GeForce RTX 3060 Laptop GPU", 6)];
        l[0].vram = 512 * MIB;
        mark_game(&mut l, Some("Intel(R) UHD Graphics"), Some(0));
        assert!(weaker_card(&l));
        assert!(main_card(&[]).is_none());
    }

    #[test]
    fn the_rule() {
        let g = |x: u64| Some(x * GIB);
        // the owner's PC
        assert_eq!(recommend(g(32), 64 * GIB, 32), Preset::Good);
        // 8 GB card, 16 GB memory (15.9 GiB), 8 threads
        assert_eq!(recommend(Some(8_176 * MIB), 15_900 * MIB, 8), Preset::Good);
        // one short of «Хорошо»: «Средне»
        assert_eq!(recommend(g(6), 16 * GIB, 12), Preset::Medium);
        assert_eq!(recommend(g(8), 12 * GIB, 12), Preset::Medium);
        assert_eq!(recommend(g(8), 16 * GIB, 6), Preset::Medium);
        // weak in one thing: «Картошка»
        assert_eq!(recommend(g(2), 32 * GIB, 16), Preset::Potato);
        assert_eq!(recommend(Some(3_900 * MIB), 7_900 * MIB, 4), Preset::Medium);
        assert_eq!(recommend(g(8), 6 * GIB, 16), Preset::Potato);
        assert_eq!(recommend(g(8), 16 * GIB, 2), Preset::Potato);
        // unknown video memory: never «Хорошо»; unknown memory or threads do not count against
        assert_eq!(recommend(None, 32 * GIB, 16), Preset::Medium);
        assert_eq!(recommend(g(8), 0, 0), Preset::Medium);
        assert_eq!(recommend(None, 4 * GIB, 0), Preset::Potato);
    }

    #[test]
    fn lines_for_support() {
        let mut r = Report { adapters: vec![card("NVIDIA GeForce RTX 5090", 32), card("NVIDIA GeForce RTX 2080", 8)], ram: 64 * GIB, cpu: "AMD Ryzen 9".into(), threads: 32, recommend: "good", ..Default::default() };
        r.adapters[0].game = true;
        // what this PC's 32 GB card reports
        r.adapters[0].vram = 32_186 * MIB;
        assert_eq!(report_lines(&r), [
            "Видеокарта: NVIDIA GeForce RTX 5090 (32 ГБ, Windows: 31.4 ГБ), на ней игра",
            "Видеокарта: NVIDIA GeForce RTX 2080 (8 ГБ, Windows: 8.0 ГБ)",
            "Память: 64.0 ГБ; процессор: AMD Ryzen 9 (потоков: 32)",
            "Рекомендуемая графика: good",
        ]);
        r.adapters[0].vram = 32 * GIB;
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["adapters"][0], serde_json::json!({ "name": "NVIDIA GeForce RTX 5090", "vram": 32 * GIB, "game": true }));
        assert!(v.get("safeLevel").is_some() && v.get("weakerCard").is_some() && v.get("diskLow").is_some());
    }

    /// This PC: only reads (DXGI, memory, the registry, the game's settings file).
    #[test]
    fn this_pc() {
        let r = report(None);
        for l in report_lines(&r) {
            eprintln!("{l}");
        }
        eprintln!("vram {} MiB, safe level {}, disk {:?}", r.vram / MIB, r.safe_level, r.disk);
        if !r.adapters.is_empty() {
            assert!(r.vram > 0 && r.adapters.iter().filter(|a| a.game).count() <= 1);
        }
        assert!(["potato", "medium", "good"].contains(&r.recommend));
    }
}
