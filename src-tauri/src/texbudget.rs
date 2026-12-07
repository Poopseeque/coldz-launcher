//! 0.7.6: FiveM's «Extended Texture Budget» under the player's graphics card, before FiveM starts (README 7п).
//!
//! What was (4.12.2026, «текстуры пропадают»): players with 8–12 GB of video memory keep FiveM's texture budget slider at
//! 0, and in a crowd the streamer runs out of its budget: textures go grey, blurry or vanish. The slider is FiveM's own
//! setting; nothing on the server can change it.
//!
//! Where FiveM keeps it (checked 4.12.2026 on the owner's PC and in citizenfx/fivem):
//!   * the console variable `vid_budgetScale` (`ConVar_Archive`, default 0,
//!     `code/components/gta-streaming-five/src/PatchExtendedBudgeting.cpp`), saved by FiveM itself with its other archived
//!     variables in `%APPDATA%\CitizenFX\fivem.cfg` as `seta "vid_budgetScale" "20"` (`glue.dll`: `fxd:/%s%s.cfg`;
//!     `fxd:/` is `%APPDATA%\CitizenFX`, where `gta5_settings.xml` and `kvs` live too). FiveM runs the file at start, so a
//!     line written while FiveM is closed is what FiveM starts with;
//!   * the slider «Extended Texture Budget» (Settings → Graphics; FiveM reuses the game's `PREF_VID_STEREO_CONVERGENCE`
//!     slider, `FiveM.app\citizen\common\data\ui\pausemenu.xml`) goes 0..20, 5 % a step: 40 % = 8 (a FiveM developer on
//!     forum.cfx.re, 30.01.2023), the owner's slider at 100 % = 20 in his fivem.cfg;
//!   * the budget of «High»/«Very high» texture quality = 3000 MiB × (1 + value / 12): 2.93 GiB at 0, 5.37 GiB at 10,
//!     7.81 GiB at 20 («Normal» ÷1.5, «Low» ÷2). No clamp in FiveM: values above 20 only come from hand edits.
//!     FiveM developers warn: a budget above the card's real memory gives stutters instead of missing textures.
//!     Hence the steps below.
//!   * «Texture quality» itself is the game's setting (`%APPDATA%\CitizenFX\gta5_settings.xml`, `<TextureQuality
//!     value="0|1|2" />`: normal, high, very high). Not touched here (Alexander 5.12: only the budget); 0.8.0: only a
//!     preset of «Графика при входе» the player picked sets it (gfx.rs).
//!
//! What the launcher does (lib.rs `play`, only when FiveM is NOT running: a running FiveM writes the file itself; and
//! only while «Настройки» → the switch is on (default) and `texBudget.preset` is not false):
//!   1. the video memory: the biggest hardware adapter by DXGI (`DedicatedVideoMemory`; software adapters skipped;
//!      0.8.0: the card the game runs on when the game's settings name it, pccheck.rs);
//!   2. the step: 12 GB and more — 20 (the maximum), 8 GB and more — 10 (the middle); 0.9.1 (Alexander 7.12: «надо
//!      трогать меньше 8»): less — the highest level that fits in 70 % of the video memory (`safe_max`: 6 GB → 5, 7 GB → 8);
//!      4 GB and less — the file is not touched (level 0 already needs more than that)
//!      (with a little slack: a card sold as 12 GB reports 11.9–12 GiB);
//!   3. only raised: a value at or above the step stays (the player's own choice above it is kept);
//!   4. only the `vid_budgetScale` lines change (each of them: a cfg runs to the end, the last one wins); no line — one
//!      `seta` line at the end. Every other byte of the file stays; line ends as in the file;
//!   5. before the change a copy of the file as it was: `fivem.cfg.coldz-bak` next to it (the last copy before the last
//!      change); the write goes through `fivem.cfg.coldz-tmp` and a rename;
//!   6. no fivem.cfg (FiveM never started on this PC) — nothing is created: FiveM writes its defaults at the first start,
//!      the next «Играть» sets the budget. Read-only file, no access, a UTF-16 file — not touched;
//!   7. anything else (no adapter, an error): a line in fivem-search.log, FiveM starts as before.
//!
//! 0.8.0 (README 7р): «Настройки» → «Графика»: three modes instead of the switch. «Авто по видеокарте» is the above, with
//! the video memory of the card the game runs on (pccheck.rs: the game's `VideoCardDescription`; else the biggest card).
//! «Вручную»: exactly the level the player chose, up or down (the same file rules: one line changes, a copy first,
//! tmp and rename, nothing created). «Не трогать»: the file is not touched (as the switch off in 0.7.6).

use std::path::{Path, PathBuf};

pub const CFG: &str = "fivem.cfg";
pub const BACKUP: &str = "fivem.cfg.coldz-bak";
const TMP: &str = "fivem.cfg.coldz-tmp";
pub const KEY: &str = "vid_budgetScale";

/// The slider's maximum (100 %).
pub const MAX: u32 = 20;
/// The slider's middle (50 %).
pub const MID: u32 = 10;

const MIB: u64 = 1024 * 1024;
/// «12 GB and more»: 11.5 GiB (cards sold as 12 GB report 11.9–12 GiB; an 11 GB card is the middle step).
pub const MAX_FROM: u64 = 11_776 * MIB;
/// «8 GB and more»: 7.5 GiB (AMD 8 GB cards report 7.98 GiB).
pub const MID_FROM: u64 = 7_680 * MIB;

/// The step for this much video memory. 0.9.1: below 8 GB the level that fits in 70 % of it (`safe_max`). None: so
/// little that even level 0 does not fit (4 GB and less): the launcher does not touch the budget.
pub fn target(vram: u64) -> Option<u32> {
    if vram >= MAX_FROM {
        Some(MAX)
    } else if vram >= MID_FROM {
        Some(MID)
    } else {
        Some(safe_max(vram)).filter(|&l| l > 0)
    }
}

/// The slider as FiveM shows it: 20 → 100 %.
pub fn percent(scale: u32) -> u32 {
    scale.min(MAX) * 100 / MAX
}

/// Video memory as players know it (the size on the box): Windows reports a little less than the card has, the card
/// keeps some for itself: 12 GB cards 11.9–12 GiB, the 32 GB one of the owner's PC 31.4 GiB (0.8.0: was rounded to 31).
/// Cards come in whole sizes, so up to 0.7 GiB short counts as the next one.
pub fn gigabytes(vram: u64) -> u32 {
    ((vram + 717 * MIB) / (1024 * MIB)) as u32
}

/// FiveM's budget for «High»/«Very high» textures at this level, MiB: 3000 × (1 + level / 12).
pub fn budget_mib(level: u32) -> u64 {
    3000 * (12 + level.min(MAX) as u64) / 12
}

/// The highest level whose budget fits in 70 % of this video memory (the rest is the frame and the game's other buffers).
/// The auto steps fit it: 8 GB → 10, 12 GB → 20.
pub fn safe_max(vram: u64) -> u32 {
    (0..=MAX).rev().find(|&l| budget_mib(l) * MIB * 10 <= vram.saturating_mul(7)).unwrap_or(0)
}

/// 0.8.0: what «Играть» does with the budget (settings.json `texBudgetMode`, `texBudgetLevel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// By the video memory (0.7.6): only raised, 8 GB → the middle, 12 GB → the maximum; 0.9.1: below 8 GB what fits.
    Auto,
    /// Exactly this level (0..20), up or down.
    Manual(u32),
    /// Not touched.
    Off,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Manual(_) => "manual",
            Mode::Off => "off",
        }
    }
}

/// The mode from settings.json: "auto" | "manual" | "off"; anything else (settings of 0.7.6) — the old switch.
pub fn mode_of(mode: &str, level: u32, switched_off: bool) -> Mode {
    match mode {
        "auto" => Mode::Auto,
        "manual" => Mode::Manual(level.min(MAX)),
        "off" => Mode::Off,
        _ if switched_off => Mode::Off,
        _ => Mode::Auto,
    }
}

// ---------------------------------------------------------------- the cfg file (bytes)

/// Lines of the file: (start, end of the text, end with the line break).
fn lines(b: &[u8]) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < b.len() {
        let nl = b[start..].iter().position(|&c| c == b'\n').map(|i| start + i);
        let full = nl.map_or(b.len(), |i| i + 1);
        let mut end = nl.unwrap_or(b.len());
        if end > start && b[end - 1] == b'\r' {
            end -= 1;
        }
        out.push((start, end, full));
        start = full;
    }
    out
}

/// Up to `n` tokens of a cfg line the way FiveM's console splits them: words, or "quoted" text; `//` starts a comment.
fn tokens(text: &[u8], n: usize) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 0;
    while out.len() < n {
        while i < text.len() && (text[i] == b' ' || text[i] == b'\t') {
            i += 1;
        }
        if i >= text.len() || text[i..].starts_with(b"//") || text[i] == b';' {
            break;
        }
        if text[i] == b'"' {
            let s = i + 1;
            let e = text[s..].iter().position(|&c| c == b'"').map_or(text.len(), |p| s + p);
            out.push(&text[s..e]);
            i = (e + 1).min(text.len());
        } else {
            let s = i;
            while i < text.len() && !matches!(text[i], b' ' | b'\t' | b'"' | b';') {
                i += 1;
            }
            out.push(&text[s..i]);
        }
    }
    out
}

/// The value a `set`/`seta vid_budgetScale <value>` line sets (None: another line). A value FiveM cannot read as a
/// number counts as 0, as its integer variable would.
fn line_value(text: &[u8]) -> Option<u32> {
    let t = tokens(text, 3);
    if t.len() < 2 || !(t[0].eq_ignore_ascii_case(b"seta") || t[0].eq_ignore_ascii_case(b"set")) {
        return None;
    }
    if !t[1].eq_ignore_ascii_case(KEY.as_bytes()) {
        return None;
    }
    let v = t.get(2).copied().unwrap_or(b"");
    let digits: Vec<u8> = v.iter().copied().skip_while(|c| *c == b' ').take_while(u8::is_ascii_digit).collect();
    Some(std::str::from_utf8(&digits).ok().and_then(|d| d.parse::<u32>().ok()).unwrap_or(0))
}

/// What FiveM starts with: the last `vid_budgetScale` line of the file. None: no such line (FiveM's default, 0).
pub fn current(b: &[u8]) -> Option<u32> {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    lines(b).iter().filter_map(|&(s, e, _)| line_value(&b[s..e])).last()
}

/// The line break of the file: CRLF unless it only has LF (FiveM writes CRLF).
fn newline(b: &[u8]) -> &'static [u8] {
    if b.windows(2).any(|w| w == b"\r\n") || !b.contains(&b'\n') {
        b"\r\n"
    } else {
        b"\n"
    }
}

/// The line FiveM itself writes.
pub fn line(scale: u32) -> String {
    format!("seta \"{KEY}\" \"{scale}\"")
}

/// The file with every `vid_budgetScale` line set to `scale` (their line breaks kept); no such line — one at the end.
pub fn rewrite(b: &[u8], scale: u32) -> Vec<u8> {
    let new = line(scale).into_bytes();
    let bom = if b.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 };
    let mut out = b[..bom].to_vec();
    let body = &b[bom..];
    let mut found = false;
    for (s, e, full) in lines(body) {
        if line_value(&body[s..e]).is_some() {
            found = true;
            out.extend_from_slice(&new);
            out.extend_from_slice(&body[e..full]);
        } else {
            out.extend_from_slice(&body[s..full]);
        }
    }
    if !found {
        let nl = newline(body);
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.extend_from_slice(nl);
        }
        out.extend_from_slice(&new);
        out.extend_from_slice(nl);
    }
    out
}

/// What happened to fivem.cfg.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// No fivem.cfg: FiveM has not started on this PC yet; nothing created.
    NoFile,
    /// The video memory is unknown (no hardware adapter answered): not touched.
    NoVram,
    /// 4 GB of video memory or less (0.7.6–0.9.0: less than 8 GB): not touched.
    Small { vram: u64, was: Option<u32> },
    /// Already at the step or above it: not written.
    Same { vram: u64, was: u32, want: u32 },
    /// Raised; the file as it was is in `backup`.
    Written { vram: u64, was: Option<u32>, now: u32, backup: PathBuf },
    /// 0.8.0, «Вручную»: already this level, not written.
    LevelSame { level: u32 },
    /// 0.8.0, «Вручную»: set (up or down); the file as it was is in `backup`.
    LevelSet { was: Option<u32>, now: u32, backup: PathBuf },
    /// Could not read, copy or write it (FiveM starts as before).
    Failed { why: String },
}

impl Outcome {
    /// For the window: the value now and the video memory, when the launcher has just raised it.
    pub fn raised(&self) -> Option<(u32, u64)> {
        match self {
            Outcome::Written { vram, now, .. } => Some((*now, *vram)),
            _ => None,
        }
    }
}

fn io_why(e: &std::io::Error, path: &Path) -> String {
    let read_only = std::fs::metadata(path).map(|m| m.permissions().readonly()).unwrap_or(false);
    match e.kind() {
        _ if read_only => format!("файл только для чтения ({e})"),
        std::io::ErrorKind::PermissionDenied => format!("нет доступа ({e})"),
        _ => e.to_string(),
    }
}

/// `%APPDATA%\CitizenFX`: fivem.cfg and the game's gta5_settings.xml (gfx.rs). 0.8.0: in the sandbox (sandbox.rs) its
/// own CitizenFX folder. None: no `APPDATA` (not Windows).
pub fn citizenfx_dir() -> Option<PathBuf> {
    if let Some(root) = crate::sandbox::root() {
        return Some(root.join("CitizenFX"));
    }
    std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(|d| PathBuf::from(d).join("CitizenFX"))
}

/// `%APPDATA%\CitizenFX\fivem.cfg`. None: no `APPDATA` (not Windows).
pub fn cfg_path() -> Option<PathBuf> {
    citizenfx_dir().map(|d| d.join(CFG))
}

/// Brings the budget in `path` (fivem.cfg) up to the step for `vram`. Call only while FiveM is not running.
pub fn sync(path: &Path, vram: Option<u64>) -> Outcome {
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::NoFile,
        Err(e) => return Outcome::Failed { why: format!("не прочитать: {}", io_why(&e, path)) },
    };
    if raw.starts_with(b"\xFF\xFE") || raw.starts_with(b"\xFE\xFF") {
        return Outcome::Failed { why: "файл в UTF-16, не трогаем".into() };
    }
    let was = current(&raw);
    let Some(vram) = vram else { return Outcome::NoVram };
    let Some(want) = target(vram) else { return Outcome::Small { vram, was } };
    if was.unwrap_or(0) >= want {
        return Outcome::Same { vram, was: was.unwrap_or(0), want };
    }
    match write_level(path, &raw, want) {
        Ok(backup) => Outcome::Written { vram, was, now: want, backup },
        Err(why) => Outcome::Failed { why },
    }
}

/// The file with `level` written: a copy of it as it was first (`fivem.cfg.coldz-bak`), then tmp and a rename.
fn write_level(path: &Path, raw: &[u8], level: u32) -> Result<PathBuf, String> {
    // a read-only fivem.cfg stays as it is (FiveM's own save fails on it too)
    if std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
        return Err("не записать: файл только для чтения".into());
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    let backup = dir.join(BACKUP);
    if let Err(e) = std::fs::write(&backup, raw) {
        return Err(format!("не сделать копию {}: {}", backup.display(), io_why(&e, &backup)));
    }
    let tmp = dir.join(TMP);
    let new = rewrite(raw, level);
    let written = std::fs::write(&tmp, &new).and_then(|_| std::fs::rename(&tmp, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("не записать: {}", io_why(&e, path)));
    }
    Ok(backup)
}

/// 0.8.0, «Вручную»: exactly `level` in `path` (fivem.cfg), up or down. Call only while FiveM is not running.
pub fn set_level(path: &Path, level: u32) -> Outcome {
    let level = level.min(MAX);
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::NoFile,
        Err(e) => return Outcome::Failed { why: format!("не прочитать: {}", io_why(&e, path)) },
    };
    if raw.starts_with(b"\xFF\xFE") || raw.starts_with(b"\xFE\xFF") {
        return Outcome::Failed { why: "файл в UTF-16, не трогаем".into() };
    }
    let was = current(&raw);
    if was == Some(level) {
        return Outcome::LevelSame { level };
    }
    match write_level(path, &raw, level) {
        Ok(backup) => Outcome::LevelSet { was, now: level, backup },
        Err(why) => Outcome::Failed { why },
    }
}

/// Log lines for the outcome (fivem-search.log).
pub fn log_lines(o: &Outcome) -> Vec<String> {
    let gib = |v: &u64| format!("{:.1} ГиБ", *v as f64 / (1024.0 * MIB as f64));
    let val = |v: &Option<u32>| v.map_or("(нет строки, 0)".to_string(), |v| v.to_string());
    match o {
        Outcome::NoFile => vec!["нет fivem.cfg (FiveM здесь ещё не запускался): не создаём".into()],
        Outcome::NoVram => vec!["видеопамять не узнать (DXGI): не трогаем".into()],
        Outcome::Small { vram, was } => {
            vec![format!("видеопамять {}: слишком мало для поднятия, не трогаем; {KEY} = {}", gib(vram), val(was))]
        }
        Outcome::Same { vram, was, want } => {
            vec![format!("видеопамять {}: нужно {want}, стоит {was}: не меньше, файл не тронут", gib(vram))]
        }
        Outcome::Written { vram, was, now, backup } => vec![
            format!("видеопамять {}: {KEY} {} → {now} ({} %)", gib(vram), val(was), percent(*now)),
            format!("копия до правки: {}", backup.display()),
        ],
        Outcome::LevelSame { level } => vec![format!("вручную {level} ({} %): уже стоит, файл не тронут", percent(*level))],
        Outcome::LevelSet { was, now, backup } => vec![
            format!("вручную: {KEY} {} → {now} ({} %)", val(was), percent(*now)),
            format!("копия до правки: {}", backup.display()),
        ],
        Outcome::Failed { why } => vec![format!("ошибка: {why}; FiveM запускается как раньше")],
    }
}

// ---------------------------------------------------------------- video memory

/// Dedicated video memory (DXGI), bytes, of the card the game runs on (0.8.0, pccheck.rs: the game's
/// `VideoCardDescription`), else of the biggest hardware adapter (0.7.6). None: no adapter answered.
pub fn vram() -> Option<u64> {
    crate::pccheck::game_vram()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tail of the owner's fivem.cfg (4.12.2026), as FiveM writes it: sorted, CRLF.
    const OWNER: &[u8] = b"// generated by CitizenFX\r\nunbindall\r\nseta \"ui_selectMusic\" \"dlc_awxm2018_theme_5_stems\"\r\nseta \"uiConnectHost\" \"\"\r\nseta \"vid_budgetScale\" \"20\"\r\nseta \"voice_enableNoiseSuppression\" \"true\"\r\n";
    const GIB: u64 = 1024 * MIB;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("coldz-texbudget-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn steps_by_video_memory() {
        assert_eq!(target(0), None);
        assert_eq!(target(2 * GIB), None);
        assert_eq!(target(4 * GIB), None);
        // 0.9.1: below 8 GB what fits in 70 % (6 GB cards: GTX 1060, RTX 2060)
        assert_eq!(target(6 * GIB), Some(5));
        assert_eq!(target(6_130 * MIB), Some(5));
        assert_eq!(target(7 * GIB), Some(8));
        assert_eq!(target(7_679 * MIB), Some(9));
        assert!(target(7_679 * MIB).unwrap() < target(7_680 * MIB).unwrap());
        // AMD 8 GB (8176 MiB) and NVIDIA 8 GB (8192 MiB)
        assert_eq!(target(8_176 * MIB), Some(MID));
        assert_eq!(target(8 * GIB), Some(MID));
        assert_eq!(target(10 * GIB), Some(MID));
        assert_eq!(target(11 * GIB), Some(MID));
        // 12 GB cards report 11.9–12 GiB
        assert_eq!(target(12_272 * MIB), Some(MAX));
        assert_eq!(target(12 * GIB), Some(MAX));
        assert_eq!(target(16 * GIB), Some(MAX));
        assert_eq!(target(32 * GIB), Some(MAX));
        assert_eq!((percent(MAX), percent(MID), percent(8), percent(0), percent(30)), (100, 50, 40, 0, 100));
        assert_eq!((gigabytes(12_272 * MIB), gigabytes(8_176 * MIB), gigabytes(32 * GIB)), (12, 8, 32));
        // 0.8.0: what this PC's cards report (RTX 5090 32 GB, RTX 2080 8 GB), and other usual ones
        assert_eq!((gigabytes(32_186 * MIB), gigabytes(7_982 * MIB), gigabytes(24_156 * MIB)), (32, 8, 24));
        assert_eq!((gigabytes(6 * GIB), gigabytes(3_993 * MIB), gigabytes(10 * GIB), gigabytes(0)), (6, 4, 10, 0));
    }

    #[test]
    fn reads_the_value_like_fivem() {
        assert_eq!(current(OWNER), Some(20));
        assert_eq!(current(b""), None);
        assert_eq!(current(b"seta \"ui_selectMusic\" \"x\"\r\n"), None);
        // set or seta, quotes or not, any case; the last line wins
        assert_eq!(current(b"set vid_budgetScale 8\n"), Some(8));
        assert_eq!(current(b"SETA \"VID_BUDGETSCALE\" \"12\""), Some(12));
        assert_eq!(current(b"seta \"vid_budgetScale\" \"4\"\r\nseta \"vid_budgetScale\" \"16\"\r\n"), Some(16));
        assert_eq!(current(b"  seta\t\"vid_budgetScale\"\t\"6\"  // mine\r\n"), Some(6));
        // not a number for FiveM's integer: 0; another variable with the same start: not ours
        assert_eq!(current(b"seta \"vid_budgetScale\" \"abc\"\r\n"), Some(0));
        assert_eq!(current(b"seta \"vid_budgetScale\" \"-3\"\r\n"), Some(0));
        assert_eq!(current(b"seta \"vid_budgetScale2\" \"9\"\r\nseta \"vid_budget\" \"9\"\r\n"), None);
        assert_eq!(current(b"// seta \"vid_budgetScale\" \"9\"\r\n"), None);
        // a UTF-8 BOM before the first line
        assert_eq!(current(b"\xEF\xBB\xBFseta \"vid_budgetScale\" \"2\"\r\n"), Some(2));
    }

    #[test]
    fn only_that_line_changes() {
        let low = b"// generated by CitizenFX\r\nseta \"cl_nickname\" \"\xD0\x92\xD0\xB0\xD1\x81\xD1\x8F\"\r\nseta \"vid_budgetScale\" \"0\"\r\nseta \"voice_enableNoiseSuppression\" \"true\"\r\n";
        let new = rewrite(low, MAX);
        assert_eq!(new, b"// generated by CitizenFX\r\nseta \"cl_nickname\" \"\xD0\x92\xD0\xB0\xD1\x81\xD1\x8F\"\r\nseta \"vid_budgetScale\" \"20\"\r\nseta \"voice_enableNoiseSuppression\" \"true\"\r\n");
        assert_eq!(current(&new), Some(20));
        // every line of it (the last one wins), each keeps its own line break; the last line without a break stays so
        let two = b"set vid_budgetScale 2\nseta \"a\" \"1\"\r\nseta \"vid_budgetScale\" \"4\"";
        assert_eq!(rewrite(two, MID), b"seta \"vid_budgetScale\" \"10\"\nseta \"a\" \"1\"\r\nseta \"vid_budgetScale\" \"10\"");
        // the BOM stays
        assert_eq!(rewrite(b"\xEF\xBB\xBFseta \"vid_budgetScale\" \"0\"\r\n", MAX), b"\xEF\xBB\xBFseta \"vid_budgetScale\" \"20\"\r\n");
    }

    #[test]
    fn missing_line_goes_to_the_end() {
        assert_eq!(rewrite(b"seta \"a\" \"1\"\r\nseta \"b\" \"2\"\r\n", MID), b"seta \"a\" \"1\"\r\nseta \"b\" \"2\"\r\nseta \"vid_budgetScale\" \"10\"\r\n");
        // no break after the last line: one is added first; LF files get LF
        assert_eq!(rewrite(b"seta \"a\" \"1\"\nseta \"b\" \"2\"", MAX), b"seta \"a\" \"1\"\nseta \"b\" \"2\"\nseta \"vid_budgetScale\" \"20\"\n");
        assert_eq!(rewrite(b"", MAX), b"seta \"vid_budgetScale\" \"20\"\r\n");
        assert_eq!(line(MAX), "seta \"vid_budgetScale\" \"20\"");
    }

    #[test]
    fn file_on_disk() {
        // no fivem.cfg: nothing created
        let d = tmp("nofile");
        assert_eq!(sync(&d.join(CFG), Some(12 * GIB)), Outcome::NoFile);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);

        let d = tmp("raise");
        let cfg = d.join(CFG);
        let low = b"// generated by CitizenFX\r\nseta \"uiConnectHost\" \"\"\r\nseta \"vid_budgetScale\" \"0\"\r\nseta \"voice_enableNoiseSuppression\" \"true\"\r\n";
        std::fs::write(&cfg, low).unwrap();
        // 4 GB or unknown: not touched, no copy
        assert_eq!(sync(&cfg, Some(4 * GIB)), Outcome::Small { vram: 4 * GIB, was: Some(0) });
        assert_eq!(sync(&cfg, None), Outcome::NoVram);
        assert_eq!(std::fs::read(&cfg).unwrap(), low);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        // 8 GB: the middle; the copy is the file as it was; no temporary file left
        let o = sync(&cfg, Some(8 * GIB));
        assert_eq!(o, Outcome::Written { vram: 8 * GIB, was: Some(0), now: MID, backup: d.join(BACKUP) });
        assert_eq!(o.raised(), Some((MID, 8 * GIB)));
        assert_eq!(std::fs::read(d.join(BACKUP)).unwrap(), low);
        assert_eq!(current(&std::fs::read(&cfg).unwrap()), Some(MID));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        assert_eq!(log_lines(&o)[0], "видеопамять 8.0 ГиБ: vid_budgetScale 0 → 10 (50 %)");
        // the same card again: not written (the time of the file stays)
        let before = std::fs::metadata(&cfg).unwrap().modified().unwrap();
        assert_eq!(sync(&cfg, Some(8 * GIB)), Outcome::Same { vram: 8 * GIB, was: MID, want: MID });
        assert_eq!(std::fs::metadata(&cfg).unwrap().modified().unwrap(), before);
        // 12 GB: up to the maximum; the copy is now the file with the middle
        let mid_file = std::fs::read(&cfg).unwrap();
        let o = sync(&cfg, Some(12 * GIB));
        assert_eq!(o.raised(), Some((MAX, 12 * GIB)));
        assert_eq!(std::fs::read(d.join(BACKUP)).unwrap(), mid_file);
        assert_eq!(std::fs::read(&cfg).unwrap(), rewrite(low, MAX));
        // never lowered: the owner's 20 with an 8 GB card, a hand-made 30 with 12 GB
        std::fs::write(&cfg, OWNER).unwrap();
        assert_eq!(sync(&cfg, Some(8 * GIB)), Outcome::Same { vram: 8 * GIB, was: 20, want: MID });
        std::fs::write(&cfg, b"seta \"vid_budgetScale\" \"30\"\r\n").unwrap();
        assert!(matches!(sync(&cfg, Some(24 * GIB)), Outcome::Same { was: 30, .. }));
        // no line yet: added at the end
        std::fs::write(&cfg, b"seta \"a\" \"1\"\r\n").unwrap();
        assert!(matches!(sync(&cfg, Some(16 * GIB)), Outcome::Written { was: None, now: MAX, .. }));
        assert_eq!(std::fs::read(&cfg).unwrap(), b"seta \"a\" \"1\"\r\nseta \"vid_budgetScale\" \"20\"\r\n");
        // read-only: left as it is, the error is said
        std::fs::write(&cfg, low).unwrap();
        let mut perm = std::fs::metadata(&cfg).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&cfg, perm.clone()).unwrap();
        let o = sync(&cfg, Some(12 * GIB));
        assert!(matches!(&o, Outcome::Failed { why } if why.contains("только для чтения")), "{o:?}");
        assert_eq!(std::fs::read(&cfg).unwrap(), low);
        assert!(log_lines(&o)[0].starts_with("ошибка: не записать: файл только для чтения"));
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&cfg, perm).unwrap();
        // UTF-16: not touched
        std::fs::write(&cfg, b"\xFF\xFEs\x00").unwrap();
        assert!(matches!(sync(&cfg, Some(12 * GIB)), Outcome::Failed { .. }));
        assert_eq!(std::fs::read(&cfg).unwrap(), b"\xFF\xFEs\x00");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 0.8.0: «Вручную»: exactly the chosen level, up or down; the same file rules as «Авто».
    #[test]
    fn manual_level() {
        let d = tmp("manual");
        let cfg = d.join(CFG);
        assert_eq!(set_level(&cfg, 12), Outcome::NoFile);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        // down from the owner's 20 to 8 (40 %): only that line, a copy of the file as it was, no temporary file
        std::fs::write(&cfg, OWNER).unwrap();
        let o = set_level(&cfg, 8);
        assert_eq!(o, Outcome::LevelSet { was: Some(20), now: 8, backup: d.join(BACKUP) });
        assert_eq!(std::fs::read(&cfg).unwrap(), rewrite(OWNER, 8));
        assert_eq!(std::fs::read(d.join(BACKUP)).unwrap(), OWNER);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        assert_eq!(log_lines(&o)[0], "вручную: vid_budgetScale 20 → 8 (40 %)");
        assert_eq!(o.raised(), None);
        // the same again: not written
        let before = std::fs::metadata(&cfg).unwrap().modified().unwrap();
        assert_eq!(set_level(&cfg, 8), Outcome::LevelSame { level: 8 });
        assert_eq!(std::fs::metadata(&cfg).unwrap().modified().unwrap(), before);
        assert_eq!(log_lines(&Outcome::LevelSame { level: 8 })[0], "вручную 8 (40 %): уже стоит, файл не тронут");
        // up, and above the slider: the maximum; no line: one at the end; 0 is a real level too
        assert!(matches!(set_level(&cfg, 99), Outcome::LevelSet { was: Some(8), now: MAX, .. }));
        std::fs::write(&cfg, b"seta \"a\" \"1\"\r\n").unwrap();
        assert!(matches!(set_level(&cfg, 0), Outcome::LevelSet { was: None, now: 0, .. }));
        assert_eq!(std::fs::read(&cfg).unwrap(), b"seta \"a\" \"1\"\r\nseta \"vid_budgetScale\" \"0\"\r\n");
        // read-only and UTF-16: not touched
        std::fs::write(&cfg, OWNER).unwrap();
        let mut perm = std::fs::metadata(&cfg).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&cfg, perm.clone()).unwrap();
        assert!(matches!(set_level(&cfg, 4), Outcome::Failed { .. }));
        assert_eq!(std::fs::read(&cfg).unwrap(), OWNER);
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&cfg, perm).unwrap();
        std::fs::write(&cfg, b"\xFF\xFEs\x00").unwrap();
        assert!(matches!(set_level(&cfg, 4), Outcome::Failed { .. }));
        assert_eq!(std::fs::read(&cfg).unwrap(), b"\xFF\xFEs\x00");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn budget_and_safe_levels() {
        assert_eq!((budget_mib(0), budget_mib(10), budget_mib(20), budget_mib(99)), (3000, 5500, 8000, 8000));
        // 70 % of the video memory: the auto steps fit it exactly
        for (gib, want) in [(2, 0), (4, 0), (6, 5), (8, 10), (10, 16), (11, 19), (12, 20), (16, 20), (32, 20)] {
            assert_eq!(safe_max(gib * GIB), want, "{gib} GiB");
        }
        assert_eq!(safe_max(8_176 * MIB), 10);
        assert_eq!(safe_max(0), 0);
        assert!(safe_max(8 * GIB) >= target(8 * GIB).unwrap() && safe_max(12 * GIB) >= target(12 * GIB).unwrap());
        // the mode from settings.json; settings of 0.7.6 (no mode) follow the old switch
        assert_eq!(mode_of("", 0, false), Mode::Auto);
        assert_eq!(mode_of("", 7, true), Mode::Off);
        assert_eq!(mode_of("auto", 0, true), Mode::Auto);
        assert_eq!(mode_of("manual", 14, false), Mode::Manual(14));
        assert_eq!(mode_of("manual", 40, false), Mode::Manual(MAX));
        assert_eq!(mode_of("off", 0, false), Mode::Off);
        assert_eq!(mode_of("weird", 0, false), Mode::Auto);
        assert_eq!((Mode::Auto.key(), Mode::Manual(3).key(), Mode::Off.key()), ("auto", "manual", "off"));
    }

    #[test]
    fn log_lines_say_what_happened() {
        assert_eq!(log_lines(&Outcome::NoFile), ["нет fivem.cfg (FiveM здесь ещё не запускался): не создаём"]);
        assert_eq!(log_lines(&Outcome::Small { vram: 4 * GIB, was: None }), ["видеопамять 4.0 ГиБ: слишком мало для поднятия, не трогаем; vid_budgetScale = (нет строки, 0)"]);
        assert_eq!(log_lines(&Outcome::Same { vram: 32 * GIB, was: 20, want: 20 }), ["видеопамять 32.0 ГиБ: нужно 20, стоит 20: не меньше, файл не тронут"]);
        assert_eq!(Outcome::NoVram.raised(), None);
    }

    #[test]
    fn cfg_in_appdata_citizenfx() {
        if let Some(p) = cfg_path() {
            assert!(p.ends_with(Path::new("CitizenFX").join("fivem.cfg")), "{}", p.display());
        }
    }

    /// The real adapters of this PC: only reads (DXGI), nothing is written.
    #[test]
    fn video_memory_of_this_pc() {
        if let Some(v) = vram() {
            assert!(v > 0);
            eprintln!("video memory: {} MiB → step {:?}", v / MIB, target(v));
        }
    }

    /// A copy of a real fivem.cfg: `COLDZ_TEXBUDGET_COPY=<copy> COLDZ_TEXBUDGET_VRAM_GIB=12 cargo test -- --ignored
    /// copy_of_a_real_file`. Never the file in %APPDATA%: the test refuses a path inside CitizenFX.
    #[test]
    #[ignore]
    fn copy_of_a_real_file() {
        let Some(path) = std::env::var_os("COLDZ_TEXBUDGET_COPY").map(PathBuf::from) else { return };
        assert!(!path.to_string_lossy().to_lowercase().contains("citizenfx"), "only a copy");
        let gib: u64 = std::env::var("COLDZ_TEXBUDGET_VRAM_GIB").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
        let before = std::fs::read(&path).unwrap();
        let o = sync(&path, Some(gib * GIB));
        let after = std::fs::read(&path).unwrap();
        eprintln!("{o:?}");
        for l in log_lines(&o) {
            eprintln!("{l}");
        }
        let changed: Vec<String> = lines(&after)
            .iter()
            .map(|&(s, e, _)| String::from_utf8_lossy(&after[s..e]).into_owned())
            .filter(|l| !before.windows(l.len().max(1)).any(|w| w == l.as_bytes()))
            .collect();
        eprintln!("строк до {}, после {}; новые строки: {changed:?}", lines(&before).len(), lines(&after).len());
    }
}
