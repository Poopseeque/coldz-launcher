//! 0.8.0: «Графика при входе» (README 7р). The player picks the game's graphics before joining: «Картошка», «Средне»,
//! «Хорошо» or «Не трогать» (the default: for everyone who never opens it nothing changes).
//!
//! Where the game keeps them (checked 4.12.2026 on the owner's PC and in FiveM's files): `%APPDATA%\CitizenFX\
//! gta5_settings.xml`. FiveM points the game's settings file there (`gta-core-five.dll`: `fxd:/gta5_settings.xml`;
//! `fxd:/` is `%APPDATA%\CitizenFX`, where `fivem.cfg` lives too, texbudget.rs). `Documents\Rockstar Games\GTA V\
//! settings.xml` belongs to the game started without FiveM: FiveM does not read it. The file is the game's XML: the
//! `<graphics>` part has one `<Name value="..." />` per setting; the game writes the whole file on every change.
//!
//! What the launcher does (lib.rs `play`, only when no FiveM process runs: a running game writes the file itself):
//!   1. only the fields of `TABLE` and `TextureQuality` inside `<graphics>`, and only those already in the file (nothing
//!      is added): the text between the quotes of `value` changes, every other byte of the file stays (encoding, BOM,
//!      line breaks, order). Resolution, monitor, adapter, DirectX, window mode (`<video>`, `DX_Version`), population
//!      density and variety (game play), frame scaling are never touched;
//!   2. before a field changes for the first time, its value as it was goes to `gta5_settings.xml.coldz-orig` next to the
//!      file (only the player's own values: a field the launcher changed already keeps its first value there);
//!      «Вернуть мои настройки» writes exactly those values back (nothing else) and removes that file;
//!   3. the writes go through a temporary file and a rename; the same values already there: nothing is written;
//!   4. no file (the game never started through FiveM on this PC): nothing is created; UTF-16, read-only, no
//!      `<graphics>`: not touched. Anything else: a line in fivem-search.log, FiveM starts as before.
//!
//! The values of each preset and why: README 7р (the menu levels of the game: 0 = «Нормальное» / off).

use serde::Serialize;
use std::path::{Path, PathBuf};

pub const FILE: &str = "gta5_settings.xml";
pub const ORIG: &str = "gta5_settings.xml.coldz-orig";
const TMP: &str = "gta5_settings.xml.coldz-tmp";
const ORIG_TMP: &str = "gta5_settings.xml.coldz-orig-tmp";

const MIB: u64 = 1024 * 1024;
/// Less video memory than this: «Нормальное» textures in every preset (3.5 GiB: 4 GB cards report 3.9–4 GiB).
pub const SMALL_VRAM: u64 = 3_584 * MIB;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Potato,
    Medium,
    Good,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Potato, Preset::Medium, Preset::Good];

    /// The name in settings.json and in the window.
    pub fn key(self) -> &'static str {
        match self {
            Preset::Potato => "potato",
            Preset::Medium => "medium",
            Preset::Good => "good",
        }
    }

    pub fn of_key(k: &str) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.key() == k)
    }

    /// For fivem-search.log.
    pub fn name_ru(self) -> &'static str {
        match self {
            Preset::Potato => "Картошка",
            Preset::Medium => "Средне",
            Preset::Good => "Хорошо",
        }
    }
}

pub const TEXTURE: &str = "TextureQuality";

/// (field, [Картошка, Средне, Хорошо]) in the order of the game's file; `TextureQuality` comes from `texture`.
/// The game's levels: quality 0 «Нормальное», 1 «Высокое», 2 «Очень высокое», 3 «Ультра»; Tessellation 0 off .. 3;
/// SoftShadows 0 sharp .. 3 softest, 4-5 the vendor ones; distance sliders 0.0 .. 1.0; Shadow_Distance 1.0 = not extended.
pub const TABLE: [(&str, [&str; 3]); 22] = [
    ("Tessellation", ["0", "2", "3"]),
    ("LodScale", ["0.000000", "0.500000", "1.000000"]),
    ("ShadowQuality", ["1", "2", "3"]),
    ("ReflectionQuality", ["0", "1", "2"]),
    ("ReflectionMSAA", ["0", "0", "0"]),
    ("SSAO", ["0", "1", "2"]),
    ("AnisotropicFiltering", ["0", "8", "16"]),
    ("MSAA", ["0", "0", "0"]),
    ("ParticleQuality", ["0", "1", "2"]),
    ("WaterQuality", ["0", "1", "2"]),
    ("GrassQuality", ["0", "1", "2"]),
    ("ShaderQuality", ["0", "1", "2"]),
    ("Shadow_SoftShadows", ["0", "1", "3"]),
    ("UltraShadows_Enabled", ["false", "false", "false"]),
    ("Shadow_Distance", ["1.000000", "1.000000", "1.000000"]),
    ("Shadow_LongShadows", ["false", "false", "false"]),
    ("FXAA_Enabled", ["false", "true", "true"]),
    ("TXAA_Enabled", ["false", "false", "false"]),
    ("PostFX", ["0", "1", "1"]),
    ("DoF", ["false", "false", "false"]),
    ("HdStreamingInFlight", ["false", "false", "false"]),
    ("MaxLodScale", ["0.000000", "0.000000", "0.000000"]),
];

/// Texture quality: «Нормальное» for «Картошка» and for cards under 4 GB, else «Высокое». «Очень высокое» never: the
/// server's own advice (z_menu gfxBudget): with it textures run out of FiveM's budget and vanish.
pub fn texture(p: Preset, vram: Option<u64>) -> &'static str {
    match p {
        Preset::Potato => "0",
        _ if vram.is_some_and(|v| v < SMALL_VRAM) => "0",
        _ => "1",
    }
}

/// Every value of the preset: (field, value) in the order of the file.
pub fn values(p: Preset, vram: Option<u64>) -> Vec<(&'static str, &'static str)> {
    let col = p as usize;
    let mut out: Vec<(&'static str, &'static str)> = TABLE.iter().map(|(f, v)| (*f, v[col])).collect();
    let at = out.iter().position(|(f, _)| *f == "MSAA").map_or(out.len(), |i| i + 1);
    out.insert(at, (TEXTURE, texture(p, vram)));
    out
}

/// Every field a preset may change, in the order of the file.
pub fn fields() -> Vec<&'static str> {
    values(Preset::Potato, None).into_iter().map(|(f, _)| f).collect()
}

// ---------------------------------------------------------------- the file (bytes)

fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if n.is_empty() || from > h.len() {
        return None;
    }
    h[from..].windows(n.len()).position(|w| w == n).map(|p| p + from)
}

/// The inside of `<graphics>…</graphics>`. None: the file has no such part.
fn graphics(b: &[u8]) -> Option<(usize, usize)> {
    let open = find(b, b"<graphics>", 0)? + b"<graphics>".len();
    let close = find(b, b"</graphics>", open)?;
    Some((open, close))
}

/// `value="…"` (or '…') in a tag between `from` and `to` (`to` is its `>`): the bytes between the quotes.
fn value_in(b: &[u8], from: usize, to: usize) -> Option<(usize, usize)> {
    let mut j = from;
    while let Some(v) = find(&b[..to], b"value", j) {
        j = v + 5;
        if v == 0 || !b[v - 1].is_ascii_whitespace() {
            continue;
        }
        let mut k = v + 5;
        while k < to && b[k].is_ascii_whitespace() {
            k += 1;
        }
        if k >= to || b[k] != b'=' {
            continue;
        }
        k += 1;
        while k < to && b[k].is_ascii_whitespace() {
            k += 1;
        }
        if k >= to || !matches!(b[k], b'"' | b'\'') {
            continue;
        }
        let q = b[k];
        let s = k + 1;
        let e = b[s..to].iter().position(|&c| c == q)? + s;
        return Some((s, e));
    }
    None
}

/// Where the value of each `<name … value="…" … />` inside `<graphics>` is (normally one).
fn spans(b: &[u8], name: &str) -> Vec<(usize, usize)> {
    let Some((start, end)) = graphics(b) else { return Vec::new() };
    let part = &b[..end];
    let open = format!("<{name}");
    let mut out = Vec::new();
    let mut i = start;
    while let Some(p) = find(part, open.as_bytes(), i) {
        let after = p + open.len();
        let Some(close) = find(part, b">", after) else { break };
        i = close + 1;
        // the name ends here: «<MSAA » is MSAA, «<MSAAFragments» is another field
        if !part.get(after).is_some_and(|c| c.is_ascii_whitespace() || *c == b'/') {
            continue;
        }
        if let Some(v) = value_in(part, after, close) {
            out.push(v);
        }
    }
    out
}

/// A value the launcher writes or keeps: short plain ASCII, nothing that breaks the XML.
fn safe(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 32
        && v.bytes().all(|c| c.is_ascii_graphic() && !matches!(c, b'"' | b'\'' | b'<' | b'>' | b'&' | b'='))
}

/// The value of a field in `<graphics>` as the file has it. None: no such field (or not a plain value). For the tests.
#[cfg(test)]
pub fn value(b: &[u8], name: &str) -> Option<String> {
    let &(s, e) = spans(b, name).first()?;
    std::str::from_utf8(&b[s..e]).ok().filter(|v| safe(v)).map(str::to_string)
}

/// One field the launcher changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub field: String,
    pub was: String,
    pub now: String,
}

/// The file with `want` set, and the fields that changed. A field missing from the file, or with a value that is not
/// plain, is left alone; nothing else in the file changes.
pub fn rewrite(b: &[u8], want: &[(&str, &str)]) -> (Vec<u8>, Vec<Change>) {
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut changes = Vec::new();
    for &(name, new) in want {
        if !safe(new) || changes.iter().any(|c: &Change| c.field == name) {
            continue;
        }
        let at = spans(b, name);
        let olds: Vec<&str> = at.iter().filter_map(|&(s, e)| std::str::from_utf8(&b[s..e]).ok()).collect();
        if olds.is_empty() || olds.len() != at.len() || olds.iter().any(|o| !safe(o)) || olds.iter().all(|o| *o == new) {
            continue;
        }
        changes.push(Change { field: name.to_string(), was: olds[0].to_string(), now: new.to_string() });
        edits.extend(at.into_iter().map(|(s, e)| (s, e, new.to_string())));
    }
    edits.sort_by_key(|e| e.0);
    let mut out = Vec::with_capacity(b.len() + 16);
    let mut at = 0;
    for (s, e, new) in edits {
        out.extend_from_slice(&b[at..s]);
        out.extend_from_slice(new.as_bytes());
        at = e;
    }
    out.extend_from_slice(&b[at..]);
    (out, changes)
}

/// `<VideoCardDescription>`: the graphics card the game ran on last (the game writes it itself).
pub fn video_card(b: &[u8]) -> Option<String> {
    let s = find(b, b"<VideoCardDescription>", 0)? + b"<VideoCardDescription>".len();
    let e = find(b, b"</VideoCardDescription>", s)?;
    let t = String::from_utf8_lossy(&b[s..e]).replace("&amp;", "&").trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// `<AdapterIndex value="N" />` of `<video>`: the number of the adapter the game asks DirectX for.
pub fn adapter_index(b: &[u8]) -> Option<u32> {
    let s = find(b, b"<video>", 0)?;
    let e = find(b, b"</video>", s)?;
    let p = find(&b[..e], b"<AdapterIndex", s)?;
    let close = find(&b[..e], b">", p)?;
    let (vs, ve) = value_in(b, p + b"<AdapterIndex".len(), close)?;
    std::str::from_utf8(&b[vs..ve]).ok()?.trim().parse().ok()
}

// ---------------------------------------------------------------- the player's own values

const ORIG_HEAD: &str = "# COLDZ: ваши значения до «Графики при входе». Вернуть: лаунчер, «Настройки», «Графика», «Вернуть мои настройки».";

/// The player's values from `gta5_settings.xml.coldz-orig`: (field, value) in the order of `fields()`. Unknown fields,
/// repeats and values that are not plain are skipped.
pub fn parse_orig(text: &str) -> Vec<(String, String)> {
    let known = fields();
    let mut out: Vec<(String, String)> = Vec::new();
    for l in text.lines().map(str::trim) {
        if l.starts_with('#') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if known.contains(&k) && safe(v) && !out.iter().any(|(f, _)| f == k) {
            out.push((k.to_string(), v.to_string()));
        }
    }
    out.sort_by_key(|(f, _)| known.iter().position(|k| k == f));
    out
}

fn orig_text(vals: &[(String, String)]) -> String {
    let mut t = format!("{ORIG_HEAD}\r\n");
    for (f, v) in vals {
        t.push_str(&format!("{f}={v}\r\n"));
    }
    t
}

// ---------------------------------------------------------------- on disk

/// `%APPDATA%\CitizenFX\gta5_settings.xml` (in the sandbox: its CitizenFX folder). None: no `APPDATA`.
pub fn settings_path() -> Option<PathBuf> {
    crate::texbudget::citizenfx_dir().map(|d| d.join(FILE))
}

fn is_utf16(b: &[u8]) -> bool {
    b.starts_with(b"\xFF\xFE") || b.starts_with(b"\xFE\xFF")
}

fn read_only(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly())
}

/// Writes through `tmp` and a rename (a crash in the middle leaves the old file whole).
fn write_atomic(path: &Path, tmp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let r = std::fs::write(tmp, bytes).and_then(|_| std::fs::rename(tmp, path));
    if r.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    r
}

/// What happened to gta5_settings.xml before «Играть».
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// No file: the game has not started through FiveM on this PC yet; nothing created.
    NoFile,
    /// Already as the preset says: not written.
    Same,
    /// Written; `saved` of the changed fields were the player's own values, kept in `gta5_settings.xml.coldz-orig`.
    Written { changes: Vec<Change>, saved: usize },
    /// Not touched (FiveM starts as before).
    Failed { why: String },
}

/// Sets the preset in `path` (gta5_settings.xml). Call only while no FiveM process runs.
pub fn apply(path: &Path, preset: Preset, vram: Option<u64>) -> Outcome {
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::NoFile,
        Err(e) => return Outcome::Failed { why: format!("не прочитать: {e}") },
    };
    if is_utf16(&raw) {
        return Outcome::Failed { why: "файл в UTF-16, не трогаем".into() };
    }
    if graphics(&raw).is_none() {
        return Outcome::Failed { why: "в файле нет <graphics>, не трогаем".into() };
    }
    let (new, changes) = rewrite(&raw, &values(preset, vram));
    if changes.is_empty() {
        return Outcome::Same;
    }
    if read_only(path) {
        return Outcome::Failed { why: "не записать: файл только для чтения".into() };
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    // the player's own values first: a field changed for the first time keeps the value it had
    let orig = dir.join(ORIG);
    let mut kept = match std::fs::read(&orig) {
        Ok(b) => parse_orig(&String::from_utf8_lossy(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Outcome::Failed { why: format!("не прочитать {ORIG}: {e}; файл не тронут") },
    };
    let before = kept.len();
    for c in &changes {
        if !kept.iter().any(|(f, _)| *f == c.field) {
            kept.push((c.field.clone(), c.was.clone()));
        }
    }
    let saved = kept.len() - before;
    if saved > 0 {
        let known = fields();
        kept.sort_by_key(|(f, _)| known.iter().position(|k| k == f));
        if let Err(e) = write_atomic(&orig, &dir.join(ORIG_TMP), orig_text(&kept).as_bytes()) {
            return Outcome::Failed { why: format!("не сохранить ваши значения в {}: {e}; файл не тронут", orig.display()) };
        }
    }
    if let Err(e) = write_atomic(path, &dir.join(TMP), &new) {
        return Outcome::Failed { why: format!("не записать: {e}") };
    }
    Outcome::Written { changes, saved }
}

/// «Вернуть мои настройки».
#[derive(Debug, Clone, PartialEq)]
pub enum Restored {
    /// No saved values: the launcher has not changed the file (or they are back already).
    NoBackup,
    /// gta5_settings.xml is gone: nothing to put them into (the saved values stay).
    NoFile,
    /// The saved values are in the file again (`changes`: those that differed), the copy is removed.
    Done { changes: Vec<Change> },
    Failed { why: String },
}

/// Writes the player's own values (gta5_settings.xml.coldz-orig) back into `path`; only those fields. Call only while
/// no FiveM process runs.
pub fn restore(path: &Path) -> Restored {
    let dir = path.parent().unwrap_or(Path::new("."));
    let orig = dir.join(ORIG);
    let kept = match std::fs::read(&orig) {
        Ok(b) => parse_orig(&String::from_utf8_lossy(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Restored::NoBackup,
        Err(e) => return Restored::Failed { why: format!("не прочитать {ORIG}: {e}") },
    };
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Restored::NoFile,
        Err(e) => return Restored::Failed { why: format!("не прочитать: {e}") },
    };
    if is_utf16(&raw) {
        return Restored::Failed { why: "файл в UTF-16, не трогаем".into() };
    }
    let want: Vec<(&str, &str)> = kept.iter().map(|(f, v)| (f.as_str(), v.as_str())).collect();
    let (new, changes) = rewrite(&raw, &want);
    if !changes.is_empty() {
        if read_only(path) {
            return Restored::Failed { why: "не записать: файл только для чтения".into() };
        }
        if let Err(e) = write_atomic(path, &dir.join(TMP), &new) {
            return Restored::Failed { why: format!("не записать: {e}") };
        }
    }
    if let Err(e) = std::fs::remove_file(&orig) {
        return Restored::Failed { why: format!("значения вернули, но {ORIG} не удалить: {e}") };
    }
    Restored::Done { changes }
}

/// For the window: is there a file, are the player's values kept, what card the game ran on.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub file: bool,
    pub orig: bool,
    pub card: Option<String>,
}

pub fn state(path: &Path) -> State {
    let raw = std::fs::read(path).ok();
    let orig = path.parent().is_some_and(|d| d.join(ORIG).is_file());
    State { file: raw.is_some(), orig, card: raw.as_deref().and_then(video_card) }
}

/// Log lines (fivem-search.log).
pub fn log_lines(o: &Outcome, preset: Preset) -> Vec<String> {
    match o {
        Outcome::NoFile => vec!["нет gta5_settings.xml (игра через FiveM здесь ещё не запускалась): не создаём".into()],
        Outcome::Same => vec![format!("«{}»: всё уже так, файл не тронут", preset.name_ru())],
        Outcome::Written { changes, saved } => {
            let list: Vec<String> = changes.iter().map(|c| format!("{} {}→{}", c.field, c.was, c.now)).collect();
            let mut v = vec![format!("«{}»: изменено полей {}: {}", preset.name_ru(), changes.len(), list.join(", "))];
            if *saved > 0 {
                v.push(format!("ваши значения ({saved}) сохранены в {ORIG}"));
            }
            v
        }
        Outcome::Failed { why } => vec![format!("ошибка: {why}; FiveM запускается как раньше")],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The owner's real `%APPDATA%\CitizenFX\gta5_settings.xml` (4.12.2026), byte for byte: ASCII, no BOM, CRLF, no
    /// line break after the last line.
    pub const REAL: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "\r\n",
        "<Settings>\r\n",
        "  <version value=\"27\" />\r\n",
        "  <configSource>SMC_AUTO</configSource>\r\n",
        "  <graphics>\r\n",
        "    <Tessellation value=\"3\" />\r\n",
        "    <LodScale value=\"1.000000\" />\r\n",
        "    <PedLodBias value=\"0.200000\" />\r\n",
        "    <VehicleLodBias value=\"0.000000\" />\r\n",
        "    <ShadowQuality value=\"3\" />\r\n",
        "    <ReflectionQuality value=\"3\" />\r\n",
        "    <ReflectionMSAA value=\"4\" />\r\n",
        "    <SSAO value=\"2\" />\r\n",
        "    <AnisotropicFiltering value=\"16\" />\r\n",
        "    <MSAA value=\"2\" />\r\n",
        "    <MSAAFragments value=\"0\" />\r\n",
        "    <MSAAQuality value=\"0\" />\r\n",
        "    <SamplingMode value=\"0\" />\r\n",
        "    <TextureQuality value=\"2\" />\r\n",
        "    <ParticleQuality value=\"2\" />\r\n",
        "    <WaterQuality value=\"2\" />\r\n",
        "    <GrassQuality value=\"3\" />\r\n",
        "    <ShaderQuality value=\"2\" />\r\n",
        "    <Shadow_SoftShadows value=\"5\" />\r\n",
        "    <UltraShadows_Enabled value=\"false\" />\r\n",
        "    <Shadow_ParticleShadows value=\"true\" />\r\n",
        "    <Shadow_Distance value=\"1.000000\" />\r\n",
        "    <Shadow_LongShadows value=\"false\" />\r\n",
        "    <Shadow_SplitZStart value=\"0.930000\" />\r\n",
        "    <Shadow_SplitZEnd value=\"0.890000\" />\r\n",
        "    <Shadow_aircraftExpWeight value=\"0.990000\" />\r\n",
        "    <Shadow_DisableScreenSizeCheck value=\"false\" />\r\n",
        "    <Reflection_MipBlur value=\"true\" />\r\n",
        "    <FXAA_Enabled value=\"false\" />\r\n",
        "    <TXAA_Enabled value=\"false\" />\r\n",
        "    <Lighting_FogVolumes value=\"true\" />\r\n",
        "    <Shader_SSA value=\"true\" />\r\n",
        "    <DX_Version value=\"2\" />\r\n",
        "    <CityDensity value=\"1.000000\" />\r\n",
        "    <PedVarietyMultiplier value=\"1.000000\" />\r\n",
        "    <VehicleVarietyMultiplier value=\"1.000000\" />\r\n",
        "    <PostFX value=\"3\" />\r\n",
        "    <DoF value=\"false\" />\r\n",
        "    <HdStreamingInFlight value=\"false\" />\r\n",
        "    <MaxLodScale value=\"0.000000\" />\r\n",
        "    <MotionBlurStrength value=\"0.000000\" />\r\n",
        "  </graphics>\r\n",
        "  <system>\r\n",
        "    <numBytesPerReplayBlock value=\"9000000\" />\r\n",
        "    <numReplayBlocks value=\"30\" />\r\n",
        "    <maxSizeOfStreamingReplay value=\"1024\" />\r\n",
        "    <maxFileStoreSize value=\"65536\" />\r\n",
        "  </system>\r\n",
        "  <audio>\r\n",
        "    <Audio3d value=\"false\" />\r\n",
        "  </audio>\r\n",
        "  <video>\r\n",
        "    <AdapterIndex value=\"0\" />\r\n",
        "    <OutputIndex value=\"0\" />\r\n",
        "    <ScreenWidth value=\"2560\" />\r\n",
        "    <ScreenHeight value=\"1440\" />\r\n",
        "    <RefreshRate value=\"359\" />\r\n",
        "    <Windowed value=\"2\" />\r\n",
        "    <VSync value=\"0\" />\r\n",
        "    <Stereo value=\"0\" />\r\n",
        "    <Convergence value=\"0.100000\" />\r\n",
        "    <Separation value=\"1.000000\" />\r\n",
        "    <PauseOnFocusLoss value=\"1\" />\r\n",
        "    <AspectRatio value=\"0\" />\r\n",
        "  </video>\r\n",
        "  <VideoCardDescription>NVIDIA GeForce RTX 5090</VideoCardDescription>\r\n",
        "</Settings>",
    );
    const GIB: u64 = 1024 * MIB;

    pub fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("coldz-gfx-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The lines of `a` and `b` that differ (CRLF split), as (a, b).
    fn diff_lines(a: &[u8], b: &[u8]) -> Vec<(String, String)> {
        let la: Vec<&[u8]> = a.split(|&c| c == b'\n').collect();
        let lb: Vec<&[u8]> = b.split(|&c| c == b'\n').collect();
        assert_eq!(la.len(), lb.len(), "the number of lines changed");
        la.iter()
            .zip(lb.iter())
            .filter(|(x, y)| x != y)
            .map(|(x, y)| (String::from_utf8_lossy(x).into_owned(), String::from_utf8_lossy(y).into_owned()))
            .collect()
    }

    #[test]
    fn preset_table() {
        // every preset sets the same fields, plain values; one more field (TextureQuality) after MSAA
        let f = fields();
        assert_eq!(f.len(), 23);
        assert_eq!(f[f.iter().position(|x| *x == "MSAA").unwrap() + 1], TEXTURE);
        for p in Preset::ALL {
            let v = values(p, Some(8 * GIB));
            assert_eq!(v.iter().map(|(f, _)| *f).collect::<Vec<_>>(), f, "{p:?}");
            assert!(v.iter().all(|(_, x)| safe(x)), "{p:?}");
            let get = |name: &str| v.iter().find(|(f, _)| *f == name).unwrap().1;
            // never MSAA (the most expensive), never the advanced extras; PostFX at most «Высокое» (server advice: white
            // haze in snow above it); textures never «Очень высокое» (server advice: they vanish)
            for (name, want) in [("MSAA", "0"), ("ReflectionMSAA", "0"), ("TXAA_Enabled", "false"), ("UltraShadows_Enabled", "false"), ("Shadow_LongShadows", "false"), ("HdStreamingInFlight", "false"), ("MaxLodScale", "0.000000"), ("Shadow_Distance", "1.000000"), ("DoF", "false")] {
                assert_eq!(get(name), want, "{p:?} {name}");
            }
            assert!(["0", "1"].contains(&get("PostFX")) && ["0", "1"].contains(&get(TEXTURE)), "{p:?}");
            // shadows never off (lighting breaks), the grass never «Ультра»
            assert_ne!(get("ShadowQuality"), "0");
            assert_ne!(get("GrassQuality"), "3");
        }
        // the presets go up: each value of «Средне» between «Картошка» and «Хорошо»
        for (name, [low, mid, high]) in TABLE {
            let n = |s: &str| if s == "true" { 1.0 } else if s == "false" { 0.0 } else { s.parse::<f64>().unwrap() };
            assert!(n(low) <= n(mid) && n(mid) <= n(high), "{name}");
        }
        // screen, adapter, DirectX, frame scaling and game play are never in the table
        for never in ["DX_Version", "AdapterIndex", "OutputIndex", "ScreenWidth", "ScreenHeight", "RefreshRate", "Windowed", "VSync", "SamplingMode", "CityDensity", "PedVarietyMultiplier", "VehicleVarietyMultiplier", "PedLodBias", "VehicleLodBias", "MotionBlurStrength", "VideoCardDescription"] {
            assert!(!f.contains(&never), "{never}");
        }
        // texture quality by video memory
        assert_eq!(texture(Preset::Potato, Some(32 * GIB)), "0");
        assert_eq!(texture(Preset::Good, Some(32 * GIB)), "1");
        assert_eq!(texture(Preset::Medium, Some(4 * GIB - 100 * MIB)), "1");
        assert_eq!(texture(Preset::Medium, Some(3 * GIB)), "0");
        assert_eq!(texture(Preset::Good, Some(2 * GIB)), "0");
        assert_eq!(texture(Preset::Good, None), "1");
        assert_eq!((Preset::of_key("potato"), Preset::of_key("good"), Preset::of_key(""), Preset::of_key("Potato")), (Some(Preset::Potato), Some(Preset::Good), None, None));
        assert_eq!(Preset::Medium.key(), "medium");
    }

    #[test]
    fn reads_the_real_file() {
        let b = REAL.as_bytes();
        assert_eq!(b.len(), 2428);
        let want = [("Tessellation", "3"), ("LodScale", "1.000000"), ("ShadowQuality", "3"), ("ReflectionQuality", "3"), ("ReflectionMSAA", "4"), ("MSAA", "2"), ("TextureQuality", "2"), ("GrassQuality", "3"), ("Shadow_SoftShadows", "5"), ("FXAA_Enabled", "false"), ("PostFX", "3"), ("MaxLodScale", "0.000000")];
        for (f, v) in want {
            assert_eq!(value(b, f).as_deref(), Some(v), "{f}");
        }
        // MSAA is not MSAAFragments/MSAAQuality; fields outside <graphics> are not ours
        assert_eq!(spans(b, "MSAA").len(), 1);
        assert_eq!(value(b, "ScreenWidth"), None);
        assert_eq!(value(b, "Nope"), None);
        assert_eq!(video_card(b).as_deref(), Some("NVIDIA GeForce RTX 5090"));
        assert_eq!(adapter_index(b), Some(0));
        // quotes and spaces as XML allows
        let odd = b"<graphics>\n<MSAA   value = '4'/>\n<PostFX\tvalue=\"2\" other=\"value=1\" />\n<SSAOx value=\"9\" /></graphics>";
        assert_eq!(value(odd, "MSAA").as_deref(), Some("4"));
        assert_eq!(value(odd, "PostFX").as_deref(), Some("2"));
        assert_eq!(value(odd, "SSAO"), None);
        assert_eq!((video_card(b"<x/>"), adapter_index(b"<video></video>")), (None, None));
    }

    #[test]
    fn only_the_values_change() {
        let b = REAL.as_bytes();
        let (new, changes) = rewrite(b, &values(Preset::Potato, Some(32 * GIB)));
        // the lines that differ are exactly the changed fields, the same line otherwise (indent, quotes, CRLF)
        let d = diff_lines(b, &new);
        assert_eq!(d.len(), changes.len());
        assert_eq!(changes.len(), 15);
        for (c, (was, now)) in changes.iter().zip(&d) {
            assert_eq!(was, &format!("    <{} value=\"{}\" />\r", c.field, c.was));
            assert_eq!(now, &format!("    <{} value=\"{}\" />\r", c.field, c.now));
        }
        // everything after </graphics> byte for byte (screen, adapter, card); before <graphics> too
        let tail = |x: &[u8]| x[find(x, b"</graphics>", 0).unwrap()..].to_vec();
        assert_eq!(tail(&new), tail(b));
        assert_eq!(&new[..find(&new, b"<graphics>", 0).unwrap()], &b[..find(b, b"<graphics>", 0).unwrap()]);
        assert_eq!(new.windows(2).filter(|w| w == b"\r\n").count(), 72);
        assert!(!new.ends_with(b"\n"));
        // all values set as wanted
        for (f, v) in values(Preset::Potato, Some(32 * GIB)) {
            assert_eq!(value(&new, f).as_deref(), Some(v), "{f}");
        }
        // again: nothing to change
        assert_eq!(rewrite(&new, &values(Preset::Potato, Some(32 * GIB))), (new.clone(), vec![]));
        // a UTF-8 BOM and LF line breaks stay as they are
        let lf = format!("\u{feff}{}", REAL.replace("\r\n", "\n"));
        let (new_lf, ch) = rewrite(lf.as_bytes(), &values(Preset::Good, None));
        assert!(new_lf.starts_with(b"\xEF\xBB\xBF<?xml") && !new_lf.contains(&b'\r'));
        assert_eq!(ch.len(), 8);
        // a field missing from the file is not added
        let without = REAL.replace("    <DoF value=\"false\" />\r\n", "");
        let (n2, _) = rewrite(without.as_bytes(), &values(Preset::Potato, None));
        assert!(!String::from_utf8(n2).unwrap().contains("<DoF"));
    }

    #[test]
    fn file_on_disk_and_back() {
        let d = tmp("disk");
        let path = d.join(FILE);
        std::fs::write(&path, REAL).unwrap();
        // «Картошка»: 15 fields, their values as they were go to the copy; no temporary file left
        let o = apply(&path, Preset::Potato, Some(32 * GIB));
        let Outcome::Written { changes, saved } = &o else { panic!("{o:?}") };
        assert_eq!((changes.len(), *saved), (15, 15));
        let kept = parse_orig(&std::fs::read_to_string(d.join(ORIG)).unwrap());
        assert_eq!(kept.len(), 15);
        assert!(kept.contains(&("ShadowQuality".into(), "3".into())) && kept.contains(&("PostFX".into(), "3".into())));
        assert!(std::fs::read_to_string(d.join(ORIG)).unwrap().starts_with("# COLDZ"));
        let mut names: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, [FILE, ORIG]);
        assert_eq!(value(&std::fs::read(&path).unwrap(), "ShadowQuality").as_deref(), Some("1"));
        assert!(log_lines(&o, Preset::Potato)[0].starts_with("«Картошка»: изменено полей 15: Tessellation 3→0, LodScale"));
        // the same again: not written (the time of the file stays)
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(apply(&path, Preset::Potato, Some(32 * GIB)), Outcome::Same);
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before);
        // «Хорошо» after «Картошка»: the copy keeps the first values (ShadowQuality 3, not 1), one more field (FXAA was
        // the player's false: «Картошка» did not change it)
        let o = apply(&path, Preset::Good, Some(32 * GIB));
        let Outcome::Written { changes, saved } = &o else { panic!("{o:?}") };
        assert_eq!((changes.len(), *saved), (14, 1));
        let kept = parse_orig(&std::fs::read_to_string(d.join(ORIG)).unwrap());
        assert_eq!(kept.len(), 16);
        assert!(kept.contains(&("ShadowQuality".into(), "3".into())) && kept.contains(&("FXAA_Enabled".into(), "false".into())));
        // meanwhile the player changes the resolution in the game: «Вернуть» puts back only the 16 saved fields (8 of
        // them differ from «Хорошо» now)
        let played = String::from_utf8(std::fs::read(&path).unwrap()).unwrap().replace("<ScreenWidth value=\"2560\"", "<ScreenWidth value=\"1920\"");
        std::fs::write(&path, &played).unwrap();
        let r = restore(&path);
        let Restored::Done { changes } = &r else { panic!("{r:?}") };
        assert_eq!(changes.len(), 8);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), REAL.replace("<ScreenWidth value=\"2560\"", "<ScreenWidth value=\"1920\""));
        assert!(!d.join(ORIG).exists());
        assert_eq!(restore(&path), Restored::NoBackup);
        // one preset, then back: the file is the original byte for byte
        std::fs::write(&path, REAL).unwrap();
        assert!(matches!(apply(&path, Preset::Medium, Some(8 * GIB)), Outcome::Written { .. }));
        assert!(matches!(restore(&path), Restored::Done { .. }));
        assert_eq!(std::fs::read(&path).unwrap(), REAL.as_bytes());
        let mut names: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, [FILE]);
        // the copy is there but the game's file is gone: the copy stays
        assert!(matches!(apply(&path, Preset::Potato, None), Outcome::Written { .. }));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(restore(&path), Restored::NoFile);
        assert!(d.join(ORIG).exists());
        let st = state(&path);
        assert_eq!((st.file, st.orig, st.card), (false, true, None));
        std::fs::write(&path, REAL).unwrap();
        assert_eq!(state(&path).card.as_deref(), Some("NVIDIA GeForce RTX 5090"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn leaves_strange_files_alone() {
        // no file: nothing created
        let d = tmp("strange");
        let path = d.join(FILE);
        assert_eq!(apply(&path, Preset::Potato, None), Outcome::NoFile);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        // UTF-16, no <graphics>: not touched, no copy
        for body in [&b"\xFF\xFE<\x00S\x00"[..], b"<Settings><video></video></Settings>"] {
            std::fs::write(&path, body).unwrap();
            assert!(matches!(apply(&path, Preset::Potato, None), Outcome::Failed { .. }));
            assert_eq!(std::fs::read(&path).unwrap(), body);
            assert!(!d.join(ORIG).exists());
        }
        // read-only: not touched, no copy
        std::fs::write(&path, REAL).unwrap();
        let mut perm = std::fs::metadata(&path).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&path, perm.clone()).unwrap();
        let o = apply(&path, Preset::Potato, None);
        assert!(matches!(&o, Outcome::Failed { why } if why.contains("только для чтения")), "{o:?}");
        assert_eq!(std::fs::read(&path).unwrap(), REAL.as_bytes());
        assert!(!d.join(ORIG).exists());
        assert!(log_lines(&o, Preset::Potato)[0].starts_with("ошибка: не записать"));
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&path, perm).unwrap();
        // a broken copy of the player's values: only good lines count
        assert_eq!(parse_orig("# x\r\nMSAA=2\r\nDX_Version=0\r\nPostFX=<3>\r\nMSAA=8\r\nbroken\r\nTessellation = 3\r\n"), vec![("Tessellation".to_string(), "3".to_string()), ("MSAA".to_string(), "2".to_string())]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The real gta5_settings.xml of this PC, if there is one: only READ, copied into a temporary folder, and the copy goes
    /// through every preset and back. The real file is never written (the test checks it is the same after).
    #[test]
    fn copy_of_this_pcs_file() {
        let Some(real) = settings_path().filter(|p| p.is_file()) else { return };
        let Ok(before) = std::fs::read(&real) else { return };
        let d = tmp("copy");
        let copy = d.join(FILE);
        std::fs::write(&copy, &before).unwrap();
        for p in Preset::ALL {
            let o = apply(&copy, p, Some(8 * GIB));
            assert!(matches!(o, Outcome::Written { .. } | Outcome::Same), "{p:?}: {o:?}");
            let now = std::fs::read(&copy).unwrap();
            for (f, v) in values(p, Some(8 * GIB)) {
                if value(&before, f).is_some() {
                    assert_eq!(value(&now, f).as_deref(), Some(v), "{p:?} {f}");
                }
            }
            assert_eq!(now.len() as i64 - before.len() as i64, values(p, Some(8 * GIB)).iter().map(|(f, v)| value(&before, f).map_or(0, |o| v.len() as i64 - o.len() as i64)).sum::<i64>());
        }
        assert!(matches!(restore(&copy), Restored::Done { .. } | Restored::NoBackup));
        assert_eq!(std::fs::read(&copy).unwrap(), before, "back to the original byte for byte");
        assert_eq!(std::fs::read(&real).unwrap_or_default(), before, "the real file is untouched");
        let _ = std::fs::remove_dir_all(&d);
    }
}
