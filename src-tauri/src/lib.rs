//! COLDZ launcher backend.
//!
//! The launcher never touches FiveM program files or game files. It only:
//!   * looks for an installed FiveM (fivem.rs: the path chosen by hand, registry, a running FiveM, usual folders and
//!     shortcuts; where it looked goes to fivem-search.log next to settings.json),
//!   * starts the real FiveM client with `fivem://connect/<address>` — not a second time while FiveM is starting or
//!     stuck (running.rs: that is FiveM's "LinkProtocolIPC" error); can close stuck FiveM processes on request,
//!   * reads the public server endpoints (/dynamic.json, /players.json, /info.json),
//!   * downloads a news JSON file (it may also carry the server address and the rules,
//!     so both can be changed without a new launcher build),
//!   * sends the player's nickname to our own server before "Play" (nick.rs: `POST /z_menu/nick`),
//!   * at start, before "Play" and on «Проверить связь» asks the Cfx.re services FiveM needs and our server
//!     separately (netcheck.rs): a provider that cuts Cfx.re is not the COLDZ server's fault,
//!   * on «Играть» asks the main server first and, when it does not answer, the reserve routes from news.json
//!     (route.rs, 0.3.5), and connects through the first that answers,
//!   * 0.5.4: before starting FiveM sets the game build the server asks for (`/info.json` vars) in FiveM's settings
//!     file `FiveM.app\CitizenFX.ini` (gamebuild.rs: only the keys FiveM itself writes when it joins), so FiveM
//!     downloads the build data in its start window, not inside the game,
//!   * 0.5.4: when the server's build needs FiveM's override `update.rpf` (storage.rs), downloads it into FiveM's cache
//!     before FiveM starts, from FiveM's own address, continuing after a break, checked by SHA-1,
//!   * 0.7.6: before starting FiveM raises FiveM's «Extended Texture Budget» (`vid_budgetScale` in
//!     `%APPDATA%\CitizenFX\fivem.cfg`) for the graphics card: 12 GB and more — the maximum, 8 GB — the middle, less —
//!     not touched (0.9.1: what fits in 70 % of the video memory, 4 GB and less not touched); only raised, a copy of the file first, a switch in «Настройки» (texbudget.rs),
//!   * 0.8.0: «Графика» in «Настройки» (README 7р): before FiveM starts sets the game's graphics preset the player picked
//!     («Картошка», «Средне», «Хорошо»; «Не трогать» by default) in `%APPDATA%\CitizenFX\gta5_settings.xml`: only the
//!     quality fields, the player's own values kept for «Вернуть мои настройки» (gfx.rs); the texture budget by the card,
//!     by hand or not at all (texbudget.rs); «Проверка компьютера» (pccheck.rs); «Починить текстуры» empties FiveM's
//!     server cache on request (texfix.rs); a test run that cannot change the PC: `COLDZ_SANDBOX` (sandbox.rs),
//!   * updates itself through the Tauri updater (signed with our own key).

mod anticheat;
mod conflicts;
mod fivem;
mod gamebuild;
mod gfx;
mod helper;
mod hosts;
mod launchapi;
mod localcode;
mod netcheck;
mod nick;
mod pccheck;
mod reset;
mod route;
mod running;
mod sandbox;
mod shellrun;
mod signin;
mod signinauto;
mod signinfail;
mod startup;
mod storage;
mod support;
mod texbudget;
mod texfix;
mod trapretry;
mod tunnel;
mod window;
mod zapret;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::Mutex;

const CONFIG_JSON: &str = include_str!("../../launcher.config.json");
const BUNDLED_NEWS: &str = include_str!("../../news/news.json");

const HTTP_TIMEOUT: Duration = Duration::from_secs(4);
const PING_TIMEOUT: Duration = Duration::from_secs(2);

// ---------------------------------------------------------------- settings

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Link {
    /// Icon name from ui/icons.js: vk, facebook, youtube, tiktok, discord, telegram, instagram, x.
    icon: String,
    label: String,
    /// Optional small text on the icon, e.g. "EN" / "PT".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    badge: Option<String>,
    /// Empty = button hidden.
    #[serde(default)]
    url: String,
    /// Window languages the button shows in (ru, en, es, pt-BR); empty = all. 20.11: Instagram per language.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    langs: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Config {
    server_name: String,
    /// Built-in address. Empty = not known yet (the launcher then waits for
    /// `serverAddress` in news.json). A non-empty `serverAddress` in news.json wins.
    #[serde(default)]
    server_address: String,
    /// 0.3.5: built-in reserve routes to the server (route.rs), `host:port`. A `relays` list in news.json wins
    /// (an empty list there = no reserve routes).
    #[serde(default)]
    relays: Vec<String>,
    /// 0.4.0: built-in sign-in hosts and relay tunnels (signin.rs). A `signin` object in news.json wins.
    #[serde(default)]
    signin: signin::Setup,
    /// 0.5.7 (netcheck.rs `answered_here`): how fast is too fast and where our addresses are. `proxyCheck` in news.json
    /// wins.
    #[serde(default)]
    proxy_check: netcheck::ProxyCheck,
    max_players: u32,
    owner_email: String,
    fivem_download_url: String,
    /// 0.5.0: where the portable build sends the player for a new version (it cannot update itself).
    #[serde(default)]
    portable_download_url: String,
    /// The first address of news.json (GitHub). Kept for older tools; the launcher asks `news_urls` too.
    news_url: String,
    /// 0.5.0: more addresses of the same news.json (coldz.vip): asked at the same time, the first good answer wins.
    #[serde(default)]
    news_urls: Vec<String>,
    /// 0.5.0: the public key news.json is signed with (minisign, base64 like the updater's `pubkey`; its own key,
    /// not the updater's). Empty: no check (only for a test build). A file without a good signature is not used:
    /// the launcher stays on the last good copy or the one built in.
    #[serde(default)]
    news_pubkey: String,
    #[serde(default)]
    links: Vec<Link>,
    /// 0.5.4 (storage.rs): FiveM's table of override files (build → sha1, address, size). `gameStorage` in news.json
    /// wins.
    #[serde(default)]
    game_storage: Vec<storage::Entry>,
    /// 0.5.4 (gamebuild.rs): `{"preset": false}` — the launcher does not touch CitizenFX.ini (starts FiveM as 0.5.3).
    /// `gameBuild.preset` in news.json wins.
    #[serde(default)]
    game_build: GameBuildSwitch,
    /// 0.7.6 (texbudget.rs): `{"preset": false}` — the launcher does not touch FiveM's texture budget (fivem.cfg) for
    /// anybody. `texBudget.preset` in news.json wins. The player's own switch is in «Настройки» (settings.json).
    #[serde(default)]
    tex_budget: GameBuildSwitch,
    /// 0.8.0 (gfx.rs): `{"preset": false}` — «Графика при входе» does not touch gta5_settings.xml for anybody (whatever
    /// the players picked). `gfx.preset` in news.json wins.
    #[serde(default)]
    gfx: GameBuildSwitch,
}

/// 0.5.4: the remote switch for writing CitizenFX.ini (gamebuild.rs).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct GameBuildSwitch {
    /// Set the server's game build in CitizenFX.ini before FiveM starts. Missing: on.
    #[serde(default = "preset_default")]
    preset: bool,
}

fn preset_default() -> bool {
    true
}

impl Default for GameBuildSwitch {
    fn default() -> Self {
        GameBuildSwitch { preset: true }
    }
}

fn config() -> &'static Config {
    static CFG: OnceLock<Config> = OnceLock::new();
    CFG.get_or_init(|| serde_json::from_str(CONFIG_JSON).expect("launcher.config.json is invalid"))
}

/// Where to connect: a plain `host:port` or a `cfx.re/join/<code>` link.
#[derive(Debug, Clone, PartialEq)]
enum Target {
    Direct { host: String, port: u16 },
    JoinCode(String),
}

fn parse_address(raw: &str) -> Target {
    let mut a = raw.trim();
    for prefix in ["fivem://connect/", "https://", "http://"] {
        if let Some(rest) = a.strip_prefix(prefix) {
            a = rest;
        }
    }
    let a = a.trim_end_matches('/');
    if let Some(code) = a.strip_prefix("cfx.re/join/") {
        return Target::JoinCode(code.to_string());
    }
    // A bare join code: short, letters/digits only, no dots or colon.
    if !a.contains('.') && !a.contains(':') && !a.is_empty() && a.len() <= 8 {
        return Target::JoinCode(a.to_string());
    }
    match a.rsplit_once(':') {
        Some((h, p)) => Target::Direct {
            host: h.to_string(),
            port: p.parse().unwrap_or(30120),
        },
        None => Target::Direct { host: a.to_string(), port: 30120 },
    }
}

fn connect_url(t: &Target) -> String {
    match t {
        Target::Direct { host, port } => format!("fivem://connect/{host}:{port}"),
        Target::JoinCode(code) => format!("fivem://connect/cfx.re/join/{code}"),
    }
}

/// Accepts only a sane `host:port`, host name, IP or cfx.re join code, so a typo
/// (or anything strange) in news.json can never end up in the fivem:// link.
fn valid_address(raw: &str) -> bool {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 100 {
        return false;
    }
    if let Some((_, p)) = raw.rsplit_once(':') {
        if !raw.contains("://") && p.parse::<u16>().map_or(true, |n| n == 0) {
            return false;
        }
    }
    match parse_address(raw) {
        Target::JoinCode(code) => {
            !code.is_empty() && code.len() <= 16 && code.chars().all(|c| c.is_ascii_alphanumeric())
        }
        Target::Direct { host, port } => {
            port != 0
                && !host.is_empty()
                && host.len() <= 253
                && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
                && !host.starts_with(['.', '-'])
        }
    }
}

/// Address from news.json (remote, cached or bundled). `None` = use the built-in one.
fn remote_address() -> &'static RwLock<Option<String>> {
    static ADDR: OnceLock<RwLock<Option<String>>> = OnceLock::new();
    ADDR.get_or_init(|| RwLock::new(None))
}

/// Reserve routes from news.json. `None` = the key is missing: use the built-in ones.
fn remote_relays() -> &'static RwLock<Option<Vec<String>>> {
    static RELAYS: OnceLock<RwLock<Option<Vec<String>>>> = OnceLock::new();
    RELAYS.get_or_init(|| RwLock::new(None))
}

/// 0.4.0: `signin` from news.json. `None` = the key is missing: use the built-in setup.
fn remote_signin() -> &'static RwLock<Option<signin::Setup>> {
    static S: OnceLock<RwLock<Option<signin::Setup>>> = OnceLock::new();
    S.get_or_init(|| RwLock::new(None))
}

/// 0.6.0: `netfix.hosts` from news.json: extra names for «Помощь со связью» (zapret.rs). Empty = the built-in ones only.
fn remote_netfix_hosts() -> &'static RwLock<Vec<String>> {
    static H: OnceLock<RwLock<Vec<String>>> = OnceLock::new();
    H.get_or_init(|| RwLock::new(Vec::new()))
}

/// 0.5.7: `proxyCheck` from news.json. `None` = the key is missing: the built-in one.
fn remote_proxy_check() -> &'static RwLock<Option<netcheck::ProxyCheck>> {
    static P: OnceLock<RwLock<Option<netcheck::ProxyCheck>>> = OnceLock::new();
    P.get_or_init(|| RwLock::new(None))
}

fn effective_proxy_check() -> netcheck::ProxyCheck {
    let remote = remote_proxy_check().read().ok().and_then(|g| g.clone());
    remote.unwrap_or_else(|| config().proxy_check.clone())
}

/// 0.5.4: `gameStorage` from news.json. `None` = the key is missing: the built-in table.
fn remote_storage() -> &'static RwLock<Option<Vec<storage::Entry>>> {
    static S: OnceLock<RwLock<Option<Vec<storage::Entry>>>> = OnceLock::new();
    S.get_or_init(|| RwLock::new(None))
}

/// 0.5.4: `gameBuild.preset` from news.json. `None` = no such key (or not true/false): launcher.config.json decides.
fn remote_preset() -> &'static RwLock<Option<bool>> {
    static S: OnceLock<RwLock<Option<bool>>> = OnceLock::new();
    S.get_or_init(|| RwLock::new(None))
}

/// `gameBuild.preset` of a news file: Some only for a real true/false.
fn preset_of_feed(v: &serde_json::Value) -> Option<bool> {
    v.get("gameBuild").and_then(|g| g.get("preset")).and_then(|p| p.as_bool())
}

/// Does the launcher write the game build to CitizenFX.ini (gamebuild.rs)? news.json wins over launcher.config.json.
fn preset_on(remote: Option<bool>, built_in: &GameBuildSwitch) -> bool {
    remote.unwrap_or(built_in.preset)
}

/// 0.7.6: `texBudget.preset` from news.json. `None` = no such key (or not true/false): launcher.config.json decides.
fn remote_tex_budget() -> &'static RwLock<Option<bool>> {
    static S: OnceLock<RwLock<Option<bool>>> = OnceLock::new();
    S.get_or_init(|| RwLock::new(None))
}

/// `texBudget.preset` of a news file: Some only for a real true/false.
fn tex_budget_of_feed(v: &serde_json::Value) -> Option<bool> {
    v.get("texBudget").and_then(|g| g.get("preset")).and_then(|p| p.as_bool())
}

/// 0.8.0: `gfx.preset` from news.json. `None` = no such key (or not true/false): launcher.config.json decides.
fn remote_gfx() -> &'static RwLock<Option<bool>> {
    static S: OnceLock<RwLock<Option<bool>>> = OnceLock::new();
    S.get_or_init(|| RwLock::new(None))
}

/// `gfx.preset` of a news file: Some only for a real true/false.
fn gfx_of_feed(v: &serde_json::Value) -> Option<bool> {
    v.get("gfx").and_then(|g| g.get("preset")).and_then(|p| p.as_bool())
}

/// FiveM's override files in use (storage.rs `clean`): from news.json, or the built-in ones.
fn effective_storage() -> Vec<storage::Entry> {
    let remote = remote_storage().read().ok().and_then(|g| g.clone());
    storage::clean(remote.as_ref().unwrap_or(&config().game_storage))
}

/// The sign-in hosts and tunnels in use (signin.rs `clean`): from news.json, or the built-in ones.
fn effective_signin() -> signin::Setup {
    let remote = remote_signin().read().ok().and_then(|g| g.clone());
    let mut setup = remote.unwrap_or_else(|| config().signin.clone());
    // 0.9.8: news.json without `rescue` says nothing about it: the built-in names
    if setup.rescue.is_none() {
        setup.rescue = config().signin.rescue.clone();
    }
    signin::clean(&setup)
}

/// Reads `serverAddress` from a news file. Missing, empty or invalid = back to the built-in address.
/// 0.3.5: also `relays` (a list of `host:port`): missing or not a list = the built-in reserve routes.
/// 0.4.0: also `signin` (an object: groups and tunnels): missing or not an object = the built-in setup.
fn apply_feed(v: &serde_json::Value) {
    let addr = v
        .get("serverAddress")
        .and_then(|a| a.as_str())
        .map(str::trim)
        .filter(|a| valid_address(a))
        .map(str::to_string);
    if let Ok(mut slot) = remote_address().write() {
        *slot = addr;
    }
    let relays = v
        .get("relays")
        .and_then(|r| r.as_array())
        .map(|list| list.iter().filter_map(|r| r.as_str()).map(str::to_string).collect::<Vec<_>>());
    if let Ok(mut slot) = remote_relays().write() {
        *slot = relays;
    }
    let signin = v
        .get("signin")
        .filter(|s| s.is_object())
        .and_then(|s| serde_json::from_value::<signin::Setup>(s.clone()).ok());
    if let Ok(mut slot) = remote_signin().write() {
        *slot = signin;
    }
    // 0.5.7: `proxyCheck` (an object): missing or not an object = the built-in one
    let proxy = v
        .get("proxyCheck")
        .filter(|p| p.is_object())
        .and_then(|p| serde_json::from_value::<netcheck::ProxyCheck>(p.clone()).ok());
    if let Ok(mut slot) = remote_proxy_check().write() {
        *slot = proxy;
    }
    // 0.5.4: `gameStorage` (a list): missing or not a list = the built-in table
    let table = v
        .get("gameStorage")
        .filter(|t| t.is_array())
        .and_then(|t| serde_json::from_value::<Vec<storage::Entry>>(t.clone()).ok());
    if let Ok(mut slot) = remote_storage().write() {
        *slot = table;
    }
    // 0.6.0: `netfix: {"hosts": [...]}` — more names for «Помощь со связью»; missing = only the built-in ones
    let netfix_hosts: Vec<String> = v
        .get("netfix")
        .and_then(|n| n.get("hosts"))
        .and_then(|h| h.as_array())
        .map(|l| l.iter().filter_map(|x| x.as_str()).map(str::to_string).take(200).collect())
        .unwrap_or_default();
    if let Ok(mut slot) = remote_netfix_hosts().write() {
        *slot = netfix_hosts;
    }
    // 0.5.4: `gameBuild: {"preset": false}` — CitizenFX.ini is not touched; missing or not true/false = built-in
    if let Ok(mut slot) = remote_preset().write() {
        *slot = preset_of_feed(v);
    }
    // 0.7.6: `texBudget: {"preset": false}` — fivem.cfg is not touched; missing or not true/false = built-in
    if let Ok(mut slot) = remote_tex_budget().write() {
        *slot = tex_budget_of_feed(v);
    }
    // 0.8.0: `gfx: {"preset": false}` — gta5_settings.xml is not touched; missing or not true/false = built-in
    if let Ok(mut slot) = remote_gfx().write() {
        *slot = gfx_of_feed(v);
    }
}

/// Only plain `host:port` addresses (a cfx.re/join code cannot be a reserve route), written as `host:port`, without
/// repeats and without the main address, at most `route::MAX_RELAYS`.
fn clean_relays(raw: &[String], primary: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in raw.iter().map(|r| r.trim()).filter(|r| valid_address(r)) {
        let Target::Direct { host, port } = parse_address(r) else { continue };
        let a = format!("{host}:{port}");
        if Some(a.as_str()) != primary && !out.contains(&a) {
            out.push(a);
        }
        if out.len() >= route::MAX_RELAYS {
            break;
        }
    }
    out
}

/// The main address as `host:port` (or `cfx.re/join/<code>`).
fn primary_address() -> Option<String> {
    effective_address().map(|a| display_address(&parse_address(&a)))
}

/// The reserve routes in use: from news.json, or the built-in ones.
fn effective_relays() -> Vec<String> {
    let remote = remote_relays().read().ok().and_then(|g| g.clone());
    clean_relays(remote.as_deref().unwrap_or(&config().relays), primary_address().as_deref())
}

/// The route chosen last (route.rs): by «Играть» or by the connection check.
fn current_route() -> &'static RwLock<Option<route::Route>> {
    static ROUTE: OnceLock<RwLock<Option<route::Route>>> = OnceLock::new();
    ROUTE.get_or_init(|| RwLock::new(None))
}

/// The chosen route, while it is still the main address or one of the reserve routes (news.json may change both).
fn valid_route() -> Option<route::Route> {
    let r = current_route().read().ok().and_then(|g| g.clone())?;
    let primary = primary_address()?;
    (r.address == primary || effective_relays().contains(&r.address)).then_some(r)
}

/// Where FiveM, the nick and the status go: the chosen route, or the main address.
fn route_address() -> Option<String> {
    valid_route().map(|r| r.address).or_else(effective_address)
}

/// Remembers the chosen route for this run and (when something answered) in settings.json for the next start.
fn remember_route(app: &AppHandle, r: &route::Route) {
    if let Ok(mut slot) = current_route().write() {
        *slot = Some(r.clone());
    }
    if r.kind == "none" || last_route(app) == r.address {
        return;
    }
    let _ = update_settings(app, |s| s.last_route = r.address.clone());
}

fn last_route(app: &AppHandle) -> String {
    settings_path(app).map(|p| nick::load(&p).last_route).unwrap_or_default()
}

/// «Играть», step 0 (0.3.5): the main server answers within ~3 s: straight to it; else the first reserve route that
/// answers (route.rs). Err("no_address"): no address yet. A cfx.re/join code is not asked: Cfx.re finds the server.
#[tauri::command]
async fn choose_route(app: AppHandle) -> Result<route::Route, String> {
    let Some(address) = effective_address() else {
        return Err("no_address".into());
    };
    let target = parse_address(&address);
    let primary = display_address(&target);
    let chosen = match &target {
        Target::JoinCode(_) => route::Route::main(&primary),
        Target::Direct { .. } => route::pick(&primary, &effective_relays(), &last_route(&app), route::PROBE_TIMEOUT).await,
    };
    remember_route(&app, &chosen);
    Ok(chosen)
}

/// The address the launcher really uses, or `None` if it is not set anywhere yet.
fn effective_address() -> Option<String> {
    if let Some(a) = remote_address().read().ok().and_then(|g| g.clone()) {
        return Some(a);
    }
    let built_in = config().server_address.trim();
    valid_address(built_in).then(|| built_in.to_string())
}

/// What players see and type into F8: `1.2.3.4:30120` or `cfx.re/join/abc123`.
fn display_address(t: &Target) -> String {
    match t {
        Target::Direct { host, port } => format!("{host}:{port}"),
        Target::JoinCode(code) => format!("cfx.re/join/{code}"),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PublicConfig {
    #[serde(flatten)]
    cfg: Config,
    version: String,
}

#[tauri::command]
fn get_config(app: AppHandle) -> PublicConfig {
    PublicConfig {
        cfg: config().clone(),
        version: app.package_info().version.to_string(),
    }
}

// ---------------------------------------------------------------- portable build (0.5.0)

/// The marker file of the portable build (README 11 / 7и): next to `COLDZ Launcher.exe`.
const PORTABLE_MARK: &str = "portable.txt";

/// Portable build: settings, logs and the news cache live next to the exe, in `data\`. None: the installed launcher.
fn portable_dir() -> Option<PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        portable_dir_of(&exe)
    })
    .clone()
}

fn portable_dir_of(exe: &std::path::Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    dir.join(PORTABLE_MARK).is_file().then(|| dir.join("data"))
}

/// Where settings.json and the logs live: `data\` of the portable build, or `%APPDATA%\com.coldz.launcher`.
fn config_dir(app: &AppHandle) -> Option<PathBuf> {
    portable_dir().or_else(|| app.path().app_config_dir().ok())
}

fn cache_dir(app: &AppHandle) -> Option<PathBuf> {
    portable_dir().map(|d| d.join("cache")).or_else(|| app.path().app_cache_dir().ok())
}

#[tauri::command]
fn is_portable() -> bool {
    portable_dir().is_some()
}

// ---------------------------------------------------------------- FiveM

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct FivemInfo {
    installed: bool,
    path: Option<String>,
    /// Which source found it (fivem.rs): manual, registry, process, folder, shortcut.
    found_by: Option<String>,
}

/// `<app config dir>\fivem-search.log`: where the launcher looked for FiveM (next to settings.json).
fn search_log_path(app: &AppHandle) -> Option<PathBuf> {
    config_dir(app).map(|d| d.join("fivem-search.log"))
}

/// What the log said last time: the window asks every few seconds while FiveM is missing, the log gets a new entry
/// only when the answer changes (or on a manual choice).
fn last_logged() -> &'static std::sync::Mutex<Option<String>> {
    static LAST: OnceLock<std::sync::Mutex<Option<String>>> = OnceLock::new();
    LAST.get_or_init(|| std::sync::Mutex::new(None))
}

/// Looks for FiveM (fivem.rs). `why` — a title for the log; `force` — write the log even if nothing changed.
fn find_fivem(app: &AppHandle, why: &str, force: bool) -> Option<fivem::Found> {
    let manual = settings_path(app)
        .map(|p| nick::load(&p).fivem_path)
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from);
    let (found, trace) = fivem::search(&fivem::System { manual });
    let key = found.as_ref().map_or_else(|| "none".to_string(), |f| f.path.display().to_string());
    let changed = last_logged()
        .lock()
        .map(|mut g| {
            let changed = g.as_deref() != Some(key.as_str());
            *g = Some(key.clone());
            changed
        })
        .unwrap_or(true);
    if force || changed {
        if let Some(log) = search_log_path(app) {
            let title = match &found {
                Some(f) => format!("{why}: FiveM найден ({}): {}", f.stage, f.path.display()),
                None => format!("{why}: FiveM не найден"),
            };
            fivem::write_log(&log, &title, &trace);
        }
    }
    found
}

fn info_of(found: Option<fivem::Found>) -> FivemInfo {
    FivemInfo {
        installed: found.is_some(),
        path: found.as_ref().map(|f| f.path.display().to_string()),
        found_by: found.map(|f| f.stage.to_string()),
    }
}

#[tauri::command]
fn detect_fivem(app: AppHandle) -> FivemInfo {
    info_of(find_fivem(&app, "проверка", false))
}

/// 0.9.0: the first-run wizard (README 7ш): GTA 5 found or not, FiveM found or not; the connection is the usual
/// `check_network`. `first`: not gone through and «Играть» never pressed (no nick, no route remembered): the window opens it
/// by itself once. Players of older versions have pressed «Играть», so an update does not show it to them.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
struct WizardInfo {
    first: bool,
    gta: Option<String>,
    fivem: FivemInfo,
}

/// GTA 5 for the wizard: the folder FiveM uses (CitizenFX.ini `IVPath`), else the first folder the Rockstar launcher log or
/// the registry names that has GTA5.exe (support.rs).
fn wizard_gta(fivem: &FivemInfo) -> Option<String> {
    let has_exe = |d: &std::path::Path| d.join("GTA5.exe").is_file() || d.join("GTA5_Enhanced.exe").is_file();
    let from_fivem = fivem.path.as_ref().and_then(|p| support::fivem_gta_dir(&support::app_dir(std::path::Path::new(p))));
    from_fivem
        .filter(|d| has_exe(d))
        .or_else(|| support::known_gta_dirs().into_iter().find(|d| has_exe(d)))
        .map(|d| d.display().to_string())
}

fn wizard_first(s: &nick::Settings) -> bool {
    !s.wizard_done && s.nick.trim().is_empty() && s.last_route.is_empty()
}

#[tauri::command]
fn wizard_info(app: AppHandle) -> WizardInfo {
    let s = settings_path(&app).map(|p| nick::load(&p)).unwrap_or_default();
    let fivem = detect_fivem(app.clone());
    WizardInfo { first: wizard_first(&s), gta: wizard_gta(&fivem), fivem }
}

/// The wizard was gone through or closed: it does not open by itself again.
#[tauri::command]
fn wizard_done(app: AppHandle) {
    let _ = update_settings(&app, |s| s.wizard_done = true);
}

/// "Choose FiveM.exe manually": the Windows file dialog. Ok(None) — closed without a choice; Err("not_fivem") — the
/// file does not lead to FiveM.exe (fivem.rs resolve), nothing saved; Ok(Some) — saved to settings.json and found.
#[tauri::command]
async fn pick_fivem(app: AppHandle, title: String) -> Result<Option<FivemInfo>, String> {
    #[cfg(windows)]
    let owner: isize = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map_or(0, |h| h.0 as isize);
    #[cfg(not(windows))]
    let owner: isize = 0;
    let picked = tauri::async_runtime::spawn_blocking(move || fivem::pick_file(&title, owner))
        .await
        .map_err(|_| "dialog_failed".to_string())?;
    let Some(file) = picked else {
        return Ok(None);
    };
    let Some(exe) = fivem::resolve(&file) else {
        if let Some(log) = search_log_path(&app) {
            fivem::write_log(&log, &format!("вручную выбран {}: это не FiveM.exe", file.display()), &[]);
        }
        return Err("not_fivem".into());
    };
    update_settings(&app, |s| s.fivem_path = exe.display().to_string())
        .1
        .map_err(|_| "save_failed".to_string())?;
    Ok(Some(info_of(find_fivem(&app, "указан вручную", true))))
}

// ---------------------------------------------------------------- 0.9.1: the GTA folder FiveM uses (README 7ы)

/// «Папка GTA 5» in «Настройки» and the wizard: the folder FiveM uses and the other copies of GTA 5 on this PC.
#[derive(Serialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct GtaFolder {
    /// FiveM (its FiveM.app folder) found: the folder can be changed.
    fivem: bool,
    /// The folder FiveM uses (`IVPath`). None: FiveM has not been told yet (it asks on its start).
    path: Option<String>,
    /// That folder has GTA5.exe.
    ok: bool,
    /// Other folders with GTA5.exe (the game's launcher log, the registry): one click to take one.
    others: Vec<String>,
}

/// `FiveM.app` of the FiveM the launcher found; the sandbox: `<folder>\FiveM\FiveM.app` (sandbox.rs).
fn fivem_app_dir(app: &AppHandle) -> Option<PathBuf> {
    if let Some(root) = sandbox::root() {
        return Some(root.join("FiveM").join("FiveM.app"));
    }
    find_fivem(app, "папка GTA", false).map(|f| support::app_dir(&f.path))
}

fn gta_folder_of(app_dir: Option<&std::path::Path>) -> GtaFolder {
    let has_exe = |d: &std::path::Path| d.join("GTA5.exe").is_file();
    let fivem = app_dir.is_some_and(|d| d.is_dir());
    let path = app_dir.and_then(support::fivem_gta_dir);
    let ok = path.as_deref().is_some_and(has_exe);
    let known = if sandbox::on() { Vec::new() } else { support::known_gta_dirs() };
    let mut others: Vec<PathBuf> = Vec::new();
    for k in known {
        let same = path.as_deref().is_some_and(|p| support::same_dir(p, &k));
        if !same && has_exe(&k) && !others.iter().any(|o| support::same_dir(o, &k)) {
            others.push(k);
        }
    }
    GtaFolder {
        fivem,
        path: path.map(|p| p.display().to_string()),
        ok,
        others: others.iter().map(|p| gamebuild::gta_dir_text(&p.display().to_string())).collect(),
    }
}

#[tauri::command]
fn gta_folder(app: AppHandle) -> GtaFolder {
    gta_folder_of(fivem_app_dir(&app).as_deref())
}

/// Changes the GTA folder FiveM uses. `dir`: one of `others`; None: the Windows dialog (GTA5.exe). Ok(None): closed
/// without a choice. Err: "fivem_running" (close FiveM first: it writes the file itself when it exits), "no_fivem",
/// "not_gta", "gta_enhanced", "chars", "read_only", "save_failed".
#[tauri::command]
async fn set_gta_folder(app: AppHandle, dir: Option<String>, title: String) -> Result<Option<GtaFolder>, String> {
    if fivem_running_now() {
        return Err("fivem_running".into());
    }
    let app_dir = fivem_app_dir(&app).filter(|d| d.is_dir()).ok_or_else(|| "no_fivem".to_string())?;
    let picked = match dir {
        Some(d) => PathBuf::from(d),
        None => {
            #[cfg(windows)]
            let owner: isize = app
                .get_webview_window("main")
                .and_then(|w| w.hwnd().ok())
                .map_or(0, |h| h.0 as isize);
            #[cfg(not(windows))]
            let owner: isize = 0;
            let start = support::fivem_gta_dir(&app_dir).filter(|d| d.is_dir());
            let file = tauri::async_runtime::spawn_blocking(move || {
                fivem::pick_file_of(&title, owner, "GTA5.exe\0GTA5.exe;PlayGTAV.exe;GTA5_Enhanced.exe\0*.exe\0*.exe\0\0", start.as_deref())
            })
            .await
            .map_err(|_| "dialog_failed".to_string())?;
            let Some(file) = file else {
                return Ok(None);
            };
            file
        }
    };
    let log = search_log_path(&app);
    let gta = gamebuild::gta_choice(&picked).map_err(|e| {
        if let Some(log) = &log {
            fivem::write_log(log, &format!("Папка GTA: выбрано {}: не подходит ({e})", picked.display()), &[]);
        }
        e.to_string()
    })?;
    // FiveM may have been started while the dialog was open
    if fivem_running_now() {
        return Err("fivem_running".into());
    }
    let gta_text = gamebuild::gta_dir_text(&gta.display().to_string());
    let outcome = gamebuild::write_gta_dir(&app_dir, &gta_text, &gamebuild::ansi_bytes, &gamebuild::ansi_text);
    if let Some(log) = &log {
        let line = match &outcome {
            Ok(gamebuild::GtaOutcome::Same) => format!("FiveM уже берёт эту папку, файл не тронут: {gta_text}"),
            Ok(gamebuild::GtaOutcome::Written { was }) => {
                format!("{} → {gta_text} (прежний файл: {})", was.as_deref().unwrap_or("(не было)"), gamebuild::GTA_BACKUP)
            }
            Err(e) => format!("не записано ({e}): {gta_text}"),
        };
        fivem::write_log(log, &format!("Папка GTA для FiveM (CitizenFX.ini IVPath), выбор игрока: {line}"), &[]);
    }
    outcome.map_err(|e| {
        let code = e.split(':').next().unwrap_or_default();
        if ["chars", "read_only"].contains(&code) { code.to_string() } else { "save_failed".to_string() }
    })?;
    Ok(Some(gta_folder_of(Some(&app_dir))))
}

/// When the launcher last started FiveM: a second "Play" while FiveM is still starting must not start it again.
fn last_launch() -> &'static std::sync::Mutex<Option<Instant>> {
    static LAST: OnceLock<std::sync::Mutex<Option<Instant>>> = OnceLock::new();
    LAST.get_or_init(|| std::sync::Mutex::new(None))
}

/// FiveM may take this long to show its window (update check, first start).
const STARTING_FOR: Duration = Duration::from_secs(150);

fn launched_recently() -> bool {
    last_launch().lock().ok().and_then(|g| *g).map_or(false, |t| t.elapsed() < STARTING_FOR)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayResult {
    /// "launched" — FiveM started with the link; "passed" — FiveM was open, the link went into it;
    /// "starting" — FiveM is still starting from the previous "Play", nothing done.
    action: &'static str,
    /// 0.5.4: the launcher has just set FiveM's game build settings (CitizenFX.ini written or created): FiveM may
    /// offer to update the game data first (the window says to press «Continue» and wait).
    build: bool,
    /// 0.7.6: the launcher has just raised FiveM's texture budget (texbudget.rs): the window says so in one line.
    #[serde(skip_serializing_if = "Option::is_none")]
    budget: Option<BudgetRaised>,
    /// 0.8.0: the launcher has just set the graphics preset the player picked (gfx.rs): one more line.
    #[serde(skip_serializing_if = "Option::is_none")]
    gfx: Option<GfxApplied>,
    /// 0.9.0 (anticheat.rs, from the 2.12 branch): the server requires the launcher while playing: the window says to keep
    /// it open. Only when true (older answers read only action and build).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    keep_open: bool,
}

/// 0.8.0: the preset written just now («potato» | «medium» | «good») and how many fields changed.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct GfxApplied {
    preset: &'static str,
    changed: u32,
}

/// 0.7.6: what the window says after «Играть»: the slider as FiveM shows it and the video memory, in whole GB.
#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
struct BudgetRaised {
    percent: u32,
    vram_gb: u32,
}

// ---------------------------------------------------------------- game build (0.5.4, gamebuild.rs)

/// What `/info.json` of the route asked for, kept between `game_build` and `play`.
struct BuildAsk {
    address: String,
    at: Instant,
    wanted: Result<gamebuild::Wanted, String>,
    /// 0.5.4 (storage.rs): the override file FiveM will need and does not have yet, and the FiveM.app it goes to.
    storage: Option<(storage::Entry, PathBuf)>,
}

/// What «Играть» learns from `game_build`.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct GameBuild {
    /// The server said what build it needs.
    ok: bool,
    /// 0.5.4: a game file to download before FiveM starts: all bytes and bytes already there (a part from last time).
    storage: Option<StorageNeed>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageNeed {
    total: u64,
    have: u64,
}

fn build_ask() -> &'static std::sync::Mutex<Option<BuildAsk>> {
    static ASK: OnceLock<std::sync::Mutex<Option<BuildAsk>>> = OnceLock::new();
    ASK.get_or_init(|| std::sync::Mutex::new(None))
}

/// An answer this old is not used by «Играть».
const BUILD_ASK_FOR: Duration = Duration::from_secs(120);

/// «Играть», with the nick (0.5.4): `vars` of `/info.json` of the chosen route (gamebuild.rs). Only reads; `play`
/// writes CitizenFX.ini right before FiveM starts, when FiveM is not running. Also says whether FiveM will need a game
/// file it does not have yet (storage.rs): the window then downloads it first (`storage_download`).
#[tauri::command]
async fn game_build(app: AppHandle) -> GameBuild {
    // 0.8.0: a test run (sandbox.rs) asks nothing and prepares no download
    if sandbox::on() {
        return GameBuild::default();
    }
    let Some(Target::Direct { host, port }) = route_address().map(|a| parse_address(&a)) else {
        return GameBuild::default();
    };
    let address = format!("{host}:{port}");
    let wanted = ask_game_build(&address, route::PROBE_TIMEOUT).await;
    let ok = wanted.is_ok();
    let storage = match &wanted {
        Ok(w) => {
            let w = w.clone();
            tauri::async_runtime::spawn_blocking(move || storage_needed(&app, &w)).await.ok().flatten()
        }
        Err(_) => None,
    };
    let need = storage.as_ref().and_then(|(e, dir)| {
        storage::missing(&storage::paths(dir, e), e).map(|have| StorageNeed { total: e.size, have })
    });
    if let Ok(mut slot) = build_ask().lock() {
        *slot = Some(BuildAsk { address, at: Instant::now(), wanted, storage });
    }
    GameBuild { ok, storage: need }
}

/// 0.5.4 (storage.rs): the override file FiveM will need for this server and does not have, when FiveM is installed,
/// not running, and its FiveM.exe knows the same file. Anything unusual goes to fivem-search.log.
fn storage_needed(app: &AppHandle, w: &gamebuild::Wanted) -> Option<(storage::Entry, PathBuf)> {
    let exe = fivem_exe_quiet(app)?;
    if running::state_of(&running::processes()).count > 0 {
        return None;
    }
    let app_dir = support::app_dir(&exe);
    if !app_dir.is_dir() {
        return None;
    }
    let ini = std::fs::read(gamebuild::ini_path(&exe)).unwrap_or_default();
    let e = storage::needed(w, &ini, &effective_storage())?;
    storage::missing(&storage::paths(&app_dir, &e), &e)?;
    let knows = std::fs::read(&exe).map(|b| storage::fivem_knows(&b, &e)).unwrap_or(false);
    if !knows {
        if let Some(log) = search_log_path(app) {
            let line = format!("{} ({} байт): в {} нет этого sha1 и адреса, не качаем", e.cache_name(), e.size, exe.display());
            fivem::write_log(&log, "«Играть»: файл игры для сервера (game-storage)", &[line]);
        }
        return None;
    }
    Some((e, app_dir))
}

/// The download running now (one at a time): its «Отменить».
fn storage_cancel_slot() -> &'static std::sync::Mutex<Option<std::sync::Arc<storage::Cancel>>> {
    static S: OnceLock<std::sync::Mutex<Option<std::sync::Arc<storage::Cancel>>>> = OnceLock::new();
    S.get_or_init(|| std::sync::Mutex::new(None))
}

/// For big files: no overall time limit (a stalled answer is caught by storage.rs), the same User-Agent.
fn download_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .user_agent(concat!("COLDZ-Launcher/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("download client")
        })
        .clone()
}

/// «Играть», 0.5.4: downloads (or continues) the game file `game_build` found missing into FiveM's cache
/// (storage.rs). Progress: event `storage-progress` ({done, total, phase}). Err: "cancelled" | "network" | "remote" |
/// "bad" | "space" | "disk" | "busy" | "none" (nothing to download any more).
#[tauri::command]
async fn storage_download(app: AppHandle) -> Result<(), String> {
    if sandbox::on() {
        return Err("cancelled".into());
    }
    let job = build_ask()
        .lock()
        .ok()
        .and_then(|g| g.as_ref().filter(|a| a.at.elapsed() < BUILD_ASK_FOR).and_then(|a| a.storage.clone()));
    let Some((entry, app_dir)) = job else {
        return Err("none".into());
    };
    let cancel = std::sync::Arc::new(storage::Cancel::default());
    {
        let mut slot = storage_cancel_slot().lock().map_err(|_| "busy".to_string())?;
        if slot.is_some() {
            return Err("busy".into());
        }
        *slot = Some(cancel.clone());
    }
    let paths = storage::paths(&app_dir, &entry);
    let before = storage::missing(&paths, &entry).unwrap_or(entry.size);
    let free = support::drive_of(&app_dir).map(|d| d.free);
    let started = Instant::now();
    let handle = app.clone();
    let result = storage::run(download_client(), app_dir, entry.clone(), free, cancel, move |p| {
        let _ = handle.emit("storage-progress", p);
    })
    .await;
    if let Ok(mut slot) = storage_cancel_slot().lock() {
        *slot = None;
    }
    // the download may take minutes: «Играть» right after it still uses this answer of the server
    if result.is_ok() {
        if let Ok(mut g) = build_ask().lock() {
            if let Some(a) = g.as_mut() {
                a.at = Instant::now();
                a.storage = None;
            }
        }
    }
    if let Some(log) = search_log_path(&app) {
        let now = storage::missing(&paths, &entry).unwrap_or(entry.size);
        let secs = started.elapsed().as_secs_f64().max(0.001);
        let got = now.saturating_sub(before);
        let mut lines = vec![
            format!("{} ← {}", paths.done.display(), entry.url),
            format!(
                "было {} из {} байт, стало {now}; {:.0} с, {:.1} МБ/с",
                before,
                entry.size,
                secs,
                got as f64 / secs / 1_000_000.0
            ),
        ];
        lines.push(match &result {
            Ok(()) => "готово: SHA-1 совпал, файл на месте".to_string(),
            Err(f) => format!("остановлено: {}", f.describe()),
        });
        fivem::write_log(&log, "«Играть»: файл игры для сервера (game-storage)", &lines);
    }
    result.map_err(|f| f.key().to_string())
}

/// «Отменить» under the download: the part stays, «Играть» continues it.
#[tauri::command]
fn storage_cancel() {
    if let Some(c) = storage_cancel_slot().lock().ok().and_then(|g| g.clone()) {
        c.cancel();
    }
}

/// `vars` of `http://<address>/info.json` → what FiveM needs (gamebuild.rs). Err: why nothing is set (for the log).
async fn ask_game_build(address: &str, wait: Duration) -> Result<gamebuild::Wanted, String> {
    let resp = http()
        .get(format!("http://{address}/info.json"))
        .timeout(wait)
        .send()
        .await
        .map_err(|_| "нет ответа /info.json".to_string())?;
    if !resp.status().is_success() {
        return Err(format!("/info.json: HTTP {}", resp.status().as_u16()));
    }
    let info: serde_json::Value = resp.json().await.map_err(|_| "/info.json не JSON".to_string())?;
    gamebuild::wanted(&info).map_err(str::to_string)
}

/// Right before FiveM starts (FiveM not running): CitizenFX.ini as the server asks. True: the file was written.
/// Anything else (no answer, an error) only goes to fivem-search.log: FiveM starts as before.
fn sync_game_build(app: &AppHandle, exe: &std::path::Path, address: &str) -> bool {
    let ask = build_ask().lock().ok().and_then(|mut g| g.take());
    let ini = gamebuild::ini_path(exe);
    let (head, outcome) = match ask {
        Some(a) if a.address == address && a.at.elapsed() < BUILD_ASK_FOR => match a.wanted {
            Ok(w) => (format!("сервер {address}: {}", w.describe()), Some(gamebuild::sync(&support::app_dir(exe), &w))),
            Err(why) => (format!("сервер {address}: {why}; файл не тронут, FiveM запускается как раньше"), None),
        },
        _ => (format!("сервер {address}: нет свежего ответа /info.json; файл не тронут"), None),
    };
    let written = matches!(outcome, Some(gamebuild::Outcome::Written { .. }));
    if let Some(log) = search_log_path(app) {
        let mut lines = vec![head, format!("файл: {}", ini.display())];
        if let Some(o) = &outcome {
            lines.extend(gamebuild::log_lines(o));
        }
        fivem::write_log(&log, "«Играть»: сборка игры для FiveM (CitizenFX.ini)", &lines);
    }
    written
}

/// 0.7.6: right before FiveM starts (FiveM not running): FiveM's «Extended Texture Budget» for the graphics card
/// (texbudget.rs). Off in «Настройки» or by `texBudget.preset: false` — not touched. Some: raised just now (the window
/// says so). Everything goes to fivem-search.log; an error only there, FiveM starts as before.
/// 0.8.0: the mode of «Графика» (`texBudgetMode`): «Авто» as above, «Вручную» exactly the chosen level, «Не трогать».
fn sync_tex_budget(app: &AppHandle) -> Option<BudgetRaised> {
    let title = "«Играть»: бюджет текстур FiveM (fivem.cfg)";
    let log = search_log_path(app);
    let s = settings_path(app).map(|p| nick::load(&p)).unwrap_or_default();
    let mode = texbudget::mode_of(&s.tex_budget_mode, s.tex_budget_level, s.tex_budget_off);
    let player_off = mode == texbudget::Mode::Off;
    let remote = remote_tex_budget().read().ok().and_then(|g| *g);
    if player_off || !preset_on(remote, &config().tex_budget) {
        if let Some(log) = &log {
            let why = if player_off { "«Не трогать» в настройках лаунчера" } else { "выключено: texBudget.preset = false" };
            fivem::write_log(log, title, &[why.to_string()]);
        }
        return None;
    }
    let Some(path) = texbudget::cfg_path() else {
        if let Some(log) = &log {
            fivem::write_log(log, title, &["нет %APPDATA%: не трогаем".to_string()]);
        }
        return None;
    };
    let outcome = match mode {
        texbudget::Mode::Manual(level) => texbudget::set_level(&path, level),
        _ => texbudget::sync(&path, texbudget::vram()),
    };
    if let Some(log) = &log {
        let mut lines = vec![format!("файл: {}", path.display())];
        lines.extend(texbudget::log_lines(&outcome));
        fivem::write_log(log, title, &lines);
    }
    outcome
        .raised()
        .map(|(scale, vram)| BudgetRaised { percent: texbudget::percent(scale), vram_gb: texbudget::gigabytes(vram) })
}

/// 0.8.0: right before FiveM starts (no FiveM process): the graphics preset the player picked (gfx.rs). «Не трогать»
/// (the default) or `gfx.preset: false` — not touched. Some: written just now (the window says so). Everything goes to
/// fivem-search.log; an error only there, FiveM starts as before.
fn sync_gfx(app: &AppHandle) -> Option<GfxApplied> {
    let preset = settings_path(app).and_then(|p| gfx::Preset::of_key(&nick::load(&p).gfx_preset))?;
    let title = "«Играть»: графика игры (gta5_settings.xml)";
    let log = search_log_path(app);
    let remote = remote_gfx().read().ok().and_then(|g| *g);
    if !preset_on(remote, &config().gfx) {
        if let Some(log) = &log {
            fivem::write_log(log, title, &["выключено: gfx.preset = false".to_string()]);
        }
        return None;
    }
    let Some(path) = gfx::settings_path() else {
        if let Some(log) = &log {
            fivem::write_log(log, title, &["нет %APPDATA%: не трогаем".to_string()]);
        }
        return None;
    };
    let outcome = gfx::apply(&path, preset, texbudget::vram());
    if let Some(log) = &log {
        let mut lines = vec![format!("файл: {}", path.display())];
        lines.extend(gfx::log_lines(&outcome, preset));
        fivem::write_log(log, title, &lines);
    }
    match outcome {
        gfx::Outcome::Written { changes, .. } => Some(GfxApplied { preset: preset.key(), changed: changes.len() as u32 }),
        _ => None,
    }
}

/// 0.8.0: a FiveM process runs (the game's files and FiveM's cache are FiveM's then). The sandbox: only when it says so.
fn fivem_running_now() -> bool {
    if sandbox::on() {
        return sandbox::fivem_running();
    }
    running::state_of(&running::processes()).count > 0
}

/// 0.8.0, the sandbox (sandbox.rs): what «Играть» writes before FiveM starts, into the sandbox folder; nothing is
/// started, nothing handed to Windows.
fn play_dry(app: &AppHandle) -> PlayResult {
    if sandbox::fivem_running() {
        return PlayResult { action: "passed", build: false, budget: None, gfx: None, keep_open: false };
    }
    let budget = sync_tex_budget(app);
    let gfx = sync_gfx(app);
    if let Some(log) = search_log_path(app) {
        fivem::write_log(&log, "«Играть» в песочнице (COLDZ_SANDBOX): FiveM не запускаем", &[]);
    }
    PlayResult { action: "launched", build: false, budget, gfx, keep_open: false }
}

/// Starts the real FiveM client and tells it to join our server (running.rs: not a second time).
/// Errors for the UI: no_address, fivem_missing, fivem_stuck (FiveM processes without a game window), launch_failed,
/// link_blocked (25.11.2026: the fivem:// link could not be handed to the shell; we never start FiveM.exe with
/// the link ourselves — the game refuses and its Cfx session stays open).
#[tauri::command]
fn play(app: AppHandle) -> Result<PlayResult, String> {
    // 0.8.0: a test run (sandbox.rs): dry, only the files of its folder
    if sandbox::on() {
        return Ok(play_dry(&app));
    }
    // 0.3.5: the route chosen right before (choose_route): the main server or a reserve route
    let Some(address) = route_address() else {
        return Err("no_address".into());
    };
    let url = connect_url(&parse_address(&address));
    let Some(exe) = find_fivem(&app, "«Играть»", false).map(|f| f.path) else {
        return Err("fivem_missing".into());
    };
    let decision = running::decide(&running::state_of(&running::processes()), launched_recently());
    // 0.9.0 (anticheat.rs): FiveM is starting or getting the link: the launcher keeps its session with the server
    let keep_open = anticheat::required();
    if decision != running::Decision::Stuck {
        anticheat::mark_played();
    }
    // 0.5.4: FiveM runs (open, starting, stuck): CitizenFX.ini is FiveM's now (it writes the file itself), not touched
    if decision != running::Decision::Launch {
        if let Some(log) = search_log_path(&app) {
            fivem::write_log(&log, "«Играть»: FiveM запущен, CitizenFX.ini не трогаем", &[]);
        }
        if let Ok(mut g) = build_ask().lock() {
            *g = None;
        }
    }
    let mut build = false;
    let mut budget = None;
    let mut gfx = None;
    let action = match decision {
        running::Decision::Starting => return Ok(PlayResult { action: "starting", build, budget: None, gfx: None, keep_open }),
        running::Decision::Stuck => return Err("fivem_stuck".into()),
        running::Decision::PassLink => "passed",
        running::Decision::Launch => {
            if let Ok(mut g) = last_launch().lock() {
                *g = Some(Instant::now());
            }
            // 0.5.4: the game build the server asks for, before FiveM reads the file (gamebuild.rs); switched off by
            // `gameBuild.preset: false` (news.json, else launcher.config.json): as 0.5.3
            let remote = remote_preset().read().ok().and_then(|g| *g);
            if !preset_on(remote, &config().game_build) {
                if let Some(log) = search_log_path(&app) {
                    fivem::write_log(&log, "«Играть»: запись CitizenFX.ini выключена (gameBuild.preset = false)", &[]);
                }
                if let Ok(mut g) = build_ask().lock() {
                    *g = None;
                }
            } else if let Target::Direct { host, port } = parse_address(&address) {
                build = sync_game_build(&app, &exe, &format!("{host}:{port}"));
            }
            // 0.7.6: FiveM's texture budget for the graphics card, before FiveM reads fivem.cfg (texbudget.rs)
            budget = sync_tex_budget(&app);
            // 0.8.0: the graphics preset the player picked, before the game reads gta5_settings.xml (gfx.rs)
            gfx = sync_gfx(&app);
            "launched"
        }
    };
    // FiveM refuses to start when its parent process is not the Windows shell or a browser
    // ("This application should be launched directly from the shell or a web browser").
    // So hand the fivem:// link to explorer.exe: the shell then starts FiveM itself (or, if FiveM is open,
    // FiveM passes the link to the running game).
    // 16.11.2026: explorer opens the link with the registered fivem:// handler. Missing or pointing to a FiveM.exe
    // that is gone, Windows shows «explorer.exe — Приложение не найдено» and FiveM does not start: point the handler
    // at the FiveM.exe found above first (fivem.rs ensure_link_handler); could not — skip explorer, start FiveM.exe.
    #[cfg(windows)]
    {
        hand_link(&app, &exe, &url, &address, "«Играть»")?;
        if action == "launched" {
            watch_trap(&app, &exe);
        }
        return Ok(PlayResult { action, build, budget, gfx, keep_open });
    }
    #[cfg(not(windows))]
    {
        app.opener()
            .open_url(&url, None::<&str>)
            .map(|_| PlayResult { action, build, budget, gfx, keep_open })
            .map_err(|_| "launch_failed".to_string())
    }
}

/// The fivem:// link to the Windows shell: it starts FiveM, or FiveM passes the link to the one that is open. `who` names the
/// caller in fivem-search.log («Играть», 0.9.9 the link once more). Err("link_blocked"): nothing could take the link.
#[cfg(windows)]
fn hand_link(app: &AppHandle, exe: &std::path::Path, url: &str, address: &str, who: &str) -> Result<(), String> {
    // 0.7.4 (01.12.2026, a player: Windows asked «DISTRICT 9 RP or FiveM?» for the fivem:// link, FiveM started from
    // that picker died with «launched directly from the shell»): the desktop shell itself runs `FiveM.exe "<link>"`,
    // exactly what the fivem:// handler does, so no picker and no foreign registration can get in (shellrun.rs). Only
    // when the shell cannot — the link to explorer.exe as before.
    match shellrun::run_via_shell(exe, &shellrun::link_arg(url)) {
        Ok(()) => {
            if let Some(log) = search_log_path(app) {
                fivem::write_log(&log, &format!("{who}: FiveM запущен оболочкой Windows"), &[format!("{} {}", exe.display(), url)]);
            }
            return Ok(());
        }
        Err(why) => {
            if let Some(log) = search_log_path(app) {
                fivem::write_log(&log, &format!("{who}: через оболочку не вышло, отдаём ссылку explorer.exe"), &[why]);
            }
        }
    }
    let (handler_ok, lines) = fivem::ensure_link_handler(exe);
    if !lines.is_empty() {
        if let Some(log) = search_log_path(app) {
            fivem::write_log(&log, &format!("{who}: обработчик ссылки fivem:// для {}", exe.display()), &lines);
        }
    }
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let explorer = std::path::Path::new(&windir).join("explorer.exe");
    if handler_ok && std::process::Command::new(&explorer).arg(url).spawn().is_ok() {
        return Ok(());
    }
    // 25.11.2026 (a player's crash dump: adhesive.dll, «This application should be launched directly from the
    // shell or a web browser»): no fallback to `FiveM.exe "<link>"` any more. That call is exactly what the
    // check refuses: the game dies and the Cfx session it opened keeps the account busy, so the next attempt
    // gets «Your account is already being used». docs/ПРАВИЛА.md: FiveM.exe with parameters is not allowed.
    // Could not hand the link to the shell — say so: the player starts FiveM himself and joins by address.
    if let Some(log) = search_log_path(app) {
        fivem::write_log(&log, &format!("{who}: ссылку fivem:// открыть нечем"), &[
            if handler_ok {
                "обработчик свой, но explorer.exe не запустился".to_string()
            } else {
                "обработчик fivem:// чужой или сломан, починить его не вышло".to_string()
            },
            format!("FiveM.exe с параметром не запускаем: игра так не стартует (adhesive). Адрес: {address}"),
        ]);
    }
    Err("link_blocked".into())
}

/// 0.9.9: FiveM's menu has been up a minute after «Играть» and the join has not started (trapretry.rs `Idle`, the first
/// `fivem-idle`): the link once more into the FiveM that is open, the same way «Играть» hands it to an open FiveM (the
/// link went into an open FiveM). No check, no nick, no start: only while FiveM is open with its window
/// (running.rs `PassLink`); else Err("not_open") and the window says F8 + connect at once.
#[tauri::command]
fn resend_link(app: AppHandle) -> Result<(), String> {
    if sandbox::on() {
        return Ok(());
    }
    let address = route_address().ok_or_else(|| "no_address".to_string())?;
    let url = connect_url(&parse_address(&address));
    let exe = find_fivem(&app, "ссылка в открытый FiveM ещё раз", false).map(|f| f.path).ok_or_else(|| "fivem_missing".to_string())?;
    if running::decide(&running::state_of(&running::processes()), launched_recently()) != running::Decision::PassLink {
        return Err("not_open".into());
    }
    #[cfg(windows)]
    return hand_link(&app, &exe, &url, &address, "Вход не начался, ссылка в открытый FiveM ещё раз");
    #[cfg(not(windows))]
    app.opener().open_url(&url, None::<&str>).map_err(|_| "launch_failed".to_string())
}

/// FiveM's «Early-exit trap» after a start (trapretry.rs): FiveM closed, the window decides whether to press «Играть»
/// again (app.js counts, at most trapretry::MAX_AUTO in a row).
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct TrapEvent {
    /// `0x140001050` or `Early-exit trap`
    signature: String,
    /// FiveM processes closed / not closed (FiveM runs as administrator: the window cannot start it again)
    closed: u32,
    failed: u32,
    max_auto: u32,
}

/// 0.9.5: FiveM could not sign in after a start (signinfail.rs): FiveM is left open with its error, the window asks the
/// player (app.js `onFivemSigninFail`). `via`: the sign-in through the COLDZ server was on, it did not help this time.
/// 0.9.9: the window asks only when the player turned the sign-in through the COLDZ server off himself (`refused`); else it
/// closes FiveM and presses «Играть» again by itself (at most `max_auto` times, one count with the trap and the update).
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct SigninFailEvent {
    via: bool,
    refused: bool,
    max_auto: u32,
}

/// 0.9.9: FiveM's menu is up and the join has not started (trapretry.rs `Idle`): `n` 1 — the window sends the link once more,
/// 2 (a minute later, still nothing) — the window says F8 + connect.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct IdleEvent {
    n: u32,
}

/// 0.9.8: FiveM showed «Error updating FiveM» after a start and was closed; the window presses «Играть» again (app.js
/// `onFivemUpdateFail`, at most `max_auto` times in a row), now through the COLDZ server.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct UpdateFailEvent {
    failed: u32,
    max_auto: u32,
}

/// After «Играть» started FiveM (not when the link went into an open FiveM): watch the log of this start on its own
/// thread; a trap there — close FiveM and tell the window (`fivem-trap`); 0.9.5: the failed sign-in — tell the window
/// (`fivem-signin-fail`), FiveM stays. Once per start; a newer start stops the older watcher.
fn watch_trap(app: &AppHandle, exe: &std::path::Path) {
    if sandbox::on() {
        return;
    }
    let logs = support::app_dir(exe).join("logs");
    let since = std::time::SystemTime::now();
    let gen = trapretry::new_generation();
    let app = app.clone();
    std::thread::spawn(move || {
        let alive = || running::state_of(&running::processes()).count > 0;
        // 0.9.5: FiveM's menu is up and the join has not started (11.12, a player from Moscow): the window says F8 + connect
        // 0.9.9: the first time the window sends the link once more by itself, the second (a minute later) says F8 + connect
        let idle_app = app.clone();
        let on_idle = move |n: u32| {
            if !trapretry::is_current(gen) {
                return;
            }
            if let Some(log) = search_log_path(&idle_app) {
                let what = if n <= 1 { "окно отправит ссылку в FiveM ещё раз" } else { "ссылка ещё раз не помогла; окно подсказало F8 и connect" };
                fivem::write_log(&log, "FiveM: меню открылось, вход на сервер не начался", &[format!(
                    "ждали {} с после меню; {what}",
                    trapretry::IDLE_AFTER.as_secs() * n as u64
                )]);
            }
            let _ = idle_app.emit("fivem-idle", IdleEvent { n });
        };
        let Some(seen) = trapretry::watch(&logs, since, || trapretry::is_current(gen), alive, running::update_error_shown, on_idle) else { return };
        if !trapretry::is_current(gen) {
            return;
        }
        let signature = match seen {
            trapretry::Seen::Trap(signature) => Some(signature),
            trapretry::Seen::UpdateFail => None,
            trapretry::Seen::SigninFail(line) => {
                let now = signin_status_now();
                let via = now.active;
                // 0.9.9: the player turned it off himself — the card asks him as in 0.9.5; otherwise it is needed on this PC
                // from now on, and the window starts FiveM again by itself (app.js `onFivemSigninFail`)
                let s = settings_path(&app).map(|p| nick::load(&p)).unwrap_or_default();
                let refused = signinauto::refused(s.signin_chosen, s.signin_always);
                let what = if via {
                    format!("включён (релей {}), не помог; окно запустит FiveM снова", now.tunnel.as_deref().unwrap_or("-"))
                } else if refused {
                    "выключен игроком в настройках, окно предложит включить".to_string()
                } else {
                    "выключен; окно закроет FiveM и запустит снова через сервер COLDZ".to_string()
                };
                let mut lines = vec![format!("лог FiveM: {line}"), format!("вход через сервер COLDZ: {what}")];
                lines.extend(route_stats_line());
                let title = "FiveM: не смог войти («Failed to connect to authentication services»)";
                for log in [search_log_path(&app), net_log_path(&app)].into_iter().flatten() {
                    fivem::write_log(&log, title, &lines);
                }
                if !via && !refused {
                    mark_signin_needed(&app, "FiveM не смог войти");
                }
                let _ = app.emit("fivem-signin-fail", SigninFailEvent { via, refused, max_auto: trapretry::MAX_AUTO });
                return;
            }
        };
        let (closed, failed) = running::close_matching(running::is_fivem);
        // the processes are gone before «Играть» runs again (else it is «stuck»): up to 15 s
        for _ in 0..30 {
            if !alive() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        if let Ok(mut g) = last_launch().lock() {
            *g = None;
        }
        let Some(signature) = signature else {
            let carried = carried_names();
            signin_lock().update_failed = true;
            let mut lines = vec![
                format!("обновление FiveM шло {}", if carried.iter().any(|h| h == tunnel::VOLUME_HOST) { "через сервер COLDZ" } else { "напрямую, дальше пойдёт через сервер COLDZ" }),
                format!("закрыто процессов: {closed}, не закрыто: {failed}"),
            ];
            lines.extend(route_stats_line());
            for log in [search_log_path(&app), net_log_path(&app)].into_iter().flatten() {
                fivem::write_log(&log, "FiveM: «Error updating FiveM» при запуске, FiveM закрыт", &lines);
            }
            // 0.9.9: needed on this PC: «Играть» turns the sign-in through the COLDZ server on by itself from now on
            mark_signin_needed(&app, "FiveM: «Error updating FiveM»");
            let _ = app.emit("fivem-update-fail", UpdateFailEvent { failed, max_auto: trapretry::MAX_AUTO });
            return;
        };
        if let Some(log) = search_log_path(&app) {
            fivem::write_log(&log, "FiveM: «Early-exit trap» при загрузке (сбой FiveM), FiveM закрыт", &[
                format!("подпись: {signature}"),
                format!("закрыто процессов: {closed}, не закрыто: {failed}"),
            ]);
        }
        let _ = app.emit("fivem-trap", TrapEvent { signature, closed, failed, max_auto: trapretry::MAX_AUTO });
    });
}

/// 0.5.7: what «Играть» would do with FiveM now (running.rs): "launch" | "passed" (it is open) | "starting" | "stuck". The
/// sign-in through the COLDZ server is only for a FiveM about to start: an open one has signed in already.
#[tauri::command]
fn fivem_state() -> &'static str {
    match running::decide(&running::state_of(&running::processes()), launched_recently()) {
        running::Decision::Launch => "launch",
        running::Decision::PassLink => "passed",
        running::Decision::Starting => "starting",
        running::Decision::Stuck => "stuck",
    }
}

/// "Close FiveM" after fivem_stuck: ends every FiveM process. (closed, failed) — failed: FiveM runs as administrator.
#[tauri::command]
fn close_fivem() -> (u32, u32) {
    if sandbox::on() {
        return (0, 0);
    }
    let result = running::close_matching(running::is_fivem);
    if let Ok(mut g) = last_launch().lock() {
        *g = None;
    }
    result
}

// ---------------------------------------------------------------- server status

#[derive(Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
struct Status {
    online: bool,
    players: u32,
    max_players: u32,
    ping_ms: Option<u32>,
    /// Address in use (for the "copy" line and F8 `connect`). Empty = not set yet.
    address: String,
    /// 0.3.5: the chosen route (route.rs): "main" | "reserve" | "none"; None: not chosen yet.
    route: Option<&'static str>,
}

fn http() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(3))
                .timeout(HTTP_TIMEOUT)
                .user_agent(concat!("COLDZ-Launcher/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("http client")
        })
        .clone()
}

async fn get_json(url: &str) -> Option<serde_json::Value> {
    let resp = http().get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json().await.ok()
}

fn as_u32(v: &serde_json::Value) -> Option<u32> {
    v.as_u64()
        .map(|n| n as u32)
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// "Ping" = time to open a TCP connection to the game port (best of 3).
/// Close to what FiveM shows and works without admin rights (no ICMP).
async fn tcp_ping(host: &str, port: u16) -> Option<u32> {
    let mut best: Option<u32> = None;
    for _ in 0..3 {
        let start = Instant::now();
        let ok = tokio::time::timeout(PING_TIMEOUT, tokio::net::TcpStream::connect((host, port)))
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false);
        if ok {
            let ms = start.elapsed().as_millis().max(1) as u32;
            best = Some(best.map_or(ms, |b| b.min(ms)));
        }
    }
    best
}

async fn status_direct(host: &str, port: u16) -> Status {
    let base = format!("http://{host}:{port}");
    let max_default = config().max_players;
    let (dynamic_url, players_url, info_url) = (
        format!("{base}/dynamic.json"),
        format!("{base}/players.json"),
        format!("{base}/info.json"),
    );
    let (dynamic, ping) = tokio::join!(get_json(&dynamic_url), tcp_ping(host, port));

    if let Some(d) = dynamic {
        return Status {
            online: true,
            players: d.get("clients").and_then(as_u32).unwrap_or(0),
            max_players: d.get("sv_maxclients").and_then(as_u32).unwrap_or(max_default),
            ping_ms: ping,
            ..Default::default()
        };
    }
    // Older servers: count /players.json and read the limit from /info.json.
    let (players, info) = tokio::join!(get_json(&players_url), get_json(&info_url));
    match players.as_ref().and_then(|p| p.as_array()) {
        Some(list) => Status {
            online: true,
            players: list.len() as u32,
            max_players: info
                .as_ref()
                .and_then(|i| i.pointer("/vars/sv_maxClients"))
                .and_then(as_u32)
                .unwrap_or(max_default),
            ping_ms: ping,
            ..Default::default()
        },
        None => Status { max_players: max_default, ..Default::default() },
    }
}

async fn status_join_code(code: &str) -> Status {
    let max_default = config().max_players;
    let url = format!("https://servers-frontend.fivem.net/api/servers/single/{code}");
    let Some(v) = get_json(&url).await else {
        return Status { max_players: max_default, ..Default::default() };
    };
    let data = v.get("Data").cloned().unwrap_or_default();
    let ping = match data
        .pointer("/connectEndPoints/0")
        .and_then(|e| e.as_str())
        .map(parse_address)
    {
        Some(Target::Direct { host, port }) => tcp_ping(&host, port).await,
        _ => None,
    };
    Status {
        online: true,
        players: data.get("clients").and_then(as_u32).unwrap_or(0),
        max_players: data.get("sv_maxclients").and_then(as_u32).unwrap_or(max_default),
        ping_ms: ping,
        ..Default::default()
    }
}

// ---------------------------------------------------------------- connection check (15.11)

/// `<app config dir>\net-check.log`: what answered how at the connection checks (netcheck.rs), next to settings.json.
fn net_log_path(app: &AppHandle) -> Option<PathBuf> {
    config_dir(app).map(|d| d.join("net-check.log"))
}

/// «Проверить связь», the check before «Играть» and (0.3.4) once at launcher start (netcheck.rs): the Cfx.re services
/// FiveM needs, our server separately (`/info.json`, the first thing FiveM asks when it joins), GitHub (news) to tell
/// "Cfx.re is cut" from "no internet".
#[tauri::command]
async fn check_network(app: AppHandle) -> netcheck::Report {
    // 0.3.5: the main server and the reserve routes (route.rs), all at once; the route for «Играть» is chosen too
    let server = async {
        match effective_address().map(|a| parse_address(&a)) {
            Some(Target::Direct { host, port }) => {
                let primary = format!("{host}:{port}");
                let relays = effective_relays();
                let answers = route::probe_all(&primary, &relays, netcheck::SERVER_TIMEOUT).await;
                let chosen = route::choose(&primary, &relays, &answers, &last_route(&app));
                remember_route(&app, &chosen);
                netcheck::ServerCheck { main: Some(answers.main), reserve: answers.reserve(), route: Some(chosen.kind) }
            }
            // no address yet, or a cfx.re/join code: its status itself comes from Cfx.re
            _ => netcheck::ServerCheck::default(),
        }
    };
    // 0.5.0: «is there internet at all» = GitHub or coldz.vip (news addresses) answers
    let control = async {
        let urls = news_urls();
        let futs: Vec<_> = urls.iter().map(|u| netcheck::answers(u)).collect();
        join_all(futs).await.into_iter().any(|a| a)
    };
    let (mut report, signin, pings) = tokio::join!(netcheck::run(server, control), signin_check(), route_pings());
    report.signin = signin;
    report.pings = pings;
    // 0.5.7: can the results be believed, and what «Играть» does with them
    report.proxy = !netcheck::answered_here(&report.pings, &effective_proxy_check()).is_empty();
    note_rescue(&mut report, &effective_signin());
    report.plan = netcheck::plan(&report);
    if let Some(log) = net_log_path(&app) {
        let (title, lines) = netcheck::log_lines(&report);
        fivem::write_log(&log, &title, &lines);
    }
    // 0.9.9: the provider cuts the sign-in (or FiveM's update) here: from now on «Играть» turns the sign-in through the COLDZ
    // server on by itself, also on the days the check lets it through (README 7ю: the check passes, FiveM fails)
    if report.plan == "via" {
        mark_signin_needed(&app, "проверка связи: план via");
    }
    report
}

/// 0.5.0: the ping to the main server and every reserve route at once (for the connection card and the log).
async fn route_pings() -> Vec<netcheck::RoutePing> {
    let Some(Target::Direct { host, port }) = effective_address().map(|a| parse_address(&a)) else {
        return Vec::new();
    };
    let mut targets: Vec<(&'static str, usize, String, String, u16)> = vec![("main", 0, format!("{host}:{port}"), host, port)];
    for (i, r) in effective_relays().iter().enumerate() {
        if let Target::Direct { host, port } = parse_address(r) {
            targets.push(("reserve", i + 1, r.clone(), host, port));
        }
    }
    let futs: Vec<_> = targets.iter().map(|t| tcp_ping(&t.3, t.4)).collect();
    let ms = join_all(futs).await;
    targets
        .into_iter()
        .zip(ms)
        .map(|((kind, index, address, _, _), ms)| netcheck::RoutePing { kind, index, address, ms })
        .collect()
}

// ---------------------------------------------------------------- restart notice (0.5.0; online graph removed in 0.5.3)

#[derive(Serialize, Default, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ServerInfo {
    /// Seconds until the announced restart (server clock, so a wrong PC clock does not matter). None: none announced.
    restart_in: Option<i64>,
    // 0.8.0: the weather and the next event on the server for the status line (`/info.json` vars of winter-server
    // z_menu server/worldinfo.lua, every one a string, "" = none). An older server has none of them: all None, the window
    // hides the cell. The window says them in its own words by the keys (the server's label is not taken).
    /// Air temperature, °C (`coldz_temp`, "-24").
    temp: Option<i32>,
    /// In-game hour 0–23 (`coldz_hour`).
    hour: Option<u8>,
    /// In-game time "HH:MM" (`coldz_clock`).
    clock: Option<String>,
    /// Night by the server's weather sync (`coldz_night`, "1"/"0").
    night: Option<bool>,
    /// The weather key, upper case (`coldz_weather`: BLIZZARD, SNOW, XMAS, SNOWLIGHT, FOGGY, OVERCAST, CLOUDS, CLEAR,
    /// EXTRASUNNY...).
    weather: Option<String>,
    /// The next event, lower case (`coldz_event`: crash, plane, train, ifv, humvee, convoy, drone, squad, bighorde...).
    event: Option<String>,
    /// Seconds until it starts, by the server clock; None with no event or one whose time has come.
    event_in: Option<i64>,
    /// 0.9.0 (README 7ч): a line from the server under the status («Техработы до 18:00»), set by `znotice` or from F10
    /// (winter-server z_menu server/launcherapi.lua), from `/z_menu/online` `notice = {text, until}`. None: none or gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    notice: Option<String>,
    /// Seconds the line still lives, by the server clock.
    #[serde(skip_serializing_if = "Option::is_none")]
    notice_left: Option<i64>,
}

/// 0.9.0: the server's line: text without control characters, up to 120 characters, still alive by the server clock.
fn parse_notice(v: &serde_json::Value, now: i64) -> (Option<String>, Option<i64>) {
    let Some(n) = v.get("notice") else { return (None, None) };
    let text: String = n.get("text").and_then(|t| t.as_str()).unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).take(120).collect();
    let text = text.trim().to_string();
    let until = n.get("until").and_then(|u| u.as_i64()).unwrap_or(0);
    if text.is_empty() || until <= now {
        return (None, None);
    }
    (Some(text), Some(until - now))
}

/// `/z_menu/online` (winter-server z_menu server/online.lua): { now, restartAt, ... }; 0.5.3 reads only the restart.
fn parse_online(v: &serde_json::Value) -> Option<ServerInfo> {
    if v.get("ok").and_then(|o| o.as_bool()) != Some(true) {
        return None;
    }
    let now = v.get("now").and_then(|n| n.as_i64())?;
    let restart = v.get("restartAt").and_then(|r| r.as_i64()).unwrap_or(0);
    let (notice, notice_left) = parse_notice(v, now);
    Some(ServerInfo {
        restart_in: (restart > now).then_some(restart - now),
        notice,
        notice_left,
        ..ServerInfo::default()
    })
}

/// 0.8.0: the server clock of `/z_menu/online` (`now`), to count «через N мин» of the event like the restart.
fn online_now(v: &serde_json::Value) -> Option<i64> {
    if v.get("ok").and_then(|o| o.as_bool()) != Some(true) {
        return None;
    }
    v.get("now").and_then(|n| n.as_i64())
}

/// 0.8.0: the weather and the next event from `/info.json` vars into `info` (z_menu worldinfo.lua). FXServer gives every
/// var as a string; "" and "0" mean none. Keys are checked (letters, digits, _), so the window only ever sees a short key
/// it looks up in its own texts. `now`: the server clock if it answered `/z_menu/online`, else the PC clock.
fn parse_info_world(v: &serde_json::Value, now: i64, info: &mut ServerInfo) {
    let var = |name: &str| -> Option<String> {
        let x = v.pointer(&format!("/vars/{name}"))?;
        let s = x.as_str().map(|s| s.trim().to_string()).or_else(|| x.as_i64().map(|n| n.to_string()))?;
        (!s.is_empty()).then_some(s)
    };
    let key = |s: String| -> Option<String> {
        (s.len() <= 32 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(s)
    };
    info.temp = var("coldz_temp").and_then(|s| s.replace('\u{2212}', "-").parse::<i32>().ok()).filter(|t| (-90..=60).contains(t));
    info.hour = var("coldz_hour").and_then(|s| s.parse::<u8>().ok()).filter(|h| *h < 24);
    info.clock = var("coldz_clock").filter(|s| {
        let b = s.as_bytes();
        s.is_ascii() && b.len() == 5 && b[2] == b':' && s[..2].parse::<u8>().is_ok_and(|h| h < 24) && s[3..].parse::<u8>().is_ok_and(|m| m < 60)
    });
    info.night = var("coldz_night").and_then(|s| match s.as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    });
    info.weather = var("coldz_weather").and_then(key).map(|s| s.to_ascii_uppercase());
    let at = var("coldz_event_at").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let event = var("coldz_event").and_then(key).map(|s| s.to_ascii_lowercase());
    // an event without a time, or whose time has come (it waits for players, the server is late): not shown
    if let Some(event) = event.filter(|_| at > now) {
        info.event = Some(event);
        info.event_in = Some(at - now);
    }
}

/// An older server without `/z_menu/online`: `vars.coldz_restart_at` of `/info.json` and the PC clock.
fn parse_info_restart(v: &serde_json::Value, local_now: i64) -> Option<i64> {
    let at = v.pointer("/vars/coldz_restart_at").and_then(|a| a.as_str().and_then(|s| s.trim().parse::<i64>().ok()).or(a.as_i64()))?;
    (at > local_now).then_some(at - local_now)
}

/// The restart notice and (0.8.0) the weather and the next event, through the chosen route (the window asks once a minute).
/// Both answers are asked at once: `/info.json` always (0.8.0: the world lives in its vars), `/z_menu/online` for the
/// restart and the server clock.
#[tauri::command]
async fn server_info() -> ServerInfo {
    let Some(Target::Direct { host, port }) = route_address().map(|a| parse_address(&a)) else {
        return ServerInfo::default();
    };
    let base = format!("http://{host}:{port}");
    let (online_url, info_url) = (format!("{base}/z_menu/online"), format!("{base}/info.json"));
    let (online, info_json) = tokio::join!(get_json(&online_url), get_json(&info_url));
    server_info_from(online.as_ref(), info_json.as_ref(), netcheck::unix_now() as i64)
}

/// The answers of `server_info` put together (tests: no network).
fn server_info_from(online: Option<&serde_json::Value>, info_json: Option<&serde_json::Value>, local_now: i64) -> ServerInfo {
    let server_now = online.and_then(online_now);
    let mut info = match online.and_then(parse_online) {
        Some(info) => info,
        None => ServerInfo {
            restart_in: info_json.and_then(|v| parse_info_restart(v, local_now)),
            ..ServerInfo::default()
        },
    };
    if let Some(v) = info_json {
        parse_info_world(v, server_now.unwrap_or(local_now), &mut info);
    }
    info
}

// ---------------------------------------------------------------- sign-in through the COLDZ server (0.4.0, signin.rs)

/// What the launcher keeps about the route while it runs.
#[derive(Default)]
struct SigninRun {
    /// The forwarding task (tunnel.rs `serve`) and what it forwards.
    task: Option<tauri::async_runtime::JoinHandle<()>>,
    forward: Option<std::sync::Arc<tunnel::Forward>>,
    ip: Option<std::net::IpAddr>,
    /// The hosts file carries the launcher's block.
    active: bool,
    /// The tunnel that answered at the last check.
    tunnel_ok: Option<signin::Tunnel>,
    /// 0.9.8: the names of signin.rs `rescue` this player needs through the relay (`note_rescue`).
    rescue: Vec<String>,
    /// 0.9.8: FiveM has shown «Error updating FiveM» while this launcher runs (`watch_trap`): `rescue` is needed whatever
    /// the check says.
    update_failed: bool,
    /// 0.5.7: the elevated copy that stays and takes the block out itself (hosts.rs). None: there is none (the block was
    /// taken over after a crash, or the prompt was confirmed by another Windows account).
    helper: Option<hosts::Helper>,
}

fn signin_run() -> &'static std::sync::Mutex<SigninRun> {
    static RUN: OnceLock<std::sync::Mutex<SigninRun>> = OnceLock::new();
    RUN.get_or_init(|| std::sync::Mutex::new(SigninRun::default()))
}

fn signin_lock() -> std::sync::MutexGuard<'static, SigninRun> {
    signin_run().lock().unwrap_or_else(|e| e.into_inner())
}

/// The elevated copy (`--coldz-hosts <file> [--coldz-watch <pid> <created> <name>]`, main.rs): writes the block; with
/// `--coldz-watch` stays and takes it out again when the launcher is gone (hosts.rs).
/// 0.9.9: `--coldz-watch … --coldz-install` (helper.rs): once the block is in, the same copy gives the permission for good.
pub fn hosts_main(args: &[String]) -> i32 {
    #[cfg(windows)]
    helper::harden_dlls();
    let Some(file) = args.first() else { return 2 };
    match args.get(1).map(String::as_str) {
        None => hosts::apply(file),
        Some("--coldz-watch") => match hosts::Watch::parse(&args[2..]) {
            #[cfg(windows)]
            Some(w) if args.len() == 6 && args[5] == "--coldz-install" => hosts::win::guard_then(&hosts::path(), file, &w, |launcher| {
                let _ = helper::install_for(launcher);
            }),
            Some(w) if args.len() == 5 => hosts::guard(file, &w),
            _ => 2,
        },
        Some(_) => 2,
    }
}

/// 0.9.9: `--coldz-task <six words>`: what the scheduled task runs (helper.rs, elevated, no prompt).
pub fn task_main(args: &[String]) -> i32 {
    #[cfg(windows)]
    return helper::task_main(args);
    #[cfg(not(windows))]
    {
        let _ = args;
        2
    }
}

/// 0.9.9: `--coldz-uninstall` (elevated, helper.rs): the block, the task and the helper's folder out.
pub fn uninstall_main() -> i32 {
    #[cfg(windows)]
    return helper::uninstall_main();
    #[cfg(not(windows))]
    4
}

/// 0.9.9: `--coldz-helper-remove` (the uninstaller's hook, src-tauri/windows/hooks.nsh): one Windows prompt when there is a
/// permission to take back; always 0.
pub fn helper_remove_main() -> i32 {
    #[cfg(windows)]
    return helper::remove_main();
    #[cfg(not(windows))]
    0
}

/// 0.6.0: the elevated copy for «Помощь со связью» (`--coldz-net <dir> --coldz-watch ...`, main.rs, zapret.rs).
pub fn net_main(args: &[String]) -> i32 {
    zapret::net_main(args)
}

/// Runs the futures at once, answers in order (no extra crate for one join).
async fn join_all<F: std::future::Future>(futs: Vec<F>) -> Vec<F::Output> {
    let mut pending: Vec<Option<std::pin::Pin<Box<F>>>> = futs.into_iter().map(|f| Some(Box::pin(f))).collect();
    let mut results: Vec<Option<F::Output>> = (0..pending.len()).map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut all_done = true;
        for (i, slot) in pending.iter_mut().enumerate() {
            if let Some(f) = slot {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => {
                        results[i] = Some(v);
                        *slot = None;
                    }
                    std::task::Poll::Pending => all_done = false,
                }
            }
        }
        if all_done {
            std::task::Poll::Ready(())
        } else {
            std::task::Poll::Pending
        }
    })
    .await;
    results.into_iter().flatten().collect()
}

fn check_host(setup: &signin::Setup) -> Option<String> {
    reqwest::Url::parse(setup.groups.first()?.check.first()?).ok()?.host_str().map(str::to_string)
}

/// The addresses to ask, with the number of their group: all of them, or (the route is on) those whose host it carries; a
/// group the route does not carry at all is asked as it is.
fn checks_to_ask<'a>(setup: &'a signin::Setup, carried: Option<&[String]>) -> Vec<(usize, &'a String)> {
    let mut out = Vec::new();
    for (i, g) in setup.groups.iter().enumerate() {
        let host_of = |url: &str| reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string));
        let ours: Vec<&String> = match carried {
            Some(hosts) => g.check.iter().filter(|c| host_of(c).is_some_and(|h| hosts.contains(&h))).collect(),
            None => Vec::new(),
        };
        let list: Vec<&String> = if ours.is_empty() { g.check.iter().collect() } else { ours };
        out.extend(list.into_iter().map(|c| (i, c)));
    }
    out
}

/// For the window and the connection check: the sign-in hosts straight (through the route when it is on) and the
/// first tunnel that answers. None: no groups set up.
async fn signin_check() -> Option<netcheck::SigninReport> {
    notice_lost_block();
    signin_check_of(&effective_signin()).await
}

/// 0.5.7: the route is on, but the block is no longer in the hosts file (an antivirus put the file back): it is off then, and
/// the elevated copy has nothing to guard.
fn notice_lost_block() {
    if !signin_lock().active || hosts::installed().is_some() {
        return;
    }
    let helper = signin_lock().helper.take();
    stop_forwarder();
    signin_lock().active = false;
    if let Some(h) = helper {
        h.stop(Duration::ZERO);
    }
}

async fn signin_check_of(setup: &signin::Setup) -> Option<netcheck::SigninReport> {
    let probe_host = check_host(setup)?;
    // 0.5.7: every address of every group at once (it was only the first of each). While the route is on, only the addresses
    // it carries: the others say nothing about it (a block left by an older launcher may carry fewer).
    let carried: Option<Vec<String>> = {
        let run = signin_lock();
        if run.active { run.forward.as_ref().map(|f| f.hosts.clone()) } else { None }
    };
    let asked: Vec<(usize, &String)> = checks_to_ask(setup, carried.as_deref());
    let groups = async {
        let futs: Vec<_> = asked.iter().map(|(_, url)| netcheck::probe_url(url)).collect();
        let answers = join_all(futs).await;
        let mut of: Vec<Vec<netcheck::Probe>> = vec![Vec::new(); setup.groups.len()];
        for ((i, _), p) in asked.iter().zip(answers) {
            of[*i].push(p);
        }
        setup.groups.iter().zip(of).filter_map(|(g, checks)| netcheck::GroupProbe::of(&g.id, checks)).collect::<Vec<_>>()
    };
    let tunnels = async {
        if setup.tunnels.is_empty() {
            return (None, None, Vec::new());
        }
        // 0.5.0: every relay traced (tunnel.rs `probe_traced`): number, why it stopped, bytes, its own time
        let futs: Vec<_> = setup.tunnels.iter().map(|t| tunnel::probe_traced(t, &probe_host, tunnel::PROBE_TIMEOUT)).collect();
        let traces = join_all(futs).await;
        let all: Vec<netcheck::TunnelProbe> = traces
            .iter()
            .enumerate()
            .map(|(i, tr)| {
                let ok = matches!(tr.answer(), Ok(a) if a.ok());
                netcheck::TunnelProbe {
                    index: i + 1,
                    address: setup.tunnels[i].address.clone(),
                    ok,
                    status: tr.status,
                    bytes: tr.bytes,
                    // the host answered but the volume did not come: the tunnel is «frozen»
                    problem: if ok { None } else { Some(tr.stop.unwrap_or("slow")) },
                    ms: tr.ms,
                }
            })
            .collect();
        // the first tunnel that carries data wins; else the one that came furthest, for the window
        if let Some(i) = all.iter().position(|p| p.ok) {
            return (Some(setup.tunnels[i].clone()), Some(all[i].clone()), all);
        }
        let closest = all.iter().max_by_key(|p| (p.status.is_some(), p.bytes)).cloned();
        (None, closest, all)
    };
    let (groups, tunnel) = tokio::join!(groups, tunnels);
    let active = { signin_lock().active };
    let failed: Vec<String> = groups.iter().filter(|g| !g.ok).map(|g| g.id.clone()).collect();
    let (tunnel_ok, tunnel, all_tunnels) = tunnel;
    let route_stats = route_stats_line();
    {
        let mut run = signin_lock();
        // 0.5.7: the route is on and the sign-in does not answer through it, but a relay carries data: use that one
        if let (true, Some(f), Some(t)) = (active && !failed.is_empty(), run.forward.as_ref(), tunnel_ok.as_ref()) {
            f.prefer(&t.address);
        }
        run.tunnel_ok = tunnel_ok;
    }
    Some(netcheck::SigninReport {
        blocked: !failed.is_empty() && !active,
        groups,
        tunnel,
        tunnels: all_tunnels,
        route_stats,
        active,
        rescue: Vec::new(), // `note_rescue`, once the services are known
    })
}

/// The names the route carries now (empty: it is off).
fn carried_names() -> Vec<String> {
    let run = signin_lock();
    if run.active { run.forward.as_ref().map(|f| f.hosts.clone()).unwrap_or_default() } else { Vec::new() }
}

/// 0.9.8: after a check: which names of signin.rs `rescue` this player needs through the relay. Kept for `route_names`; the
/// report tells `netcheck::plan` when the route has to be turned on (or on again) for them.
fn note_rescue(report: &mut netcheck::Report, setup: &signin::Setup) {
    let carried = carried_names();
    // a VPN or proxy on the PC: the results are not believed, nothing new is taken in
    let mut cut = if report.proxy { Vec::new() } else { netcheck::cut_hosts(&report.services) };
    if signin_lock().update_failed {
        cut.extend(report.services.iter().filter(|p| p.id == "update").map(|p| p.host.clone()));
    }
    let names = signin::rescued_names(setup, &cut, &carried);
    if let Some(s) = report.signin.as_mut() {
        s.rescue = netcheck::rescue_needed(&report.services, &names, &carried);
    }
    signin_lock().rescue = names;
}

/// What the hosts file points at the launcher: the names of every group (signin.rs `all_hosts`) and, 0.9.8, those of
/// `rescue` this player needs.
fn route_names(setup: &signin::Setup) -> Vec<String> {
    let mut names = signin::all_hosts(setup);
    let may = signin::rescue_hosts(setup);
    names.extend(signin_lock().rescue.iter().filter(|h| may.contains(h)).cloned());
    names
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct SigninStatus {
    active: bool,
    /// Where the hosts point while the route is on.
    ip: Option<String>,
    hosts: usize,
    tunnel: Option<String>,
    /// 0.5.7: turning it off (and closing the launcher) asks Windows nothing: the elevated copy is there.
    quiet_off: bool,
}

fn signin_status_now() -> SigninStatus {
    let run = signin_lock();
    SigninStatus {
        active: run.active,
        ip: run.ip.map(|ip| ip.to_string()),
        hosts: run.forward.as_ref().map(|f| f.hosts.len()).unwrap_or(0),
        tunnel: run.forward.as_ref().map(|f| f.address().to_string()),
        quiet_off: run.helper.as_ref().is_some_and(|h| h.alive()),
    }
}

#[tauri::command]
fn signin_status() -> SigninStatus {
    signin_status_now()
}

/// 0.9.9: the relays of `signin.tunnels` other than `current`, in the order after it (then from the start): the ones to try
/// next when the sign-in did not go through `current`.
fn relays_after(tunnels: &[signin::Tunnel], current: &str) -> Vec<signin::Tunnel> {
    let at = tunnels.iter().position(|t| t.address == current).map_or(0, |i| i + 1);
    tunnels[at.min(tunnels.len())..].iter().chain(tunnels[..at.min(tunnels.len())].iter()).filter(|t| t.address != current).cloned().collect()
}

/// 0.9.9: right before the automatic «Играть» after FiveM's failed sign-in (app.js `onFivemSigninFail`), attempt `attempt`
/// of `max`: a line in net-check.log and fivem-search.log, and, while the route is on, the next relay of `signin.tunnels`
/// that carries data takes over (the manifest through it, as the check asks; tunnel.rs `Forward::prefer`, the same switch
/// `signin_check` makes; the hosts file stays as it is, no Windows prompt). None: the route is off («Играть» turns it on);
/// else the relay in use now (the same one when no other answers).
#[tauri::command]
async fn signin_retry(app: AppHandle, attempt: u32, max: u32) -> Option<String> {
    if sandbox::on() {
        return None;
    }
    let (via, forward) = {
        let run = signin_lock();
        (run.active, run.forward.clone())
    };
    let mut lines = Vec::new();
    let relay = match (via, forward) {
        (true, Some(f)) => {
            let before = f.address().to_string();
            let setup = effective_signin();
            let others = relays_after(&setup.tunnels, &before);
            let next = match check_host(&setup) {
                Some(host) if !others.is_empty() => {
                    let answers = join_all(others.iter().map(|t| tunnel::probe_full(t, &host)).collect()).await;
                    others.iter().zip(answers).find(|(_, a)| matches!(a, Ok(x) if x.ok())).map(|(t, _)| t.clone())
                }
                _ => None,
            };
            if let Some(t) = &next {
                f.prefer(&t.address);
                signin_lock().tunnel_ok = Some(t.clone());
            }
            let now = f.address().to_string();
            lines.push(if now != before {
                format!("релей: {before} → {now}")
            } else if others.is_empty() {
                format!("релей: {now} (другого в списке нет)")
            } else {
                format!("релей: {now} (другие не отвечают)")
            });
            lines.extend(route_stats_line());
            Some(now)
        }
        _ => {
            lines.push("«Играть» включит вход через сервер COLDZ".to_string());
            None
        }
    };
    let title = format!(
        "FiveM не смог войти: автоповтор {attempt} из {max}, вход через сервер COLDZ {}",
        if via { "был включён" } else { "был выключен" }
    );
    for log in [search_log_path(&app), net_log_path(&app)].into_iter().flatten() {
        fivem::write_log(&log, &title, &lines);
    }
    relay
}

/// 0.9.7 (15.12.2026): the names in the hosts file are not the names of news.json any more. The list was changed while the
/// route was on (15.12: cnl.cfx-services.net taken out of it; a launcher that stays open kept sending it through the relay
/// until it was closed). `on` — the names the route carries now, `want` — the names in use (`effective_signin`).
fn hosts_differ(on: &[String], want: &[String]) -> bool {
    fn sorted(v: &[String]) -> Vec<&str> {
        let mut v: Vec<&str> = v.iter().map(|h| h.as_str()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    sorted(on) != sorted(want)
}

/// The route is on with another list of names than the one in use now: «Играть» turns it off and on again (app.js `play`).
#[tauri::command]
fn signin_stale() -> bool {
    let on: Option<Vec<String>> = {
        let run = signin_lock();
        if run.active { run.forward.as_ref().map(|f| f.hosts.clone()) } else { None }
    };
    on.is_some_and(|on| hosts_differ(&on, &route_names(&effective_signin())))
}

/// Starts (or restarts) the local forwarder for `hosts` through `tunnel` (the other relays of `setup` stand by). Returns the
/// loopback address it listens on.
fn start_forwarder(setup: &signin::Setup, tunnel: signin::Tunnel, hosts: Vec<String>) -> Result<std::net::IpAddr, String> {
    let mut tunnels = vec![tunnel];
    tunnels.extend(setup.tunnels.iter().filter(|t| **t != tunnels[0]).cloned().collect::<Vec<_>>());
    let mut run = signin_lock();
    if let Some(t) = run.task.take() {
        t.abort();
    }
    run.forward = None;
    let (std_listener, ip) = tunnel::bind_local().map_err(|_| "port_busy".to_string())?;
    let listener = tokio::net::TcpListener::from_std(std_listener).map_err(|_| "port_busy".to_string())?;
    let forward = std::sync::Arc::new(tunnel::Forward::new(tunnels, hosts));
    run.forward = Some(forward.clone());
    run.ip = Some(ip);
    run.task = Some(tauri::async_runtime::spawn(tunnel::serve(listener, forward)));
    Ok(ip)
}

/// 0.5.0: what the running route carried (tunnel.rs `Stats`), one line for net-check.log. None: the route is off.
fn route_stats_line() -> Option<String> {
    let run = signin_lock();
    run.forward.as_ref().map(|f| f.stats().line(f.address()))
}

fn stop_forwarder() {
    let mut run = signin_lock();
    if let Some(t) = run.task.take() {
        t.abort();
    }
    run.forward = None;
    run.ip = None;
}

/// A folder the launcher may write the block file to (hosts.rs): next to settings.json.
fn signin_work_dir(app: &AppHandle) -> PathBuf {
    config_dir(app).unwrap_or_else(std::env::temp_dir)
}

/// The tunnel to use: the one that answered at the last check, or asked now.
async fn pick_tunnel(setup: &signin::Setup) -> Option<signin::Tunnel> {
    if let Some(t) = signin_lock().tunnel_ok.clone() {
        return Some(t);
    }
    let host = check_host(setup)?;
    let futs: Vec<_> = setup.tunnels.iter().map(|t| tunnel::probe_full(t, &host)).collect();
    let answers = join_all(futs).await;
    let picked = answers.iter().position(|a| matches!(a, Ok(x) if x.ok())).map(|i| setup.tunnels[i].clone());
    signin_lock().tunnel_ok = picked.clone();
    picked
}

/// The launcher's window for the Windows prompt (hosts.rs `start_elevated`): the prompt comes up in front of it.
fn owner_window(app: &AppHandle) -> isize {
    #[cfg(windows)]
    if let Some(h) = app.get_webview_window("main").and_then(|w| w.hwnd().ok()) {
        return h.0 as isize;
    }
    let _ = app;
    0
}

/// 0.9.9: how «Играть» turns the sign-in on here (helper.rs `choose`).
fn helper_way() -> helper::Way {
    if sandbox::on() {
        return helper::Way::Prompt;
    }
    let portable = portable_dir().is_some();
    let split = helper::split_admin();
    let (version, task) = if portable || !split { (None, false) } else { helper::state() };
    helper::choose(version, task, portable, split)
}

/// The news.json the launcher has in its cache (the helper reads it, believes it only with its signature).
fn news_cache_file(app: &AppHandle) -> Option<PathBuf> {
    cache_dir(app).map(|d| d.join("news.json")).filter(|p| p.is_file() && helper::valid_news_path(&p.to_string_lossy()).is_some())
}

/// 0.9.9: the block through the scheduled task (helper.rs). Ok: it is in, with exactly the names and the address the
/// launcher uses (the helper takes them from its own list and the launcher's listener; another list, and it goes out
/// again: the prompt follows).
async fn signin_by_task(app: &AppHandle, setup: &signin::Setup, ip: std::net::IpAddr, hosts: &[String]) -> Result<hosts::Helper, String> {
    #[cfg(windows)]
    {
        let news = news_cache_file(app);
        let rescue = helper::rescue_ids(setup, &signin_lock().rescue);
        let h = tauri::async_runtime::spawn_blocking(move || helper::request_on(news.as_deref(), &rescue))
            .await
            .map_err(|_| "задача".to_string())?
            .map_err(|e| format!("{e:?}"))?;
        match hosts::installed() {
            Some((at, names)) if at == ip.to_string() && !hosts_differ(&names, hosts) => Ok(h),
            other => {
                let _ = tauri::async_runtime::spawn_blocking(move || h.stop(Duration::from_secs(8))).await;
                Err(format!("помощник записал другое: {:?}", other.map(|(a, n)| (a, n.len()))))
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, setup, ip, hosts);
        Err("не Windows".into())
    }
}

/// The line about Windows asking stays on screen at least this long before Windows does.
const PROMPT_NOTICE: Duration = Duration::from_millis(1800);
const CONNECT_NOTICE: Duration = Duration::from_millis(1200);

/// «Играть» when the sign-in hosts do not answer (netcheck.rs `plan` "via"): the forwarder, then the hosts block through one
/// Windows prompt. `signin-step` tells the window where it is: "connect", then "prompt" right before Windows asks.
/// Err: no_setup (no hosts or tunnels in news.json), no_route (no tunnel answers), port_busy (443 is taken on both
/// loopback addresses), cancelled (the player said no to the prompt), failed.
#[tauri::command]
async fn signin_enable(app: AppHandle) -> Result<SigninStatus, String> {
    // 0.8.0: a test run never touches the hosts file
    if sandbox::on() {
        return Err("cancelled".into());
    }
    if signin_lock().active {
        if !signin_stale() {
            return Ok(signin_status_now());
        }
        // 0.9.7: another list of names since it was turned on: the old block out (the elevated copy does it, no prompt),
        // then on again below with the names in use now
        let handle = app.clone();
        let removed = tauri::async_runtime::spawn_blocking(move || release_block(&handle, true))
            .await
            .map_err(|_| "failed".to_string())?;
        match removed {
            Ok(()) => signin_is_off(&app, "резервный маршрут входа: список имён изменился, включается заново"),
            Err(hosts::Refused::Cancelled) => return Err("cancelled".into()),
            Err(hosts::Refused::Failed) => return Err("failed".into()),
        }
    }
    let shown = Instant::now();
    let _ = app.emit("signin-step", "connect");
    let setup = effective_signin();
    if setup.groups.is_empty() || setup.tunnels.is_empty() {
        return Err("no_setup".into());
    }
    let tunnel = pick_tunnel(&setup).await.ok_or_else(|| "no_route".to_string())?;
    // 0.5.7: every group, not only the one that failed (signin.rs `all_hosts`)
    // 0.9.8: and FiveM's update storage when the provider cuts it
    let hosts = route_names(&setup);
    let ip = start_forwarder(&setup, tunnel, hosts.clone())?;
    tokio::time::sleep(CONNECT_NOTICE.saturating_sub(shown.elapsed())).await;
    // 0.9.9 (helper.rs, README 9): the permission given once: the scheduled task writes the block, no Windows prompt. Any
    // error of that way, and the prompt follows as before (and gives the permission again).
    let way = helper_way();
    if way == helper::Way::Task {
        match signin_by_task(&app, &setup, ip, &hosts).await {
            Ok(h) => {
                {
                    let mut run = signin_lock();
                    run.active = true;
                    run.helper = Some(h);
                }
                let _ = update_settings(&app, |s| s.signin_route = "on".into());
                if let Some(log) = net_log_path(&app) {
                    let line = format!("резервный маршрут входа включён без окна Windows (разрешение выдано): {} хостов → {ip}", hosts.len());
                    fivem::write_log(&log, &line, &hosts);
                }
                return Ok(signin_status_now());
            }
            Err(why) => {
                if let Some(log) = net_log_path(&app) {
                    fivem::write_log(&log, &format!("разрешение Windows не сработало ({why}): спросим Windows"), &[]);
                }
            }
        }
    }
    let helper_off = settings_path(&app).map(|p| nick::load(&p).helper_off).unwrap_or(false);
    let install = way == helper::Way::PromptInstall && !helper_off;
    let _ = app.emit("signin-step", if install { "prompt_once" } else { "prompt" });
    tokio::time::sleep(PROMPT_NOTICE).await;
    let block = signin::block(&ip.to_string(), &hosts);
    let work = signin_work_dir(&app);
    let owner = owner_window(&app);
    let written = tauri::async_runtime::spawn_blocking(move || hosts::request_guarded(&block, &work, owner, install))
        .await
        .map_err(|_| "failed".to_string())?;
    match written {
        Ok(helper) => {
            let stays = helper.is_some();
            {
                let mut run = signin_lock();
                run.active = true;
                run.helper = helper;
            }
            let _ = update_settings(&app, |s| s.signin_route = "on".into());
            if let Some(log) = net_log_path(&app) {
                let how = if stays { "уберёт их сам при закрытии" } else { "при закрытии спросит Windows ещё раз" };
                fivem::write_log(&log, &format!("резервный маршрут входа включён: {} хостов → {}; {how}", hosts.len(), ip), &hosts);
            }
            if install {
                // the same copy installs the helper right after the block is in: a few seconds
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    let (version, task) = tauri::async_runtime::spawn_blocking(helper::state).await.unwrap_or((None, false));
                    if let Some(log) = net_log_path(&app) {
                        let line = if task && version.is_some() {
                            format!("разрешение Windows выдано: помощник {} в Program Files, дальше без окна", version.unwrap_or(0))
                        } else {
                            format!("разрешение Windows не выдано (помощник {version:?}, задание {task}): дальше снова окно")
                        };
                        fivem::write_log(&log, &line, &[]);
                    }
                    let _ = app.emit("helper-changed", ());
                });
            }
            Ok(signin_status_now())
        }
        Err(e) => {
            stop_forwarder();
            if let Some(log) = net_log_path(&app) {
                fivem::write_log(&log, &format!("резервный маршрут входа не включён: {e:?}"), &[]);
            }
            Err(if e == hosts::Refused::Cancelled { "cancelled" } else { "failed" }.into())
        }
    }
}

/// Takes the block out of the hosts file: the elevated copy does it without a prompt while it is there; otherwise one more
/// Windows prompt (`ask`; false: leave it). Blocks: call it from a blocking task or at the exit.
fn release_block(app: &AppHandle, ask: bool) -> Result<(), hosts::Refused> {
    let helper = signin_lock().helper.take();
    if let Some(h) = helper {
        if h.stop(Duration::from_secs(12)) && hosts::installed().is_none() {
            return Ok(());
        }
    }
    if hosts::installed().is_none() {
        return Ok(());
    }
    // 0.9.9: the permission given once takes it out without a prompt too
    #[cfg(windows)]
    if helper_way() == helper::Way::Task && helper::request_off().is_ok() {
        return Ok(());
    }
    if !ask {
        return Err(hosts::Refused::Cancelled);
    }
    hosts::request(None, &signin_work_dir(app), owner_window(app))
}

/// The block is out: the forwarder stops, the settings and the log know.
fn signin_is_off(app: &AppHandle, why: &str) {
    let stats = route_stats_line();
    stop_forwarder();
    signin_lock().active = false;
    let _ = update_settings(app, |s| s.signin_route = "off".into());
    if let Some(log) = net_log_path(app) {
        fivem::write_log(&log, why, &stats.into_iter().collect::<Vec<_>>());
    }
}

/// «Выключить» in the connection card. The player says no to the prompt (when there is one): the block stays and so does the
/// forwarder (Err("cancelled")).
#[tauri::command]
async fn signin_disable(app: AppHandle) -> Result<SigninStatus, String> {
    if sandbox::on() {
        return Err("cancelled".into());
    }
    let handle = app.clone();
    let removed = tauri::async_runtime::spawn_blocking(move || release_block(&handle, true))
        .await
        .map_err(|_| "failed".to_string())?;
    match removed {
        Ok(()) => {
            signin_is_off(&app, "резервный маршрут входа выключен");
            Ok(signin_status_now())
        }
        Err(hosts::Refused::Cancelled) => Err("cancelled".into()),
        Err(hosts::Refused::Failed) => Err("failed".into()),
    }
}

/// 0.9.2: «Всегда входить через сервер COLDZ» in «Настройки». Only saved here: the window turns the route on (`signin_enable`,
/// one Windows prompt) or off (`signin_disable`) right after, and «Играть» turns it on while the box is ticked.
/// 0.9.9: only the player's click comes here: it is his choice from now on (`signin_chosen`), the launcher's own rules
/// (signinauto.rs) do not count any more, also when he unticks it.
#[tauri::command]
fn set_signin_always(app: AppHandle, on: bool) -> Prefs {
    let (saved, _) = update_settings(&app, |s| {
        s.signin_always = on;
        s.signin_chosen = true;
    });
    if let Some(log) = net_log_path(&app) {
        let what = if on { "включено" } else { "выключено" };
        fivem::write_log(&log, &format!("«Всегда входить через сервер COLDZ» {what} в настройках (выбор игрока)"), &[]);
    }
    prefs_of(&saved)
}

/// 0.9.9: «Разрешение Windows» in «Настройки» → «Связь» (helper.rs). `granted`: the helper and the task of this user are
/// there; `can`: this launcher may get one (not portable, an administrator without the rights).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct HelperInfo {
    granted: bool,
    can: bool,
    /// The player took it back («Разрешить» gives the next prompt the job again).
    off: bool,
}

#[tauri::command]
async fn helper_info(app: AppHandle) -> HelperInfo {
    let none = HelperInfo { granted: false, can: false, off: false };
    if sandbox::on() {
        return none;
    }
    let off = settings_path(&app).map(|p| nick::load(&p).helper_off).unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let portable = portable_dir().is_some();
        let (version, task) = if portable { (None, false) } else { helper::state() };
        HelperInfo { granted: version.is_some() && task, can: !portable && helper::split_admin(), off }
    })
    .await
    .unwrap_or(none)
}

/// «Разрешить» after «Убрать»: the next Windows prompt gives the permission again.
#[tauri::command]
async fn helper_allow(app: AppHandle) -> HelperInfo {
    let _ = update_settings(&app, |s| s.helper_off = false);
    if let Some(log) = net_log_path(&app) {
        fivem::write_log(&log, "разрешение Windows снова можно выдать (выбор игрока)", &[]);
    }
    helper_info(app).await
}

/// «Убрать»: one Windows prompt takes the block, the task and the helper's folder out (helper.rs `remove`). The route goes
/// off with it. Err: cancelled («Нет»), failed.
#[tauri::command]
async fn helper_remove(app: AppHandle) -> Result<HelperInfo, String> {
    if sandbox::on() {
        return Err("cancelled".into());
    }
    let owner = owner_window(&app);
    #[cfg(windows)]
    let removed = {
        // the helper of the task stops first (no prompt); then the one prompt takes the rest
        let handle = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || release_block(&handle, false)).await;
        tauri::async_runtime::spawn_blocking(move || helper::remove(owner)).await.map_err(|_| "failed".to_string())?
    };
    #[cfg(not(windows))]
    let removed: Result<(), hosts::Refused> = {
        let _ = owner;
        Err(hosts::Refused::Failed)
    };
    let active = { signin_lock().active };
    if active && hosts::installed().is_none() {
        signin_is_off(&app, "резервный маршрут входа выключен: разрешение Windows убрано");
    }
    if let Some(log) = net_log_path(&app) {
        fivem::write_log(&log, &format!("разрешение Windows убрать: {removed:?}"), &[]);
    }
    match removed {
        Ok(()) => {
            let _ = update_settings(&app, |s| s.helper_off = true);
            Ok(helper_info(app).await)
        }
        Err(hosts::Refused::Cancelled) => Err("cancelled".into()),
        Err(hosts::Refused::Failed) => Err("failed".into()),
    }
}

/// At the launcher's exit, on the main thread: the block must not outlive the forwarder.
fn signin_cleanup(app: &AppHandle) {
    if sandbox::on() {
        return;
    }
    let active = { signin_lock().active };
    if !active && hosts::installed().is_none() {
        return;
    }
    if release_block(app, true).is_ok() {
        signin_is_off(app, "резервный маршрут входа выключен при выходе");
    }
}

/// Before an update is installed: the elevated copy runs from the same exe and would keep the installer from replacing it.
fn signin_before_update(app: &AppHandle) {
    netfix_stop_now(app, "помощь со связью выключена перед обновлением");
    let has_helper = { signin_lock().helper.is_some() };
    if has_helper && release_block(app, false).is_ok() {
        signin_is_off(app, "резервный маршрут входа выключен перед обновлением");
    }
}

/// At the launcher's start: a block left in the hosts file (a power cut, or the elevated copy was killed) with
/// the route "on" in settings.json is taken over without a prompt when the forwarder can listen on the same
/// address and a tunnel answers; otherwise the block is removed (one prompt, the window says why first), so the sign-in
/// hosts never point at a port nobody listens on.
async fn signin_resume(app: AppHandle) {
    // 0.8.0: a test run leaves the hosts file to the real launcher
    if sandbox::on() {
        return;
    }
    // 0.5.7: after a crash the elevated copy of the last run may be just taking the block out
    if hosts::installed().is_some() {
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    let wanted_on = settings_path(&app).map(|p| nick::load(&p).signin_route == "on").unwrap_or(false);
    let Some((ip, hosts)) = hosts::installed() else {
        if wanted_on {
            let _ = update_settings(&app, |s| s.signin_route = "off".into());
        }
        return;
    };
    let setup = effective_signin();
    let same_ip = ip.parse::<std::net::IpAddr>().ok();
    // 0.9.7: a block with another list of names (left by an older list of news.json) is not taken over: it is removed
    // below and «Играть» writes the names in use now
    // 0.9.8: the names of `rescue` in the block stay: this player needed them
    signin_lock().rescue = signin::rescued_names(&setup, &[], &hosts);
    let same_names = !hosts_differ(&hosts, &route_names(&setup));
    if wanted_on && !hosts.is_empty() && same_names {
        if let Some(t) = pick_tunnel(&setup).await {
            // the forwarder takes the first free loopback address; it must be the one the block names
            if let Ok(bound) = start_forwarder(&setup, t, hosts.clone()) {
                if Some(bound) == same_ip {
                    signin_lock().active = true;
                    if let Some(log) = net_log_path(&app) {
                        fivem::write_log(
                            &log,
                            &format!("резервный маршрут входа продолжен после перезапуска: {} хостов → {}", hosts.len(), bound),
                            &[],
                        );
                    }
                    return;
                }
                stop_forwarder();
            }
        }
    }
    // 0.9.9: the permission given once: out without a prompt
    #[cfg(windows)]
    {
        let quiet = tauri::async_runtime::spawn_blocking(|| helper_way() == helper::Way::Task && helper::request_off().is_ok()).await;
        if matches!(quiet, Ok(true)) {
            let _ = update_settings(&app, |s| s.signin_route = "off".into());
            if let Some(log) = net_log_path(&app) {
                fivem::write_log(&log, "резервный маршрут входа: старые строки hosts убраны при запуске (без окна Windows)", &[]);
            }
            return;
        }
    }
    // 0.5.7: the window (it needs a moment to come up) says what Windows is about to ask
    tokio::time::sleep(Duration::from_secs(3)).await;
    let _ = app.emit("signin-step", "cleanup");
    tokio::time::sleep(PROMPT_NOTICE + CONNECT_NOTICE).await;
    let work = signin_work_dir(&app);
    let owner = owner_window(&app);
    let removed = tauri::async_runtime::spawn_blocking(move || hosts::request(None, &work, owner)).await;
    let _ = app.emit("signin-step", "done");
    if matches!(removed, Ok(Ok(()))) {
        let _ = update_settings(&app, |s| s.signin_route = "off".into());
        if let Some(log) = net_log_path(&app) {
            fivem::write_log(&log, "резервный маршрут входа: старые строки hosts убраны при запуске", &[]);
        }
    }
}


// ---------------------------------------------------------------- «Помощь со связью» (0.6.0, zapret.rs)

#[derive(Default)]
struct NetRun {
    /// The elevated copy that runs winws and stops it when the launcher goes.
    helper: Option<hosts::Helper>,
    /// winws was already running when we looked (the player's own): nothing of ours to stop.
    external: bool,
}

fn net_run() -> std::sync::MutexGuard<'static, NetRun> {
    static RUN: OnceLock<std::sync::Mutex<NetRun>> = OnceLock::new();
    RUN.get_or_init(|| std::sync::Mutex::new(NetRun::default())).lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct NetfixStatus {
    /// The player turned it on in «Настройки»: «Играть» starts it.
    enabled: bool,
    /// Running now (ours, or the player's own winws).
    active: bool,
    external: bool,
    /// The files are downloaded already (no download before the next start).
    ready: bool,
}

fn netfix_dir(app: &AppHandle) -> PathBuf {
    config_dir(app).unwrap_or_else(std::env::temp_dir).join("net").join(zapret::VERSION)
}

fn netfix_status_now(app: &AppHandle) -> NetfixStatus {
    let enabled = settings_path(app).map(|p| nick::load(&p).netfix).unwrap_or(false);
    let mut run = net_run();
    if run.helper.as_ref().is_some_and(|h| !h.alive()) {
        // winws ended by itself (or was closed): the copy is gone, nothing runs
        run.helper = None;
    }
    if run.external && !zapret::winws_running() {
        run.external = false;
    }
    NetfixStatus {
        enabled,
        active: run.helper.is_some() || run.external,
        external: run.external,
        ready: zapret::ready(&netfix_dir(app)),
    }
}

#[tauri::command]
fn netfix_status(app: AppHandle) -> NetfixStatus {
    netfix_status_now(&app)
}

/// The checkbox in «Настройки». Off: whatever runs of ours stops at once (no prompt: the copy is there).
#[tauri::command]
fn netfix_set(app: AppHandle, on: bool) -> NetfixStatus {
    let _ = update_settings(&app, |s| s.netfix = on);
    if !on {
        netfix_stop_now(&app, "помощь со связью выключена в настройках");
    }
    netfix_status_now(&app)
}

#[tauri::command]
fn netfix_stop(app: AppHandle) -> NetfixStatus {
    netfix_stop_now(&app, "помощь со связью выключена");
    netfix_status_now(&app)
}

fn netfix_stop_now(app: &AppHandle, why: &str) {
    let helper = net_run().helper.take();
    if let Some(h) = helper {
        let ok = h.stop(Duration::from_secs(8));
        if let Some(log) = net_log_path(app) {
            fivem::write_log(&log, why, &[if ok { "winws остановлен".into() } else { "копия не ответила вовремя".into() }]);
        }
    }
}

/// IP addresses winws must never touch: the COLDZ server, the reserve servers, the relays.
async fn coldz_ips() -> Vec<std::net::IpAddr> {
    let mut hostports: Vec<String> = Vec::new();
    if let Some(a) = primary_address() {
        if let Target::Direct { host, port } = parse_address(&a) {
            hostports.push(format!("{host}:{port}"));
        }
    }
    hostports.extend(effective_relays());
    hostports.extend(effective_signin().tunnels.iter().map(|t| t.address.clone()));
    let mut ips: Vec<std::net::IpAddr> = Vec::new();
    for hp in hostports {
        let found = tokio::time::timeout(Duration::from_secs(3), tokio::net::lookup_host(hp)).await;
        if let Ok(Ok(addrs)) = found {
            for a in addrs {
                if !ips.contains(&a.ip()) {
                    ips.push(a.ip());
                }
            }
        }
    }
    ips
}

/// «Играть» with «Помощь со связью» on: downloads the files once (event `netfix-step` "download"), then one Windows prompt
/// ("prompt") and winws runs until the launcher closes. Ok also when winws already runs (the player's own). Err: "network" |
/// "bad" | "disk" (download), "cancelled" (no on the prompt), "driver" (winws ended at once: an antivirus or a policy stopped
/// the driver), "failed".
/// 0.7.3: what would be unloaded before the help starts (conflicts.rs): VPN and other such programs, for the warning card.
/// Empty while the help runs.
#[tauri::command]
fn netfix_conflicts(app: AppHandle) -> Vec<conflicts::Found> {
    if netfix_status_now(&app).active && !net_run().external {
        return Vec::new();
    }
    conflicts::for_window(&conflicts::find())
}

#[tauri::command]
async fn netfix_start(app: AppHandle, stop_others: Option<bool>) -> Result<NetfixStatus, String> {
    // 0.8.0: a test run starts nothing (winws, services)
    if sandbox::on() {
        return Err("cancelled".into());
    }
    let stop_others = stop_others.unwrap_or(false);
    if netfix_status_now(&app).active && !(stop_others && net_run().external) {
        return Ok(netfix_status_now(&app));
    }
    let log = net_log_path(&app);
    let say = |title: &str, lines: &[String]| {
        if let Some(l) = log.as_ref() {
            fivem::write_log(l, title, lines);
        }
    };
    if zapret::winws_running() && !stop_others {
        net_run().external = true;
        say("помощь со связью: winws уже работает (свой у игрока), второй не запускаем", &[]);
        return Ok(netfix_status_now(&app));
    }
    let dir = netfix_dir(&app);
    let have = zapret::ready(&dir);
    if !have {
        let _ = app.emit("netfix-step", "download");
    }
    let started = Instant::now();
    let fetched: Result<Option<Vec<u8>>, zapret::PrepareError> =
        if have { Ok(None) } else { zapret::download(&download_client(), zapret::ZIP_URL).await.map(Some) };
    let prepared = match fetched {
        Ok(bytes) => {
            let d = dir.clone();
            tauri::async_runtime::spawn_blocking(move || {
                zapret::prepare_with(&d, || bytes.ok_or(zapret::PrepareError::Bad), zapret::ZIP_SHA256, zapret::BINS)
            })
            .await
            .unwrap_or(Err(zapret::PrepareError::Disk))
        }
        Err(e) => Err(e),
    };
    match prepared {
        Ok(true) => say(
            &format!("помощь со связью: файлы {} скачаны и проверены", zapret::VERSION),
            &[format!("{:.1} с", started.elapsed().as_secs_f64())],
        ),
        Ok(false) => {}
        Err(e) => {
            say("помощь со связью: файлы не готовы", &[format!("{} ← {}", e.key(), zapret::ZIP_URL)]);
            return Err(e.key().into());
        }
    }
    let extra = remote_netfix_hosts().read().map(|g| g.clone()).unwrap_or_default();
    let ips = coldz_ips().await;
    if let Err(e) = zapret::write_lists(&dir, &extra, &ips) {
        say("помощь со связью: списки не записались", &[e.key().into()]);
        return Err(e.key().into());
    }
    let _ = app.emit("netfix-step", "prompt");
    tokio::time::sleep(PROMPT_NOTICE).await;
    let owner = owner_window(&app);
    let src = dir.clone();
    let unload: Vec<String> = if stop_others { conflicts::find().iter().map(|f| f.name.clone()).collect() } else { Vec::new() };
    let asked = tauri::async_runtime::spawn_blocking(move || zapret::request(&src, owner, stop_others))
        .await
        .map_err(|_| "failed".to_string())?;
    let _ = app.emit("netfix-step", "done");
    match asked {
        Ok(helper) => {
            {
                let mut run = net_run();
                run.helper = helper;
                run.external = false;
            }
            let mut lines = vec![format!("не трогает: {}", ips.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "))];
            if !unload.is_empty() {
                lines.push(format!("выгружено по согласию игрока: {}", unload.join(", ")));
            }
            lines.extend(zapret::log_tail(6));
            say("помощь со связью включена: winws работает, пока открыт лаунчер", &lines);
            Ok(netfix_status_now(&app))
        }
        Err(hosts::Refused::Cancelled) => {
            say("помощь со связью: на запрос Windows ответили «Нет»", &[]);
            Err("cancelled".into())
        }
        Err(hosts::Refused::Failed) => {
            let c = zapret::last_code() as i32;
            let mut lines = vec![format!("код повышенной копии {c}")];
            lines.extend(zapret::log_tail(12));
            say("помощь со связью не включилась", &lines);
            if c == zapret::code::ALREADY {
                net_run().external = true;
                return Ok(netfix_status_now(&app));
            }
            Err(if c == zapret::code::WINWS_DIED { "driver" } else { "failed" }.into())
        }
    }
}

/// «Удалить FiveM начисто» in «Настройки» (reset.rs). Writes what went where into fivem-search.log.
#[tauri::command]
async fn fivem_reset(app: AppHandle, entitlements: bool) -> reset::Outcome {
    if sandbox::on() {
        return reset::Outcome::default();
    }
    let out = tauri::async_runtime::spawn_blocking(move || reset::run(entitlements)).await.unwrap_or_default();
    if let Ok(mut g) = last_launch().lock() {
        *g = None;
    }
    if let Some(log) = search_log_path(&app) {
        let mut lines: Vec<String> = out.removed.iter().map(|p| format!("удалено: {p}")).collect();
        lines.extend(out.failed.iter().map(|p| format!("не удалось: {p}")));
        if out.still_running > 0 {
            lines.push(format!("FiveM не закрылся ({} процессов): ничего не удалено", out.still_running));
        }
        let title = if entitlements { "«Удалить FiveM начисто» (с лицензией Rockstar)" } else { "«Удалить FiveM начисто»" };
        fivem::write_log(&log, title, &lines);
    }
    out
}

#[tauri::command]
async fn server_status() -> Status {
    // 0.3.5: through the chosen route (a reserve route answers the same /dynamic.json), so the status and the ping are
    // what the player really gets
    let Some(address) = route_address() else {
        return Status { max_players: config().max_players, ..Default::default() };
    };
    let target = parse_address(&address);
    let mut status = match &target {
        Target::Direct { host, port } => status_direct(host, *port).await,
        Target::JoinCode(code) => status_join_code(code).await,
    };
    status.address = display_address(&target);
    status.route = valid_route().map(|r| r.kind);
    status
}

// ---------------------------------------------------------------- nickname

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    config_dir(app).map(|d| d.join("settings.json"))
}

/// Changes settings.json: one read-modify-write at a time (0.3.5: the connection check remembers the route while
/// «Играть» saves the nick). Returns the saved settings and how the write went.
fn update_settings(app: &AppHandle, change: impl FnOnce(&mut nick::Settings)) -> (nick::Settings, std::io::Result<()>) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = settings_path(app);
    let mut saved = path.as_deref().map(nick::load).unwrap_or_default();
    change(&mut saved);
    let written = path.as_deref().map_or(Ok(()), |p| nick::save(p, &saved));
    (saved, written)
}

/// The nick saved last time ("" = FiveM name).
#[tauri::command]
fn get_nick(app: AppHandle) -> String {
    settings_path(&app).map(|p| nick::load(&p).nick).unwrap_or_default()
}

/// Where the server takes the nick: the game address, or for a `cfx.re/join/` code its first real endpoint.
async fn nick_endpoint(target: &Target) -> Option<String> {
    match target {
        Target::Direct { host, port } => Some(nick::endpoint(host, *port)),
        Target::JoinCode(code) => {
            let url = format!("https://servers-frontend.fivem.net/api/servers/single/{code}");
            let v = get_json(&url).await?;
            match parse_address(v.pointer("/Data/connectEndPoints/0")?.as_str()?) {
                Target::Direct { host, port } => Some(nick::endpoint(&host, port)),
                Target::JoinCode(_) => None,
            }
        }
    }
}

/// "Play", step 1: remember the nick and tell the server (nick.rs). Err("chars" | "long") — the nick breaks the
/// rules, nothing is sent. The UI starts FiveM unless the server rejected the nick.
#[tauri::command]
async fn send_nick(app: AppHandle, nick: String) -> Result<nick::NickResult, String> {
    let wanted = nick::check(&nick).map_err(str::to_string)?;
    // 0.8.0: a test run does not tell the server anything
    if sandbox::on() {
        return Ok(nick::NickResult::unreachable(&wanted));
    }
    let (saved, _) = update_settings(&app, |s| {
        if s.launcher_id.is_empty() {
            s.launcher_id = nick::new_launcher_id();
        }
        s.nick = wanted.clone();
    });
    // 0.3.5: the same route FiveM will use (choose_route runs before the nick)
    let Some(address) = route_address() else {
        return Ok(nick::NickResult::unreachable(&wanted));
    };
    let Some(url) = nick_endpoint(&parse_address(&address)).await else {
        return Ok(nick::NickResult::unreachable(&wanted));
    };
    let res = post_nick(&url, &wanted, &saved.launcher_id).await;
    // 0.9.0 (anticheat.rs): the server answered: the launcher's session with it right now, before FiveM connects
    if res.status != "unreachable" {
        if let Some(base) = anticheat_base_of(&url) {
            anticheat::played(&http(), &base, &saved.launcher_id).await;
        }
    }
    Ok(res)
}

/// 0.9.0 (anticheat.rs): the anticheat reports go where the nick goes: `http://<host>:<port>/z_anticheat`.
fn anticheat_base_of(nick_url: &str) -> Option<String> {
    nick_url.strip_suffix(nick::ENDPOINT_PATH).map(|b| format!("{b}{}", anticheat::PATH))
}

/// The same for the route in use now (the supervisor asks before a new session).
async fn anticheat_base() -> Option<String> {
    let address = route_address()?;
    anticheat_base_of(&nick_endpoint(&parse_address(&address)).await?)
}

/// 0.9.0 (launchapi.rs): `http://<host>:<port><path>` of the server in use (the chosen route), like the nick.
async fn menu_url(path: &str) -> Option<String> {
    let nick_url = nick_endpoint(&parse_address(&route_address()?)).await?;
    nick_url.strip_suffix(nick::ENDPOINT_PATH).map(|b| format!("{b}{path}"))
}

fn launcher_id_of(app: &AppHandle) -> String {
    settings_path(app).map(|p| nick::load(&p).launcher_id).unwrap_or_default()
}

/// 0.9.0 (launchapi.rs, README 7ф): after «Играть», one record of how it went: the route, the connection helper, the
/// sign-in route, the window language, ok or why not. No nick, no PC name; nothing in a test run (sandbox.rs).
#[tauri::command]
fn launch_report(app: AppHandle, lang: String, fail: Option<String>) {
    if sandbox::on() {
        return;
    }
    let reserve = valid_route().is_some_and(|r| r.kind == "reserve");
    let zapret = netfix_status_now(&app).active;
    let tunnel = signin_status_now().active;
    let body = launchapi::launch_body(&launcher_id_of(&app), netcheck::unix_now(), reserve, zapret, tunnel, &lang, fail.as_deref());
    tauri::async_runtime::spawn(async move {
        if let Some(url) = menu_url(launchapi::LAUNCH_PATH).await {
            let _ = launchapi::post_json(&http(), &url, &body).await;
        }
    });
}

/// 0.9.0: the line under «Играть»: the queue when the server is full, else who of the clan plays now (README 7х).
#[derive(Serialize, Default, Debug, Clone, PartialEq)]
struct PlayLines {
    #[serde(skip_serializing_if = "Option::is_none")]
    queue: Option<launchapi::Queue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clan: Option<launchapi::Clan>,
}

#[tauri::command]
async fn play_lines(app: AppHandle) -> PlayLines {
    if sandbox::on() {
        return PlayLines::default();
    }
    let body = serde_json::json!({ "launcher": launcher_id_of(&app) });
    let (Some(q_url), Some(c_url)) = (menu_url(launchapi::QUEUE_PATH).await, menu_url(launchapi::CLAN_PATH).await) else {
        return PlayLines::default();
    };
    let client = http();
    let (q, c) = tokio::join!(launchapi::post_json(&client, &q_url, &body), launchapi::post_json(&client, &c_url, &body));
    PlayLines { queue: q.as_ref().and_then(launchapi::parse_queue), clan: c.as_ref().and_then(launchapi::parse_clan) }
}

/// `POST <url> {"nick", "launcher"}` and what the server said.
async fn post_nick(url: &str, wanted: &str, launcher_id: &str) -> nick::NickResult {
    let body = serde_json::json!({ "nick": wanted, "launcher": launcher_id });
    match http().post(url).json(&body).send().await {
        Ok(resp) => {
            let code = resp.status().as_u16();
            let v = resp.json::<serde_json::Value>().await.ok();
            nick::interpret(code, v.as_ref(), wanted)
        }
        Err(_) => nick::NickResult::unreachable(wanted),
    }
}

// ---------------------------------------------------------------- news

#[derive(Serialize)]
struct News {
    source: &'static str,
    data: serde_json::Value,
}

fn valid_news(v: &serde_json::Value) -> bool {
    v.get("items").map_or(false, |i| i.is_array())
}

/// 0.5.0: every address of news.json, in order, without repeats: `newsUrl`, then `newsUrls`.
fn news_urls() -> Vec<String> {
    let c = config();
    let mut out: Vec<String> = Vec::new();
    for u in std::iter::once(&c.news_url).chain(c.news_urls.iter()) {
        let u = u.trim();
        if u.starts_with("https://") && !out.iter().any(|x| x == u) {
            out.push(u.to_string());
        }
    }
    out
}

/// The signature of a news.json body (`<file>.sig`, what `tauri signer sign` writes: base64 of the minisign text)
/// checked with `pubkey` (base64 of the minisign public key, as in tauri.conf.json). An empty key: not checked.
fn news_signed(body: &[u8], sig: &str, pubkey: &str) -> bool {
    use base64::Engine;
    if pubkey.trim().is_empty() {
        return true;
    }
    let b64 = |s: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(s.trim())
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
    };
    let (Some(pk), Some(sig)) = (b64(pubkey), b64(sig)) else { return false };
    let (Ok(pk), Ok(sig)) = (minisign_verify::PublicKey::decode(&pk), minisign_verify::Signature::decode(&sig)) else {
        return false;
    };
    pk.verify(body, &sig, false).is_ok()
}

/// One copy of news.json: the body and its signature. Only a good signature and a valid file count.
#[derive(Debug, Clone)]
struct SignedNews {
    value: serde_json::Value,
    body: Vec<u8>,
    sig: String,
}

/// `signedAt` (scripts/sign-news.py writes it, the signature covers it): the newest copy wins when two answer.
fn signed_at(v: &serde_json::Value) -> String {
    v.get("signedAt").and_then(|s| s.as_str()).unwrap_or("").to_string()
}

fn check_news(body: Vec<u8>, sig: &str, pubkey: &str) -> Option<SignedNews> {
    if !news_signed(&body, sig, pubkey) {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&body).ok().filter(valid_news)?;
    Some(SignedNews { value, body, sig: sig.trim().to_string() })
}

async fn get_bytes(url: &str) -> Option<Vec<u8>> {
    let resp = http().get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.bytes().await.ok().map(|b| b.to_vec())
}

async fn fetch_signed(url: String, pubkey: String) -> Option<SignedNews> {
    let sig_url = format!("{url}.sig");
    let (body, sig) = tokio::join!(get_bytes(&url), get_bytes(&sig_url));
    let sig = if pubkey.trim().is_empty() { String::new() } else { String::from_utf8(sig?).ok()? };
    check_news(body?, &sig, &pubkey)
}

/// After the first good copy, the others get this long to answer too (a newer `signedAt` wins).
const NEWS_GRACE: Duration = Duration::from_millis(1500);

/// All addresses at once; the first good copy, or a newer one that comes within `NEWS_GRACE` after it.
async fn first_signed(urls: Vec<String>, pubkey: String) -> Option<(SignedNews, String)> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Option<(SignedNews, String)>>(urls.len().max(1));
    for u in urls {
        let (tx, pk) = (tx.clone(), pubkey.clone());
        tokio::spawn(async move {
            let got = fetch_signed(u.clone(), pk).await.map(|n| (n, u));
            let _ = tx.send(got).await;
        });
    }
    drop(tx);
    let mut best: Option<(SignedNews, String)> = None;
    let mut deadline: Option<tokio::time::Instant> = None;
    loop {
        let next = match deadline {
            Some(d) => match tokio::time::timeout_at(d, rx.recv()).await {
                Ok(n) => n,
                Err(_) => break,
            },
            None => rx.recv().await,
        };
        let Some(answer) = next else { break };
        if let Some((n, u)) = answer {
            if best.as_ref().map_or(true, |(b, _)| signed_at(&n.value) > signed_at(&b.value)) {
                best = Some((n, u));
            }
            deadline.get_or_insert_with(|| tokio::time::Instant::now() + NEWS_GRACE);
        }
    }
    best
}

#[tauri::command]
async fn fetch_news(app: AppHandle) -> News {
    let cache = cache_dir(&app).map(|d| d.join("news.json"));
    let pubkey = config().news_pubkey.clone();
    if let Some((n, _url)) = first_signed(news_urls(), pubkey).await {
        if let Some(c) = &cache {
            let _ = std::fs::create_dir_all(c.parent().unwrap());
            let _ = std::fs::write(c, &n.body);
            let _ = std::fs::write(c.with_extension("json.sig"), &n.sig);
        }
        apply_feed(&n.value);
        return News { source: "remote", data: with_rules(n.value) };
    }
    let (source, data) = local_news(cache);
    apply_feed(&data);
    News { source, data: with_rules(data) }
}

/// A news file without "rules" (e.g. an older one on GitHub) gets the rules built into the launcher.
fn with_rules(mut v: serde_json::Value) -> serde_json::Value {
    let has_rules = v.get("rules").and_then(|r| r.as_array()).map_or(false, |r| !r.is_empty());
    if !has_rules {
        let bundled: serde_json::Value = serde_json::from_str(BUNDLED_NEWS).unwrap_or_default();
        if let (Some(rules), Some(obj)) = (bundled.get("rules"), v.as_object_mut()) {
            obj.insert("rules".into(), rules.clone());
        }
    }
    v
}

/// Last downloaded news (0.5.0: only with its good signature next to it), or the copy built into the launcher.
fn local_news(cache: Option<PathBuf>) -> (&'static str, serde_json::Value) {
    if let Some(n) = cache.and_then(|c| {
        let body = std::fs::read(&c).ok()?;
        let sig = std::fs::read_to_string(c.with_extension("json.sig")).unwrap_or_default();
        check_news(body, &sig, &config().news_pubkey)
    }) {
        return ("cache", n.value);
    }
    ("bundled", serde_json::from_str(BUNDLED_NEWS).unwrap_or_default())
}

// ---------------------------------------------------------------- support report and crash hint (0.5.0, support.rs)

/// The FiveM.exe the launcher found (no log entry: this is asked in the background).
fn fivem_exe_quiet(app: &AppHandle) -> Option<PathBuf> {
    let manual = settings_path(app).map(|p| nick::load(&p).fivem_path).filter(|p| !p.trim().is_empty()).map(PathBuf::from);
    fivem::search(&fivem::System { manual }).0.map(|f| f.path)
}

/// One line under «Играть» after a fresh FiveM crash (support.rs `hint`). None: nothing to say.
#[tauri::command]
async fn crash_hint(app: AppHandle) -> Option<support::Hint> {
    tauri::async_runtime::spawn_blocking(move || {
        let exe = fivem_exe_quiet(&app);
        support::hint(&support::gather(exe.as_deref(), std::time::SystemTime::now()))
    })
    .await
    .ok()
    .flatten()
}

fn launcher_logs(app: &AppHandle) -> Vec<PathBuf> {
    [net_log_path(app), search_log_path(app)].into_iter().flatten().collect()
}

/// Our own addresses may stay in the report: the server, the reserve routes, the relays of the sign-in route.
fn our_ips() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |a: &str| {
        let host = a.rsplit_once(':').map_or(a, |(h, _)| h).to_string();
        if !out.contains(&host) {
            out.push(host);
        }
    };
    if let Some(a) = primary_address() {
        add(&a);
    }
    for r in effective_relays().iter().chain(config().relays.iter()) {
        add(r);
    }
    for t in effective_signin().tunnels.iter().chain(config().signin.tunnels.iter()) {
        add(&t.address);
    }
    out
}

/// «Собрать отчёт для поддержки», step 1: what will go into the zip (shown to the player before anything is made).
#[tauri::command]
async fn support_preview(app: AppHandle) -> support::Plan {
    tauri::async_runtime::spawn_blocking(move || {
        let exe = fivem_exe_quiet(&app);
        support::plan(&launcher_logs(&app), exe.as_deref(), std::time::SystemTime::now()).0
    })
    .await
    .unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SupportDone {
    path: String,
    name: String,
    size: u64,
}

/// Step 2: the zip on the desktop (`COLDZ-support-<date>-<time>.zip`), Explorer shows it. `with_dump` — the player
/// ticked the crash dump. Err: no_desktop, write_failed.
#[tauri::command]
async fn support_create(app: AppHandle, with_dump: bool) -> Result<SupportDone, String> {
    let version = app.package_info().version.to_string();
    let keep = our_ips();
    let route_on = signin_lock().active;
    tauri::async_runtime::spawn_blocking(move || {
        let now = std::time::SystemTime::now();
        let exe = fivem_exe_quiet(&app);
        let (plan, dumps) = support::plan(&launcher_logs(&app), exe.as_deref(), now);
        let facts = support::gather(exe.as_deref(), now);
        let hint = support::hint(&facts);
        let s = settings_path(&app).map(|p| nick::load(&p)).unwrap_or_default();
        let extra = vec![
            format!("Ник в лаунчере: {}", if s.nick.is_empty() { "(из FiveM)" } else { &s.nick }),
            format!("Маршрут к серверу: {}", if s.last_route.is_empty() { "-" } else { &s.last_route }),
            format!("Вход через сервер COLDZ: {}", if route_on { "включён" } else { "выключен" }),
            format!("FiveM.exe указан вручную: {}", if s.fivem_path.is_empty() { "нет" } else { "да" }),
        ];
        // 0.8.0: «Графика»: what «Играть» sets, and the PC (pccheck.rs)
        let mut extra = extra;
        let prefs = prefs_of(&s);
        // 0.9.9 (signinauto.rs): whether «Играть» turns it on, and why
        extra.push(format!("Вход через сервер COLDZ по «Играть»: {}", signin_auto_line(&prefs)));
        extra.push(format!(
            "Графика при входе: {}; бюджет текстур: {}{}",
            if prefs.gfx_preset.is_empty() { "не трогать" } else { prefs.gfx_preset },
            prefs.tex_budget_mode,
            if prefs.tex_budget_mode == "manual" { format!(" {}", prefs.tex_budget_level) } else { String::new() }
        ));
        extra.extend(pccheck::report_lines(&pccheck::report(exe.as_deref())));
        let system = support::system_text(&version, &facts, hint.as_ref(), &dumps, &extra);
        let bytes = support::build(&plan, &system, with_dump, &support::Scrub::of_this_pc(keep));
        // 0.8.0: a test run keeps the zip in its own folder
        let desk = sandbox::root().or_else(support::desktop_dir).ok_or_else(|| "no_desktop".to_string())?;
        let stamp = fivem::utc_stamp(netcheck::unix_now());
        // «2026-11-18 22:30:05 UTC» -> «20261118-223005»
        let compact: String = stamp.chars().filter(|c| c.is_ascii_digit()).take(14).collect();
        let name = format!("COLDZ-support-{}-{}.zip", &compact[..8.min(compact.len())], &compact[8.min(compact.len())..]);
        let path = desk.join(&name);
        std::fs::write(&path, &bytes).map_err(|_| "write_failed".to_string())?;
        #[cfg(windows)]
        {
            // 0.8.0: a test run opens no Explorer
            let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
            if !sandbox::on() {
                let _ = std::process::Command::new(std::path::Path::new(&windir).join("explorer.exe"))
                    .arg(format!("/select,{}", path.display()))
                    .spawn();
            }
        }
        Ok(SupportDone { path: path.display().to_string(), name, size: bytes.len() as u64 })
    })
    .await
    .map_err(|_| "write_failed".to_string())?
}

// ---------------------------------------------------------------- links

/// Opens a web link or e-mail in the default program. Only https:// and mailto:.
#[tauri::command]
fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("mailto:")) {
        return Err("blocked".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- self-update

struct PendingUpdate(Mutex<Option<tauri_plugin_updater::Update>>);

/// 0.5.0: the new version, already downloaded in the background (its signature is checked again by `install`).
/// «Обновить» installs it at once; closing the launcher installs it quietly (no restart): `install_on_exit`.
struct ReadyUpdate(std::sync::Mutex<Option<(tauri_plugin_updater::Update, Vec<u8>)>>);

fn ready_lock(app: &AppHandle) -> std::sync::MutexGuard<'_, Option<(tauri_plugin_updater::Update, Vec<u8>)>> {
    app.state::<ReadyUpdate>().inner().0.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

/// 0.5.0: downloads the update in the background after the check; `update-ready` tells the window.
fn download_in_background(app: &AppHandle, update: tauri_plugin_updater::Update) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match update.download(|_, _| {}, || {}).await {
            Ok(bytes) => {
                let version = update.version.clone();
                *ready_lock(&app) = Some((update, bytes));
                let _ = app.emit("update-ready", version);
            }
            Err(e) => {
                if let Some(log) = net_log_path(&app) {
                    fivem::write_log(&log, &format!("обновление {}: не скачалось заранее ({e})", update.version), &[]);
                }
            }
        }
    });
}

/// At the launcher's exit (after the sign-in route is cleaned up): a downloaded update is installed without
/// questions (NSIS «passive»: only a progress bar) and the launcher is not started again. The installer exits this
/// process itself.
fn install_on_exit(app: &AppHandle) {
    if sandbox::on() {
        return;
    }
    let Some((update, bytes)) = ready_lock(app).take() else { return };
    if let Some(log) = net_log_path(app) {
        fivem::write_log(&log, &format!("обновление {} ставится при закрытии лаунчера", update.version), &[]);
    }
    let _ = update.restart_after_install(false).install(&bytes);
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    // 0.8.0: a test run neither asks nor downloads updates
    if sandbox::on() {
        return Ok(None);
    }
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
    });
    let already = ready_lock(&app).as_ref().map(|(u, _)| u.version.clone());
    // 0.5.0: the portable build is not installed anywhere: the window offers to download the new zip instead
    if let Some(u) = update.as_ref().filter(|u| portable_dir().is_none() && already.as_deref() != Some(u.version.as_str())) {
        download_in_background(&app, u.clone());
    }
    *app.state::<PendingUpdate>().0.lock().await = update;
    Ok(info)
}

/// 0.5.0: the window asks whether the update is already downloaded (it then says it installs itself on close).
#[tauri::command]
fn update_ready(app: AppHandle) -> Option<String> {
    ready_lock(&app).as_ref().map(|(u, _)| u.version.clone())
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    if sandbox::on() {
        return Err("no_update".into());
    }
    if portable_dir().is_some() {
        return Err("portable".into());
    }
    // 0.5.0: already downloaded: install at once (the installer starts the launcher again)
    let ready = ready_lock(&app).take();
    if let Some((update, bytes)) = ready {
        let _ = app.emit("update-progress", 100u64);
        let handle = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || signin_before_update(&handle)).await;
        update.install(&bytes).map_err(|e| e.to_string())?;
        app.restart();
    }
    let Some(update) = app.state::<PendingUpdate>().0.lock().await.take() else {
        return Err("no_update".into());
    };
    let mut done: u64 = 0;
    let (handle, before) = (app.clone(), app.clone());
    update
        .download_and_install(
            move |chunk, total| {
                done += chunk as u64;
                if let Some(t) = total.filter(|t| *t > 0) {
                    let _ = handle.emit("update-progress", (done * 100 / t).min(100));
                }
            },
            // downloaded, the installer starts next
            move || signin_before_update(&before),
        )
        .await
        .map_err(|e| e.to_string())?;
    // On Windows the installer closes the app itself; restart covers other cases.
    app.restart();
}

// ---------------------------------------------------------------- window: size, place, tray (0.5.0, window.rs)

/// Work areas of the monitors in logical pixels, the main monitor first.
fn work_areas(w: &tauri::WebviewWindow) -> Vec<window::Area> {
    let area = |m: &tauri::Monitor| {
        let s = m.scale_factor().max(0.5);
        let r = m.work_area();
        window::Area { x: r.position.x as f64 / s, y: r.position.y as f64 / s, w: r.size.width as f64 / s, h: r.size.height as f64 / s }
    };
    let mut out: Vec<window::Area> = Vec::new();
    if let Ok(Some(m)) = w.primary_monitor() {
        out.push(area(&m));
    }
    for m in w.available_monitors().unwrap_or_default() {
        let a = area(&m);
        if !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// At start: the saved place (or a size that fits the screen), then the window is shown (it starts hidden in
/// tauri.conf.json so it does not jump). The window is shown whatever happens here.
fn restore_window(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    let saved = settings_path(app).map(|p| nick::load(&p).window).unwrap_or(None);
    let p = window::place(saved, &work_areas(&w));
    let _ = w.set_size(tauri::LogicalSize::new(p.size.0, p.size.1));
    match p.pos {
        Some((x, y)) => {
            let _ = w.set_position(tauri::LogicalPosition::new(x, y));
        }
        None => {
            let _ = w.center();
        }
    }
    if p.maximized {
        let _ = w.maximize();
    }
    // 0.8.0: a test run (sandbox.rs) next to a running game: shown without taking the focus, or not at all
    if sandbox::hidden() {
        return;
    }
    #[cfg(windows)]
    {
        if let Some(hwnd) = w.hwnd().ok().filter(|_| sandbox::on()) {
            use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
            let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
            return;
        }
    }
    let _ = w.show();
    let _ = w.set_focus();
}

/// When the window closes: its size and place for the next start (not while minimized; maximized keeps the size it
/// had before).
fn save_window(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    if w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(true) {
        return;
    }
    let maximized = w.is_maximized().unwrap_or(false);
    let s = w.scale_factor().unwrap_or(1.0).max(0.5);
    let (pos, size) = (w.outer_position(), w.inner_size());
    let _ = update_settings(app, |st| {
        let old = st.window.unwrap_or_default();
        st.window = Some(match (maximized, pos, size) {
            (false, Ok(pos), Ok(size)) => window::Geometry {
                x: pos.x as f64 / s,
                y: pos.y as f64 / s,
                w: size.width as f64 / s,
                h: size.height as f64 / s,
                maximized: false,
            },
            _ => window::Geometry { maximized, ..old },
        });
    });
}

const TRAY_ID: &str = "coldz";

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
struct Prefs {
    tray: bool,
    /// 0.7.6: «Бюджет текстур FiveM под видеокарту» (texbudget.rs): on unless the player turned it off. 0.8.0: the mode is
    /// not «Не трогать».
    tex_budget: bool,
    /// 0.8.0: "auto" | "manual" | "off" and the level of «Вручную» (0..20).
    tex_budget_mode: &'static str,
    tex_budget_level: u32,
    /// 0.8.0: «Графика при входе»: "" («Не трогать») | "potato" | "medium" | "good".
    gfx_preset: &'static str,
    /// 0.9.2: «Всегда входить через сервер COLDZ» (nick.rs `signin_always`) as saved.
    signin_always: bool,
    /// 0.9.9 (signinauto.rs): «Играть» turns the sign-in through the COLDZ server on (the box shows this), and why:
    /// "chosen" (the player's click, on or off) | "needed" (it was needed on this PC) | "region" (the PC is in Russia) |
    /// "off". The window does not repeat the rule.
    signin_auto: bool,
    signin_reason: &'static str,
}

fn prefs_of(s: &nick::Settings) -> Prefs {
    prefs_with(s, signinauto::russia_here())
}

/// [`prefs_of`] with the region given (tests: the same answer on every PC).
fn prefs_with(s: &nick::Settings, russia: bool) -> Prefs {
    let mode = texbudget::mode_of(&s.tex_budget_mode, s.tex_budget_level, s.tex_budget_off);
    let (signin_auto, why) = signinauto::decide(s.signin_chosen, s.signin_always, s.signin_needed, russia);
    Prefs {
        tray: s.tray,
        tex_budget: mode != texbudget::Mode::Off,
        tex_budget_mode: mode.key(),
        tex_budget_level: s.tex_budget_level.min(texbudget::MAX),
        gfx_preset: gfx::Preset::of_key(&s.gfx_preset).map_or("", |p| p.key()),
        signin_always: s.signin_always,
        signin_auto,
        signin_reason: why.key(),
    }
}

#[tauri::command]
fn get_prefs(app: AppHandle) -> Prefs {
    let prefs = prefs_of(&settings_path(&app).map(|p| nick::load(&p)).unwrap_or_default());
    // 0.9.9: once per run, what the launcher decided about the sign-in and why (net-check.log, for support)
    static TOLD: std::sync::Once = std::sync::Once::new();
    TOLD.call_once(|| {
        if let Some(log) = net_log_path(&app) {
            let (geo, zone) = signinauto::here();
            fivem::write_log(&log, &format!("вход через сервер COLDZ по «Играть»: {}", signin_auto_line(&prefs)), &[format!(
                "регион Windows {}, часовой пояс {}",
                if geo.is_empty() { "-" } else { geo },
                if zone.is_empty() { "-" } else { zone }
            )]);
        }
    });
    prefs
}

/// 0.9.9: «да (ПК в России)» and the like, for net-check.log and the report for support.
fn signin_auto_line(p: &Prefs) -> String {
    let why = match p.signin_reason {
        "chosen" => "выбор игрока в настройках",
        "needed" => "на этом ПК уже было нужно",
        "region" => "ПК в России",
        _ => "не нужно",
    };
    format!("{} ({why})", if p.signin_auto { "включается сам" } else { "не включается" })
}

/// 0.9.9: the sign-in through the COLDZ server was needed on this PC (`why`: the check said `via`, FiveM could not sign in
/// or update): «Играть» turns it on by itself from now on (signinauto.rs). Once: the log says it when it changes.
fn mark_signin_needed(app: &AppHandle, why: &str) {
    let before = settings_path(app).map(|p| nick::load(&p).signin_needed).unwrap_or(true);
    if before || sandbox::on() {
        return;
    }
    let (saved, _) = update_settings(app, |s| s.signin_needed = true);
    if let Some(log) = net_log_path(app) {
        fivem::write_log(&log, &format!("вход через сервер COLDZ понадобился ({why}): дальше «Играть» включает его сама"), &[
            format!("сейчас: {}", signin_auto_line(&prefs_of(&saved))),
        ]);
    }
}

/// 0.8.0: «Бюджет текстур» in «Графика»: `mode` "auto" | "manual" | "off", `level` for «Вручную» (0..20); saved in
/// settings.json (the 0.7.6 switch kept in step), used by the next «Играть».
#[tauri::command]
fn set_tex_budget_mode(app: AppHandle, mode: String, level: Option<u32>) -> Prefs {
    let (saved, _) = update_settings(&app, |s| {
        let m = texbudget::mode_of(&mode, level.unwrap_or(s.tex_budget_level), s.tex_budget_off);
        s.tex_budget_mode = m.key().to_string();
        if let texbudget::Mode::Manual(l) = m {
            s.tex_budget_level = l;
        }
        s.tex_budget_off = m == texbudget::Mode::Off;
    });
    prefs_of(&saved)
}

/// 0.8.0: «Графика при входе»: "" («Не трогать») | "potato" | "medium" | "good"; used by the next «Играть» (gfx.rs).
#[tauri::command]
fn set_gfx_preset(app: AppHandle, preset: String) -> Prefs {
    let key = gfx::Preset::of_key(&preset).map_or("", |p| p.key());
    let (saved, _) = update_settings(&app, |s| s.gfx_preset = key.to_string());
    prefs_of(&saved)
}

/// 0.8.0: what the «Графика» card shows.
#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct GfxInfo {
    prefs: Prefs,
    /// gta5_settings.xml: there, the player's own values kept, the card the game ran on.
    state: gfx::State,
    /// A FiveM process runs: «Вернуть мои настройки» and «Починить текстуры» wait for it to close.
    running: bool,
    /// The card «Играть» goes by (pccheck.rs: the game's, else the biggest; "" unknown), its video memory (0: unknown)
    /// and the highest budget level that fits it.
    card: String,
    vram: u64,
    safe_level: u32,
    /// `vid_budgetScale` in fivem.cfg now (None: no file or no line).
    budget_now: Option<u32>,
}

#[tauri::command]
async fn gfx_info(app: AppHandle) -> GfxInfo {
    tauri::async_runtime::spawn_blocking(move || {
        let s = settings_path(&app).map(|p| nick::load(&p)).unwrap_or_default();
        let cards = pccheck::cards();
        let (card, vram) = pccheck::main_card(&cards).map_or((String::new(), 0), |a| (a.name.clone(), a.vram));
        GfxInfo {
            prefs: prefs_of(&s),
            state: gfx::settings_path().map(|p| gfx::state(&p)).unwrap_or_default(),
            running: fivem_running_now(),
            card,
            vram,
            safe_level: texbudget::safe_max(vram),
            budget_now: texbudget::cfg_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| texbudget::current(&b)),
        }
    })
    .await
    .unwrap_or_default()
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct GfxRestored {
    /// Fields that went back to the player's values.
    changed: u32,
    /// «Не трогать» from now on.
    prefs: Prefs,
}

/// 0.8.0: «Вернуть мои настройки» (gfx.rs `restore`): the player's own values back, only those fields, and «Не трогать»
/// from now on. Err: "running" (FiveM is open: nothing written), "no_backup", "no_file", "failed".
#[tauri::command]
async fn gfx_restore(app: AppHandle) -> Result<GfxRestored, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if fivem_running_now() {
            return Err("running".to_string());
        }
        let path = gfx::settings_path().ok_or_else(|| "no_file".to_string())?;
        let r = gfx::restore(&path);
        if let Some(log) = search_log_path(&app) {
            let line = match &r {
                gfx::Restored::Done { changes } => format!("вернули ваши значения: полей {}", changes.len()),
                gfx::Restored::NoBackup => format!("нечего возвращать: нет {}", gfx::ORIG),
                gfx::Restored::NoFile => format!("нет {}: ваши значения остаются в {}", gfx::FILE, gfx::ORIG),
                gfx::Restored::Failed { why } => format!("ошибка: {why}"),
            };
            fivem::write_log(&log, "«Вернуть мои настройки» (gta5_settings.xml)", &[format!("файл: {}", path.display()), line]);
        }
        match r {
            gfx::Restored::Done { changes } => {
                let (saved, _) = update_settings(&app, |s| s.gfx_preset.clear());
                Ok(GfxRestored { changed: changes.len() as u32, prefs: prefs_of(&saved) })
            }
            gfx::Restored::NoBackup => Err("no_backup".into()),
            gfx::Restored::NoFile => Err("no_file".into()),
            gfx::Restored::Failed { .. } => Err("failed".into()),
        }
    })
    .await
    .map_err(|_| "failed".to_string())?
}

/// 0.8.0: «Проверка компьютера» (pccheck.rs). Only reads.
#[tauri::command]
async fn pc_check(app: AppHandle) -> pccheck::Report {
    tauri::async_runtime::spawn_blocking(move || pccheck::report(fivem_exe_quiet(&app).as_deref())).await.unwrap_or_default()
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct TexfixScan {
    found: texfix::Found,
    running: bool,
}

/// 0.8.0: «Починить текстуры», step 1: how much is in FiveM's server cache (texfix.rs). Only reads.
#[tauri::command]
async fn texfix_scan(app: AppHandle) -> TexfixScan {
    tauri::async_runtime::spawn_blocking(move || TexfixScan {
        found: texfix::scan(&texfix::data_dirs(fivem_exe_quiet(&app).as_deref())),
        running: fivem_running_now(),
    })
    .await
    .unwrap_or_default()
}

/// Step 2, after the player saw the size and confirmed: empties it. Err: "running" (FiveM is open: nothing deleted).
#[tauri::command]
async fn texfix_clean(app: AppHandle) -> Result<texfix::Cleaned, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if fivem_running_now() {
            return Err("running".to_string());
        }
        let dirs = texfix::data_dirs(fivem_exe_quiet(&app).as_deref());
        let found = texfix::scan(&dirs);
        let done = texfix::clean(&dirs);
        if let Some(log) = search_log_path(&app) {
            fivem::write_log(&log, "«Починить текстуры»: кэш серверов FiveM", &texfix::log_lines(&found, &done));
        }
        Ok(done)
    })
    .await
    .map_err(|_| "failed".to_string())?
}

/// The tray icon with its menu («Открыть», «Выйти» in the window's language); a left click opens the window.
fn ensure_tray(app: &AppHandle, open: &str, quit: &str) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let menu = Menu::with_items(
        app,
        &[&MenuItem::with_id(app, "open", open, true, None::<&str>)?, &MenuItem::with_id(app, "quit", quit, true, None::<&str>)?],
    )?;
    if let Some(t) = app.tray_by_id(TRAY_ID) {
        return t.set_menu(Some(menu));
    }
    let mut b = TrayIconBuilder::with_id(TRAY_ID).tooltip("COLDZ").menu(&menu).show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.on_menu_event(|app, e| match e.id().as_ref() {
        "open" => show_main(app),
        "quit" => {
            save_window(app);
            app.exit(0);
        }
        _ => {}
    })
    .on_tray_icon_event(|tray, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            show_main(tray.app_handle());
        }
    })
    .build(app)?;
    Ok(())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// «Сворачивать в трей» in «Настройки»: saved in settings.json; the icon appears or goes at once.
#[tauri::command]
fn set_tray(app: AppHandle, on: bool, open: String, quit: String) -> Prefs {
    let (saved, _) = update_settings(&app, |s| s.tray = on);
    if on {
        let _ = ensure_tray(&app, &open, &quit);
    } else if let Some(t) = app.remove_tray_by_id(TRAY_ID) {
        drop(t);
    }
    Prefs { tray: on, ..prefs_of(&saved) }
}

/// The minimize button and the auto-minimize after «Играть»: to the tray when it is on, else the taskbar.
#[tauri::command]
fn minimize_window(app: AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    let tray = settings_path(&app).map(|p| nick::load(&p).tray).unwrap_or(false);
    if tray && app.tray_by_id(TRAY_ID).is_some() {
        let _ = w.hide();
    } else {
        let _ = w.minimize();
    }
}

// ---------------------------------------------------------------- app

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // TLS crypto for https requests (news, cfx.re list, updates).
    let _ = rustls::crypto::ring::default_provider().install_default();
    // 0.5.2 (startup.rs): never a silent exit at start; without WebView2 a message with the download page
    startup::install_panic_hook(portable_dir());
    if !startup::check_webview2(portable_dir()) {
        return;
    }
    // Smoke test of the start-error message (README 7л): the same path as a real start-up panic.
    if std::env::var_os("COLDZ_FAKE_START_PANIC").is_some() {
        panic!("COLDZ_FAKE_START_PANIC");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // 0.5.0: also out of the tray
            show_main(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(PendingUpdate(Mutex::new(None)))
        .manage(ReadyUpdate(std::sync::Mutex::new(None)))
        .setup(|app| {
            // Address from the last downloaded news.json, so the status works before a new download.
            let cache = cache_dir(app.handle()).map(|d| d.join("news.json"));
            apply_feed(&local_news(cache).1);
            // 0.4.0: a sign-in route block left in the hosts file from the last run (signin_resume)
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move { signin_resume(handle).await });
            // 0.9.0 (anticheat.rs): while the game runs, a report to the server once a minute (README 7т); not in the
            // sandbox (sandbox.rs: a test run tells the server nothing)
            if !sandbox::on() {
                anticheat::init(config_dir(app.handle()).map(|d| d.join(anticheat::LIST_FILE)));
                let ids = app.handle().clone();
                tauri::async_runtime::spawn(anticheat::run(http(), anticheat_base, move || {
                    settings_path(&ids).map(|p| nick::load(&p).launcher_id).unwrap_or_default()
                }));
                // 0.9.0 (localcode.rs, README 7у): the session code for z_guard on 127.0.0.1 (binding behind a relay)
                if localcode::start(anticheat::session_code).is_none() {
                    eprintln!("localcode: ports {:?} taken", localcode::PORTS);
                }
            }
            // 0.5.0: the saved size and place (or one that fits a small screen), then the window shows
            restore_window(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            launch_report,
            play_lines,
            wizard_info,
            wizard_done,
            detect_fivem,
            pick_fivem,
            gta_folder,
            set_gta_folder,
            choose_route,
            game_build,
            storage_download,
            storage_cancel,
            play,
            close_fivem,
            resend_link,
            helper_info,
            helper_remove,
            helper_allow,
            get_nick,
            send_nick,
            server_status,
            check_network,
            fetch_news,
            open_external,
            check_update,
            update_ready,
            is_portable,
            get_prefs,
            set_tray,
            set_tex_budget_mode,
            set_gfx_preset,
            gfx_info,
            gfx_restore,
            pc_check,
            texfix_scan,
            texfix_clean,
            minimize_window,
            install_update,
            fivem_state,
            signin_status,
            signin_stale,
            signin_enable,
            signin_disable,
            set_signin_always,
            signin_retry,
            netfix_status,
            netfix_set,
            netfix_start,
            netfix_conflicts,
            netfix_stop,
            fivem_reset,
            crash_hint,
            server_info,
            support_preview,
            support_create
        ])
        .build(tauri::generate_context!())
        .expect("error while building COLDZ launcher")
        .run(|app, event| {
            // 0.5.0: the window's size and place for the next start
            if let tauri::RunEvent::WindowEvent { event: tauri::WindowEvent::CloseRequested { .. }, .. } = &event {
                save_window(app);
            }
            // 0.4.0: the hosts block must not outlive the forwarder (signin.rs)
            if let tauri::RunEvent::Exit = event {
                signin_cleanup(app);
                // 0.6.0: winws goes with the launcher anyway (the elevated copy watches it); this only makes it at once
                if !sandbox::on() {
                    netfix_stop_now(app, "помощь со связью выключена при выходе");
                }
                // 0.5.0: a downloaded update goes in quietly now (after the hosts block is gone)
                install_on_exit(app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_addresses() {
        assert_eq!(
            parse_address("127.0.0.1:30120"),
            Target::Direct { host: "127.0.0.1".into(), port: 30120 }
        );
        assert_eq!(
            parse_address("play.coldz.ru"),
            Target::Direct { host: "play.coldz.ru".into(), port: 30120 }
        );
        assert_eq!(parse_address("cfx.re/join/abc123"), Target::JoinCode("abc123".into()));
        assert_eq!(parse_address("https://cfx.re/join/abc123/"), Target::JoinCode("abc123".into()));
        assert_eq!(parse_address("abc123"), Target::JoinCode("abc123".into()));
    }

    #[test]
    fn builds_connect_links() {
        assert_eq!(
            connect_url(&parse_address("1.2.3.4:30120")),
            "fivem://connect/1.2.3.4:30120"
        );
        assert_eq!(
            connect_url(&parse_address("cfx.re/join/abc123")),
            "fivem://connect/cfx.re/join/abc123"
        );
    }

    #[test]
    fn reads_exe_from_handler_command() {
        let exe = std::env::current_exe().unwrap();
        let cmd = format!("\"{}\" \"%1\"", exe.display());
        assert_eq!(fivem::path_from_command(&cmd), Some(exe));
        // a FiveM that is gone: the path is read, but it does not lead to FiveM.exe (fivem.rs resolve)
        let gone = fivem::path_from_command("\"C:\\nope\\FiveM.exe\" \"%1\"").unwrap();
        assert_eq!(fivem::resolve(&gone), None);
    }

    #[test]
    fn https_requests_work() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let res = rt.block_on(async { http().get("https://github.com/").send().await });
        match res {
            Ok(r) => { eprintln!("github status {}", r.status()); assert!(r.status().as_u16() < 500) }
            // Offline machine: nothing to check. Any other error = broken TLS setup.
            Err(e) if e.is_connect() || e.is_timeout() => eprintln!("offline: {e}"),
            Err(e) => panic!("https request failed: {e:?}"),
        }
    }

    #[test]
    fn validates_addresses() {
        for ok in ["1.2.3.4:30120", "play.coldz.ru", "play.coldz.ru:30121", "cfx.re/join/abc123", "abc123"] {
            assert!(valid_address(ok), "{ok}");
        }
        for bad in ["", "   ", "1.2.3.4:0", "1.2.3.4:99999", "evil host:30120", "a\"b:1", "-x.ru", "x/../y:1", "1.2.3.4:30120?x"] {
            assert!(!valid_address(bad), "{bad}");
        }
    }

    #[test]
    fn news_address_overrides_built_in() {
        apply_feed(&serde_json::json!({ "items": [], "serverAddress": "5.6.7.8:30120" }));
        assert_eq!(effective_address().as_deref(), Some("5.6.7.8:30120"));
        apply_feed(&serde_json::json!({ "items": [], "serverAddress": "bad host" }));
        assert_ne!(effective_address().as_deref(), Some("bad host"));
        apply_feed(&serde_json::json!({ "items": [] }));
        let built_in = config().server_address.trim();
        assert_eq!(effective_address(), valid_address(built_in).then(|| built_in.to_string()));

        // 0.3.5 reserve routes (same test: these are the same global slots). No `relays` key: the built-in ones.
        let s = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        apply_feed(&serde_json::json!({ "items": [], "serverAddress": "92.118.11.28:28683" }));
        assert_eq!(effective_relays(), clean_relays(&config().relays, Some("92.118.11.28:28683")));
        assert_eq!(effective_relays(), s(&["177.3.198.34:30120", "46.247.40.34:30120"]));
        // news.json changes them without a release
        apply_feed(&serde_json::json!({ "items": [], "serverAddress": "92.118.11.28:28683", "relays": ["5.6.7.8:30120", "bad host", 7] }));
        assert_eq!(effective_relays(), s(&["5.6.7.8:30120"]));
        // an empty list: no reserve routes
        apply_feed(&serde_json::json!({ "items": [], "serverAddress": "92.118.11.28:28683", "relays": [] }));
        assert!(effective_relays().is_empty());
        // a chosen reserve route that news.json no longer lists is dropped: back to the main address
        *current_route().write().unwrap() = Some(route::Route { kind: "reserve", address: "177.3.198.34:30120".into() });
        assert_eq!(valid_route(), None);
        assert_eq!(route_address().as_deref(), Some("92.118.11.28:28683"));
        apply_feed(&serde_json::json!({ "items": [], "serverAddress": "92.118.11.28:28683" }));
        assert_eq!(route_address().as_deref(), Some("177.3.198.34:30120"));
        assert_eq!(valid_route().map(|r| r.kind), Some("reserve"));
        *current_route().write().unwrap() = None;
        // 0.5.4: gameBuild.preset from news.json is kept, a feed without it brings launcher.config.json back
        apply_feed(&serde_json::json!({ "items": [], "gameBuild": { "preset": false } }));
        assert_eq!(*remote_preset().read().unwrap(), Some(false));
        assert!(!preset_on(*remote_preset().read().unwrap(), &config().game_build));
        apply_feed(&serde_json::json!({ "items": [] }));
        assert_eq!(*remote_preset().read().unwrap(), None);
        assert!(preset_on(*remote_preset().read().unwrap(), &config().game_build));
        // 0.7.6: texBudget.preset the same way
        apply_feed(&serde_json::json!({ "items": [], "texBudget": { "preset": false } }));
        assert_eq!(*remote_tex_budget().read().unwrap(), Some(false));
        assert!(!preset_on(*remote_tex_budget().read().unwrap(), &config().tex_budget));
        apply_feed(&serde_json::json!({ "items": [] }));
        assert_eq!(*remote_tex_budget().read().unwrap(), None);
        assert!(preset_on(*remote_tex_budget().read().unwrap(), &config().tex_budget));
    }

    #[test]
    fn reserve_routes_are_cleaned() {
        let s = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let raw = s(&[" 177.3.198.34:30120 ", "177.3.198.34:30120", "relay.example", "cfx.re/join/abc123", "92.118.11.28:28683", "x y:1", "1.2.3.4:0"]);
        assert_eq!(clean_relays(&raw, Some("92.118.11.28:28683")), s(&["177.3.198.34:30120", "relay.example:30120"]));
        let many: Vec<String> = (1..=20).map(|i| format!("10.0.0.{i}:30120")).collect();
        assert_eq!(clean_relays(&many, None).len(), route::MAX_RELAYS);
    }

    /// A one-shot fake server on 127.0.0.1: reads one HTTP request, answers `status` + `body`, returns the request.
    async fn fake_server(status: u16, body: &'static str) -> (String, tokio::task::JoinHandle<String>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = sock.read(&mut buf).await.unwrap();
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req).to_string();
                if let Some(head_end) = text.find("\r\n\r\n") {
                    let len = text[..head_end]
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                        .unwrap_or(0);
                    if req.len() >= head_end + 4 + len || n == 0 {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let reply = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(reply.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&req).to_string()
        });
        (nick::endpoint("127.0.0.1", addr.port()), task)
    }

    // 0.5.4: what the server asks FiveM for comes from /info.json of the route (gamebuild.rs)
    #[test]
    fn game_build_from_the_server() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let port = |url: &str| url.trim_start_matches("http://").split('/').next().unwrap().to_string();
            let info = r#"{"vars":{"sv_enforceGameBuild":"3258","sv_defaultGameBuild":"3889","sv_pureLevel":"1","sv_poolSizesIncrease":"{\"InteriorProxy\":450,\"PortalInst\":100}"}}"#;
            let (url, server) = fake_server(200, info).await;
            let w = ask_game_build(&port(&url), Duration::from_secs(3)).await.unwrap();
            assert!(server.await.unwrap().starts_with("GET /info.json HTTP/1.1"));
            assert_eq!(w.describe(), "сборка 3258, exe 3889, pure 1, пулы {\"InteriorProxy\":450,\"PortalInst\":100}");

            let (url, _s) = fake_server(404, "{}").await;
            assert_eq!(ask_game_build(&port(&url), Duration::from_secs(3)).await.unwrap_err(), "/info.json: HTTP 404");
            let (url, _s) = fake_server(200, "<html>").await;
            assert_eq!(ask_game_build(&port(&url), Duration::from_secs(3)).await.unwrap_err(), "/info.json не JSON");
            let (url, _s) = fake_server(200, r#"{"vars":{"sv_projectName":"COLDZ"}}"#).await;
            assert_eq!(ask_game_build(&port(&url), Duration::from_secs(3)).await.unwrap_err(), "нет sv_enforceGameBuild");
            // nobody there: an error within the wait
            let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
            let t = Instant::now();
            assert_eq!(ask_game_build(&free.to_string(), Duration::from_secs(2)).await.unwrap_err(), "нет ответа /info.json");
            assert!(t.elapsed() < Duration::from_secs(3));
        });
    }

    // 0.5.4: the «Continue» line on 4 languages, neutral (docs/ПРАВИЛА.md: no long dashes, nothing about ways around
    // blocks), and the window asks for the game build before «play»
    #[test]
    fn game_build_line_in_the_window() {
        let i18n = include_str!("../../ui/i18n.js");
        let lines: Vec<&str> = i18n.lines().filter(|l| l.trim_start().starts_with("launched_build:")).collect();
        assert_eq!(lines.len(), 4, "ru, en, es, pt-BR");
        for l in &lines {
            assert!(l.contains("Continue") && l.contains("FiveM"), "{l}");
            let low = l.to_lowercase();
            for bad in ["—", "vpn", "ускорит", "accelerat", "acelerad", "обход"] {
                assert!(!low.contains(bad), "{bad} in {l}");
            }
        }
        let app = include_str!("../../ui/app.js");
        let ask = app.find("invoke(\"game_build\")").expect("game_build asked");
        let download = app.find("await invoke(\"storage_download\")").expect("storage_download");
        let play = app.find("await invoke(\"play\")").expect("play");
        assert!(ask < play && download < play);
        assert!(app.contains("\"launched_build\""));
        // 0.5.4 (storage.rs): the download texts on 4 languages, every error key has its line
        for key in ["progress", "checking", "button", "cancel", "skip", "paused", "network", "remote", "bad", "space", "disk"] {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.trim_start().starts_with(&format!("storage_{key}:"))).collect();
            assert_eq!(lines.len(), 4, "storage_{key}");
            for l in &lines {
                let low = l.to_lowercase();
                for bad in ["—", "vpn", "ускорит", "accelerat", "acelerad", "обход"] {
                    assert!(!low.contains(bad), "{bad} in {l}");
                }
            }
        }
        for key in ["cancelled", "network", "remote", "bad", "space", "disk"] {
            assert!(app.contains(&format!("{key}: \"storage_")), "{key}");
        }
    }

    /// 0.6.0: «Помощь со связью» and «Удалить FiveM начисто»: every text on 4 languages, neutral words only (docs/ПРАВИЛА.md),
    /// every error of netfix_start has its text, the help starts before the check and before FiveM.
    #[test]
    fn netfix_and_reset_in_the_window() {
        let i18n = include_str!("../../ui/i18n.js");
        let app = include_str!("../../ui/app.js");
        let keys = [
            "pref_netfix", "netfix_on", "netfix_waits", "netfix_external", "netfix_button", "netfix_download", "netfix_prompt",
            "launched_netfix", "netfix_cancelled", "netfix_network", "netfix_bad", "netfix_disk", "netfix_driver", "netfix_failed",
            "reset_open", "reset_title", "reset_text", "reset_license", "reset_do", "reset_busy", "reset_done", "reset_partly",
            "reset_running", "reset_nothing", "netfix_declined", "conflicts_title", "conflicts_go", "conflicts_go_plain", "conflicts_later", "conflict_other",
        ];
        for key in keys {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.starts_with(&format!("    {key}: \""))).collect();
            assert_eq!(lines.len(), 4, "{key}");
            for l in lines {
                let low = l.to_lowercase();
                for bad in ["zapret", "запрет", "обход", "dpi", "блокир", "bypass", "vpn", "winws", "rockstar", "—"] {
                    assert!(!low.contains(bad), "{key}: {l}");
                }
            }
        }
        for code in ["network", "bad", "disk", "cancelled", "driver"] {
            assert!(app.contains(&format!("{code}: \"netfix_{code}\"")), "{code}");
        }
        let at = |what: &str| app.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("netfixError = await startNetfix();") < at("const netCheck = without"));
        assert!(at("netfixError = await startNetfix();") < at("await invoke(\"play\")"));
        // 0.9.2: «Играть» no longer starts the help for FiveM by itself (it leaves the FiveM sign-in alone, zapret.rs
        // FIVEM_EXCLUDE); the player's own program of that kind brings the card up before the check
        assert!(!app.contains("NETFIX_TRIES") && !app.contains("netfixTried"));
        assert!(at("others.some((f) => f.kind === \"dpi\")") < at("const netCheck = without"));
        // 0.7.5: the card comes before every start of the help (no «do not ask again»), also with nothing to turn off
        assert!(!app.contains("netfixQuiet") && app.contains("conflicts_none") && app.contains("conflicts_go_plain"));
        assert!(at("if (!(await askConflicts(found)))") < at("invoke(\"netfix_start\", { stopOthers"));
        assert!(at("if (netStops(netRes))") < at("const error = await connectVia();"));
    }

    /// 0.9.0 (anticheat.rs, the 2.12 branch on the 0.8 window): the reports go where the nick goes; «keep the launcher
    /// open» and what the anticheat looks at, on 4 languages, no long dashes; the window reads `keepOpen` of «play».
    #[test]
    fn anticheat_in_the_window() {
        assert_eq!(anticheat_base_of(&nick::endpoint("1.2.3.4", 30120)).as_deref(), Some("http://1.2.3.4:30120/z_anticheat"));
        assert_eq!(anticheat_base_of("http://1.2.3.4:30120/other"), None);
        let i18n = include_str!("../../ui/i18n.js");
        for key in ["launched_keep", "ac_note"] {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.starts_with(&format!("    {key}: \""))).collect();
            assert_eq!(lines.len(), 4, "{key}");
            for l in lines {
                assert!(!l.contains('—') && l.contains("COLDZ"), "{l}");
            }
        }
        let app = include_str!("../../ui/app.js");
        assert!(app.contains("const keep = !!(res && res.keepOpen);") && app.contains("keep ? \"launched_keep\""));
        assert!(include_str!("../../ui/index.html").contains("data-i18n=\"ac_note\""));
    }

    /// 0.9.1 (Alexander 7.12, README 7ы): «Папка GTA 5» in «Настройки» and in the wizard: every text on 4 languages, no
    /// long dashes, no company name; every error of set_gta_folder has its text; the window asks Rust, never writes itself.
    #[test]
    fn gta_folder_in_the_window() {
        let i18n = include_str!("../../ui/i18n.js");
        let app = include_str!("../../ui/app.js");
        let html = include_str!("../../ui/index.html");
        let keys = [
            "set_gta", "gta_folder", "gta_hint", "gta_folder_none", "gta_folder_missing", "gta_no_fivem", "gta_change", "gta_others",
            "gta_pick_title", "gta_changed", "gta_same", "gta_err_fivem_running", "gta_err_not_gta", "gta_err_gta_enhanced",
            "gta_err_chars", "gta_err_read_only", "gta_err_save_failed", "wizard_gta_change",
        ];
        for key in keys {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.starts_with(&format!("    {key}: \""))).collect();
            assert_eq!(lines.len(), 4, "{key}");
            for l in lines {
                let low = l.to_lowercase();
                for bad in ["—", "rockstar", "обход", "vpn", "http"] {
                    assert!(!low.contains(bad), "{key}: {l}");
                }
            }
            assert!(app.contains(&format!("\"{key}\"")) || html.contains(&format!("\"{key}\"")) || key.starts_with("gta_err_"), "{key} is used");
        }
        for code in ["fivem_running", "no_fivem", "not_gta", "gta_enhanced", "chars", "read_only", "save_failed"] {
            assert!(app.contains(&format!("{code}: 1")), "{code}");
        }
        assert!(app.contains("invoke(\"gta_folder\")") && app.contains("invoke(\"set_gta_folder\""));
        assert!(html.contains("id=\"btn-gta-change\"") && html.contains("id=\"gta-others\""));
        // the handler knows both commands
        let me = include_str!("lib.rs");
        let handlers = &me[me.find("generate_handler![").unwrap()..];
        assert!(handlers.contains("gta_folder,") && handlers.contains("set_gta_folder,"));
    }

    /// 0.9.5 (a player 11.12, signinfail.rs): FiveM's failed sign-in brings one card; its texts on 4 languages, neutral words
    /// (docs/ПРАВИЛА.md); the button ticks the box (the same command as «Настройки»), closes FiveM, then «Играть» turns the
    /// sign-in through the COLDZ server on (the Windows prompt after the click). The two sign-in lines of news.json have
    /// their own names; «Вход через сервер COLDZ» says it is off.
    #[test]
    fn signin_fail_in_the_window() {
        let i18n = include_str!("../../ui/i18n.js");
        let app = include_str!("../../ui/app.js");
        let html = include_str!("../../ui/index.html");
        let keys = [
            "authfail_title", "authfail_text", "authfail_go", "authfail_later", "authfail_closing", "authfail_via", "svc_signin_cnl",
            "net_route_ready_off", "net_route_waits",
        ];
        for key in keys {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.starts_with(&format!("    {key}: \""))).collect();
            assert_eq!(lines.len(), 4, "{key}");
            for l in lines {
                let low = l.to_lowercase();
                for bad in ["—", "rockstar", "обход", "vpn", "маршрут", "релей", "http"] {
                    assert!(!low.contains(bad), "{key}: {l}");
                }
                if key == "authfail_text" {
                    assert!(l.contains("Failed to connect to authentication services") && l.contains("COLDZ"), "{l}");
                }
            }
            assert!(app.contains(&format!("\"{key}\"")) || html.contains(&format!("\"{key}\"")), "{key} is used");
        }
        // the card: one main button and one more
        let card = &html[html.find("id=\"authfail\"").unwrap()..];
        let card = &card[..card.find("</div>\r\n  </div>").or_else(|| card.find("</div>\n  </div>")).unwrap()];
        assert_eq!(card.matches("class=\"btn").count(), 2, "{card}");
        assert_eq!(card.matches("btn--accent").count(), 1);
        // the event of the watcher reaches the window; the box first (only saved: «Играть» asks Windows), then FiveM is
        // closed, then «Играть»
        let me = include_str!("lib.rs");
        assert!(me.contains("app.emit(\"fivem-signin-fail\"") && app.contains("listen(\"fivem-signin-fail\""));
        let go = &app[app.find("async function authFailGo()").unwrap()..];
        let go = &go[..go.find("\n  }\r\n").or_else(|| go.find("\n  }\n")).unwrap()];
        let at = |what: &str| go.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("await setSigninAlways(true, true);") < at("invoke(\"close_fivem\")"));
        assert!(at("invoke(\"close_fivem\")") < at("play();"));
        // 0.9.9: «Играть» goes by what Rust decided (signinauto.rs), not by the box alone
        assert!(app.contains("if (later) return;") && app.contains("if (prefs.signinAuto && !signinActive() && !without"));
        assert!(!app.contains("prefs.signinAlways &&") && !app.contains("prefs.signinAlways ?"));
        // once per start: a new «Играть» clears it
        let play = &app[app.find("async function play(opts)").unwrap()..];
        assert!(play.chars().take(300).collect::<String>().contains("signinFailSeen = false;"));
        // the names of the sign-in lines: no two «Вход в FiveM» for rockstar and cnl
        assert!(app.contains("{ rockstar: \"svc_signin\", cnl: \"svc_signin_cnl\", cfx: \"svc_signin_cfx\" }"));
        assert!(!app.contains("g.id === \"cfx\" ? \"svc_signin_cfx\" : \"svc_signin\""));
        assert!(app.contains("prefs.signinAuto ? \"net_route_waits\" : \"net_route_ready_off\""));
    }

    /// 0.9.9 (signinauto.rs): what the window gets in `Prefs` for every combination of the player's choice, «needed» and the
    /// region; the window does not repeat the rule.
    #[test]
    fn signin_auto_in_prefs() {
        use serde_json::json;
        let of = |chosen: bool, always: bool, needed: bool, russia: bool| {
            let s = nick::Settings { signin_chosen: chosen, signin_always: always, signin_needed: needed, ..Default::default() };
            let v = serde_json::to_value(prefs_with(&s, russia)).unwrap();
            (v["signinAuto"].as_bool().unwrap(), v["signinReason"].as_str().unwrap().to_string(), v["signinAlways"].as_bool().unwrap())
        };
        for needed in [false, true] {
            for russia in [false, true] {
                assert_eq!(of(true, true, needed, russia), (true, "chosen".into(), true));
                assert_eq!(of(true, false, needed, russia), (false, "chosen".into(), false), "unticked by the player: off");
                assert_eq!(of(false, true, needed, russia), (true, "chosen".into(), true), "ticked in 0.9.2–0.9.8");
            }
        }
        assert_eq!(of(false, false, true, false), (true, "needed".into(), false));
        assert_eq!(of(false, false, true, true), (true, "needed".into(), false));
        assert_eq!(of(false, false, false, true), (true, "region".into(), false));
        assert_eq!(of(false, false, false, false), (false, "off".into(), false));
        assert_eq!(serde_json::to_value(prefs_with(&nick::Settings::default(), true)).unwrap()["signinReason"], json!("region"));
        // the lines of net-check.log and the report
        let p = prefs_with(&nick::Settings::default(), true);
        assert_eq!(signin_auto_line(&p), "включается сам (ПК в России)");
        let p = prefs_with(&nick::Settings { signin_chosen: true, ..Default::default() }, true);
        assert_eq!(signin_auto_line(&p), "не включается (выбор игрока в настройках)");
        // the box of «Настройки» is the player's choice: set_signin_always marks it so; the rule's own places remember «needed»
        let me = include_str!("lib.rs").replace("\r\n", "\n");
        let set = &me[me.find("fn set_signin_always(").unwrap()..];
        let set = &set[..set.find("\n}\n").unwrap()];
        assert!(set.contains("s.signin_chosen = true;") && set.contains("s.signin_always = on;"));
        let check = &me[me.find("async fn check_network(").unwrap()..];
        let check = &check[..check.find("\n}\n").unwrap()];
        assert!(check.contains("report.plan == \"via\"") && check.contains("mark_signin_needed(&app,"));
        let watch = &me[me.find("fn watch_trap(").unwrap()..];
        let watch = &watch[..watch.find("\n}\n").unwrap()];
        assert_eq!(watch.matches("mark_signin_needed(&app,").count(), 2, "the failed sign-in and the update error");
        assert!(watch.contains("if !via && !refused {"));
    }

    /// 0.9.9: the next relay after a failed sign-in through the COLDZ server: the others, in order after the one in use.
    #[test]
    fn relays_after_the_one_in_use() {
        let t = |a: &str| signin::Tunnel { address: a.into(), sha256: String::new() };
        let all = vec![t("a:1"), t("b:2"), t("c:3")];
        let addr = |v: Vec<signin::Tunnel>| v.into_iter().map(|t| t.address).collect::<Vec<_>>();
        assert_eq!(addr(relays_after(&all, "a:1")), ["b:2", "c:3"]);
        assert_eq!(addr(relays_after(&all, "b:2")), ["c:3", "a:1"]);
        assert_eq!(addr(relays_after(&all, "c:3")), ["a:1", "b:2"]);
        // the one in use is not in the list (news.json changed): all of them, from the start
        assert_eq!(addr(relays_after(&all, "z:9")), ["a:1", "b:2", "c:3"]);
        assert!(relays_after(&all[..1], "a:1").is_empty());
        assert!(relays_after(&[], "a:1").is_empty());
    }

    /// 0.9.9 (Alexander 18.12: «всё, что сейчас кнопки и галочки, должно происходить само»): FiveM's failed sign-in and a join
    /// that did not start are retried by the launcher itself; the texts on 4 languages, neutral words.
    #[test]
    fn auto_retry_in_the_window() {
        let i18n = include_str!("../../ui/i18n.js");
        let app = include_str!("../../ui/app.js").replace("\r\n", "\n");
        let html = include_str!("../../ui/index.html");
        for key in ["authfail_retry", "authfail_retry_via", "authfail_gave_up", "idle_resend", "pref_signin_auto", "wizard_net_auto"] {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.starts_with(&format!("    {key}: \""))).collect();
            assert_eq!(lines.len(), 4, "{key}");
            for l in lines {
                let low = l.to_lowercase();
                for bad in ["—", "rockstar", "обход", "vpn", "маршрут", "релей", "http", "галочк", "zapret"] {
                    assert!(!low.contains(bad), "{key}: {l}");
                }
            }
            assert!(app.contains(&format!("\"{key}\"")), "{key} is used");
        }
        // nothing in the window asks to tick the box any more
        for l in i18n.lines().filter(|l| l.starts_with("    ") && l.contains(": \"")) {
            let low = l.to_lowercase();
            assert!(!low.contains("поставьте галочку") && !low.contains("включите галочку"), "{l}");
        }
        // the box shows what «Играть» does; one line under it: by itself, or the hint of 0.9.2
        assert!(html.contains("<small id=\"pref-signin-hint\"></small>") && !html.contains("data-i18n=\"pref_signin_hint\""));
        assert!(app.contains("$(\"pref-signin\").checked = !!prefs.signinAuto;"));
        assert!(app.contains("t(byRule ? \"pref_signin_auto\" : \"pref_signin_hint\")"));
        // «Играть»: the rule is asked fresh, and only for a FiveM about to start
        let play = &app[app.find("async function play(opts)").unwrap()..];
        let at = |what: &str| play.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("prefs = (await invoke(\"get_prefs\")") < at("if (prefs.signinAuto && !signinActive() && !without"));
        // the count is cleared only by the player's own «Играть»
        assert!(play.contains("if (!(opts && opts.auto)) trapAuto = 0;"));
        assert_eq!(app.matches("trapAuto = 0").count(), 2, "the declaration and the player's «Играть»");
        // the failed sign-in: the card only for «refused» and after the last try; else close, wait, the relay, «Играть»
        let fail = &app[app.find("function onFivemSigninFail(p)").unwrap()..];
        let fail = &fail[..fail.find("\n  }\n").unwrap()];
        let at = |what: &str| fail.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("p.refused") < at("trapAuto >= max") && at("trapAuto >= max") < at("trapAuto += 1;") && at("trapAuto += 1;") < at("retrySignin("));
        let retry = &app[app.find("async function retrySignin(").unwrap()..];
        let retry = &retry[..retry.find("\n  }\n").unwrap()];
        let at = |what: &str| retry.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("invoke(\"close_fivem\")") < at("\"fivem_close_failed\""));
        assert!(at("\"fivem_close_failed\"") < at("invoke(\"fivem_state\")"));
        assert!(at("invoke(\"fivem_state\")") < at("invoke(\"signin_retry\""));
        assert!(at("invoke(\"signin_retry\"") < at("play({ auto: true })"));
        assert!(retry.contains("via ? 8000 : 2000"));
        // the join did not start: the link once more first, F8 + connect the second time (or when that could not be done)
        let idle = &app[app.find("async function onFivemIdle(p)").unwrap()..];
        let idle = &idle[..idle.find("\n  }\n").unwrap()];
        assert!(idle.find("invoke(\"resend_link\")").unwrap() < idle.find("\"idle_join\"").unwrap());
        assert!(idle.contains("if (n === 1)") && app.contains("listen(\"fivem-idle\", (e) => onFivemIdle(e.payload))"));
        let me = include_str!("lib.rs").replace("\r\n", "\n");
        assert!(me.contains("idle_app.emit(\"fivem-idle\", IdleEvent { n })"));
        // the link once more goes only into an open FiveM, never starts one
        let resend = &me[me.find("fn resend_link(").unwrap()..];
        let resend = &resend[..resend.find("\n}\n").unwrap()];
        assert!(resend.contains("!= running::Decision::PassLink") && !resend.contains("watch_trap"));
    }

    /// 0.9.9 (Alexander 18.12: «Да, убирай окно», helper.rs, README 9): the Windows permission given once; the window, the
    /// order in `signin_enable`, the flags of main.rs, the uninstaller's hook.
    #[test]
    fn one_windows_permission() {
        let i18n = include_str!("../../ui/i18n.js");
        let app = include_str!("../../ui/app.js").replace("\r\n", "\n");
        let html = include_str!("../../ui/index.html");
        for key in [
            "via_prompt_once", "helper_granted", "helper_not_yet", "helper_off", "helper_remove", "helper_allow", "helper_removing",
            "helper_removed", "helper_remove_cancelled", "helper_remove_failed",
        ] {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.starts_with(&format!("    {key}: \""))).collect();
            assert_eq!(lines.len(), 4, "{key}");
            for l in lines {
                let text = l.split_once(": \"").unwrap().1.to_lowercase();
                for bad in ["—", "rockstar", "обход", "vpn", "маршрут", "релей", "http", "zapret", "uac", "планировщик", "scheduler", "program files", "helper"] {
                    assert!(!text.contains(bad), "{key}: {l}");
                }
            }
            assert!(app.contains(&format!("\"{key}\"")) || app.contains(&format!("\"via_\" + viaStep")), "{key} is used");
        }
        assert!(html.contains("id=\"helper-row\"") && html.contains("id=\"btn-helper-remove\""));
        assert!(app.contains("invoke(\"helper_info\")") && app.contains("invoke(\"helper_remove\")") && app.contains("invoke(\"helper_allow\")"));
        assert!(app.contains("[\"connect\", \"prompt\", \"prompt_once\", \"cleanup\"]"));
        assert!(app.contains("listen(\"helper-changed\""));
        // «Играть»: the task first; its error, and the prompt as before (with the install when this PC may have it)
        let me = include_str!("lib.rs").replace("\r\n", "\n");
        let enable = &me[me.find("async fn signin_enable(").unwrap()..];
        let enable = &enable[..enable.find("\n}\n").unwrap()];
        let at = |what: &str| enable.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("start_forwarder(") < at("let way = helper_way();"));
        assert!(at("let way = helper_way();") < at("signin_by_task(&app, &setup, ip, &hosts)"));
        assert!(at("signin_by_task(&app, &setup, ip, &hosts)") < at("app.emit(\"signin-step\", if install"));
        assert!(enable.contains("let install = way == helper::Way::PromptInstall && !helper_off;"));
        assert!(enable.contains("hosts::request_guarded(&block, &work, owner, install)"));
        // what the task wrote is checked against what the launcher uses
        let by_task = &me[me.find("async fn signin_by_task(").unwrap()..];
        assert!(by_task[..by_task.find("\n}\n").unwrap()].contains("!hosts_differ(&names, hosts)"));
        for cmd in ["helper_info,", "helper_remove,", "helper_allow,"] {
            assert!(me.contains(&format!("            {cmd}\n")), "{cmd}");
        }
        // the flags come before Tauri (the single-instance plugin would hand them to the running launcher)
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for flag in ["\"--coldz-task\"", "\"--coldz-uninstall\"", "\"--coldz-helper-remove\""] {
            assert!(main.find(flag).unwrap() < main.find("coldz_launcher_lib::run()").unwrap(), "{flag}");
        }
        // the task's words are looked at first and only as the first argument: `$(Arg0)` is chosen by the caller, a
        // `--coldz-hosts` or `--coldz-net` in it must not reach the other elevated entries
        assert!(main.contains("if args.get(1).map(String::as_str) == Some(\"--coldz-task\") {"));
        assert!(main.find("Some(\"--coldz-task\")").unwrap() < main.find("\"--coldz-hosts\"").unwrap());
        assert!(main.find("Some(\"--coldz-task\")").unwrap() < main.find("\"--coldz-net\"").unwrap());
        assert!(!main.contains("position(|a| a == \"--coldz-task\")"));
        // the install flag only as the last of exactly six words after --coldz-hosts
        assert!(me.contains("Some(w) if args.len() == 6 && args[5] == \"--coldz-install\""));
        assert!(me.contains("Some(w) if args.len() == 5 => hosts::guard(file, &w),"));
        // the uninstaller takes the permission back, an update does not
        let conf = include_str!("../tauri.conf.json");
        assert!(conf.contains("\"installMode\": \"currentUser\"") && conf.contains("\"installerHooks\": \"./windows/hooks.nsh\""));
        let hook = include_str!("../windows/hooks.nsh");
        assert!(hook.contains("!macro NSIS_HOOK_PREUNINSTALL") && hook.contains("${If} $UpdateMode <> 1"));
        assert!(hook.contains("ExecWait '\"$INSTDIR\\${MAINBINARYNAME}.exe\" --coldz-helper-remove'"));
        let a = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let missing = "Z:\\nothing\\block.txt";
        assert_eq!(hosts_main(&a(&[missing, "--coldz-watch", "4242424", "1", "0123456789abcdef0123456789abcdef", "--coldz-other"])), 2);
        assert_eq!(hosts_main(&a(&[missing, "--coldz-watch", "4242424", "1", "0123456789abcdef0123456789abcdef", "x", "--coldz-install"])), 2);
        assert_eq!(task_main(&a(&["on", "1"])), 2);
    }

    /// 0.9.9 (Alexander 18.12): «Нет» to the Windows prompt while the launcher's rule turned the sign-in on: no prompt by
    /// itself until the launcher closes, a line under «Играть»; FiveM's failed sign-in: the card at once, no automatic tries.
    #[test]
    fn uac_no_under_the_rule() {
        let i18n = include_str!("../../ui/i18n.js");
        let app = include_str!("../../ui/app.js").replace("\r\n", "\n");
        for key in ["uac_declined", "authfail_uac"] {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.starts_with(&format!("    {key}: \""))).collect();
            assert_eq!(lines.len(), 4, "{key}");
            for l in lines {
                let low = l.to_lowercase();
                for bad in ["—", "rockstar", "обход", "vpn", "маршрут", "релей", "http", "галочк", "zapret", "uac"] {
                    assert!(!low.split_once(": \"").unwrap().1.contains(bad), "{key}: {l}");
                }
            }
            assert!(app.contains(&format!("\"{key}\"")), "{key} is used");
        }
        // remembered in the window only: a new launcher asks again
        assert!(app.contains("let uacDeclined = !window.__TAURI__ && new URLSearchParams(location.search).get(\"uac\") === \"no\";"));
        assert!(app.contains("let uacOnce = false;"));
        // «Играть»: only the rule's prompt (region, needed) is held back; the plan via above it asks as before
        let play = &app[app.find("async function play(opts)").unwrap()..];
        let play = &play[..play.find("\n  }\n").unwrap()];
        let at = |what: &str| play.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(play.contains("const byRule = prefs.signinReason === \"region\" || prefs.signinReason === \"needed\";"));
        assert!(at("netRes.plan === \"via\"") < at("const byRule"));
        let rule = &play[at("if (prefs.signinAuto && !signinActive() && !without")..];
        let rule = &rule[..rule.find("\n    }\n").unwrap()];
        let at = |what: &str| rule.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("if (byRule && uacDeclined && !(manual && uacOnce))") < at("const error = await connectVia();"));
        assert!(at("if (manual) uacOnce = false;") < at("const error = await connectVia();"));
        assert!(at("const error = await connectVia();") < at("if (error === \"via_cancelled\" && byRule)"));
        assert!(at("if (error === \"via_cancelled\" && byRule)") < at("uacDeclined = true;"));
        assert_eq!(rule.matches("\"uac_declined\"").count(), 2);
        // FiveM could not sign in after «Нет»: the card at once (not «refused»: his own box; not via: the route is on)
        let fail = &app[app.find("function onFivemSigninFail(p)").unwrap()..];
        let fail = &fail[..fail.find("\n  }\n").unwrap()];
        let at = |what: &str| fail.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("p.refused") < at("if (!via && uacDeclined)") && at("if (!via && uacDeclined)") < at("trapAuto >= max"));
        assert!(at("authFailMode = \"uac\";") < at("uacOnce = true;"));
        // its button: FiveM closed, «Играть» asks Windows once more; the box in «Настройки» stays as it was
        let go = &app[app.find("async function authFailGo()").unwrap()..];
        let go = &go[..go.find("\n  }\n").unwrap()];
        assert!(go.contains("if (authFailMode === \"ask\") await setSigninAlways(true, true);\n    else uacOnce = true;"));
        assert!(go.contains("if (!busy) play();"));
        // his own click on the box: his choice from now on
        let set = &app[app.find("async function setSigninAlways(on, later)").unwrap()..];
        assert!(set[..set.find("\n  }\n").unwrap()].contains("uacDeclined = false;"));
    }

    /// 0.5.7 (Alexander 23.11): «Играть» decides by itself, the window asks nothing; one button in the card; the words.
    #[test]
    fn no_questions_in_the_window() {
        let i18n = include_str!("../../ui/i18n.js");
        let app = include_str!("../../ui/app.js");
        let html = include_str!("../../ui/index.html");
        // every text of the window: (key, text)
        let texts: Vec<(&str, &str)> = i18n
            .lines()
            .filter_map(|l| l.strip_prefix("    "))
            .filter_map(|l| l.split_once(": \""))
            .filter(|(k, _)| k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
            .collect();
        assert!(texts.len() > 400, "{}", texts.len());
        let count = |key: &str| texts.iter().filter(|(k, _)| *k == key).count();

        // the old buttons and their texts are gone
        for key in ["signin_on", "signin_off", "signin_working", "net_signin", "net_signin_short", "net_signin_note", "svc_signin_route", "net_retry", "play_anyway"] {
            assert_eq!(count(key), 0, "{key}");
            assert!(!app.contains(&format!("\"{key}\"")) && !html.contains(&format!("\"{key}\"")), "{key}");
        }
        for id in ["btn-net-signin", "btn-net-play", "btn-net-recheck"] {
            assert!(!html.contains(id) && !app.contains(id), "{id}");
        }
        // one main button and «Закрыть»; the list is closed until «Подробнее»
        let card = &html[html.find("id=\"net\"").unwrap()..html.find("id=\"restart\"").unwrap()];
        assert_eq!(card.matches("class=\"btn").count(), 2, "{card}");
        assert_eq!(card.matches("btn--accent").count(), 1);
        assert!(card.contains("<div id=\"net-more\" hidden>") && card.find("net-more").unwrap() < card.find("net-list").unwrap());
        assert!(card.contains("id=\"btn-net-without\" hidden"));

        // the new texts, on 4 languages; every key the page asks for exists
        let new = [
            "via_button", "via_connect", "via_prompt", "via_cleanup", "launched_via", "via_cancelled", "via_port_busy", "via_failed",
            "via_no_route", "via_bad", "net_via", "net_via_short", "net_via_on", "net_noroute_short", "net_proxy", "net_proxy_short",
            "net_details_hide", "net_recheck", "try_again", "play_without", "play_now", "svc_via", "via_note", "via_off", "via_stopping",
            "via_off_failed", "via_stopping_ask",
        ];
        for key in new {
            assert_eq!(count(key), 4, "{key}");
            assert!(app.contains(key) || html.contains(key) || key.starts_with("via_"), "{key} is used");
        }
        for part in html.split("data-i18n").skip(1) {
            let key = part.split('"').nth(1).unwrap();
            assert_eq!(count(key), 4, "{key} in index.html");
        }
        // the words: the sign-in is «Вход в FiveM», no company name, no routes and relays, no long dashes
        for (key, text) in &texts {
            assert!(!text.contains("Rockstar"), "{key}: {text}");
            assert!(!text.contains('—'), "{key}: {text}");
            let low = text.to_lowercase();
            for word in low.split(|c: char| !c.is_alphabetic()) {
                assert!(!["route", "routes", "relay", "ruta", "rutas", "rota", "rotas"].contains(&word), "{key}: {text}");
            }
            // 5.12 Александр (прямое слово, docs/ПРАВИЛА.md): одна плитка главной «Обход блокировок / как VPN», только её
            // два ключа; остальные тексты окна как были
            let owner_tile = ["card_net", "card_net_d"].contains(key);
            assert!(!low.contains("маршрут") && !low.contains("релей") && (owner_tile || !low.contains("обход")), "{key}: {text}");
            // VPN: only in the connection card (docs/ПРАВИЛА.md)
            // 0.7.3 (Александр 01.12): и в предупреждении перед помощью со связью: что будет выгружено
            assert_eq!(low.contains("vpn"), ["via_no_route", "net_proxy", "conflicts_text", "conflicts_none", "conflicts_note", "conflict_vpn", "card_net_d"].contains(key), "{key}: {text}");
            assert!(!low.contains("http"), "{key}: {text}");
        }
        // the owner's tile (5.12): its two keys only on that tile of the main screen, nowhere else in the window
        for key in ["card_net", "card_net_d"] {
            assert_eq!(html.matches(&format!("data-i18n=\"{key}\"")).count(), 1, "{key}");
            assert!(!app.contains(&format!("\"{key}\"")), "{key}");
        }
        let tile = &html[..html.find("data-i18n=\"card_net\"").unwrap()];
        assert!(tile[tile.rfind("<button").unwrap()..].starts_with("<button class=\"tile t-net\" data-open=\"net\">"), "the tile opens the connection check");
        // the required line of the FiveM license stays
        assert!(html.contains("COLDZ IS NOT APPROVED, SPONSORED, OR ENDORSED BY ROCKSTAR GAMES."));

        // «Играть»: the check, then (by itself) the sign-in through the COLDZ server, then FiveM
        let at = |what: &str| app.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("netRes.plan === \"via\"") < at("const error = await connectVia();"));
        assert!(at("const error = await connectVia();") < at("await invoke(\"play\")"));
        assert!(at("invoke(\"fivem_state\")") < at("const error = await connectVia();"));
        // every answer of signin_enable and every plan has its text; every step of `signin-step` its line
        for code in ["cancelled", "port_busy", "no_route", "no_setup"] {
            assert!(app.contains(&format!("{code}: \"via_")), "{code}");
        }
        for plan in ["offline", "server", "cfx", "noroute", "via_bad", "proxy", "via"] {
            assert!(app.contains(&format!("{plan}: \"")), "{plan}");
        }
        for step in ["connect", "prompt", "cleanup"] {
            assert_eq!(count(&format!("via_{step}")), 4, "{step}");
        }
    }

    /// 0.5.7: (б) and (д) of the brief with fakes: the sign-in hosts do not answer (nobody listens), the relay is a real TLS
    /// relay with the pinned test certificate, alive or dead.
    #[test]
    fn sign_in_check_with_fakes() {
        tunnel::tests::rt().block_on(async {
            let closed = {
                let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                l.local_addr().unwrap().port()
            };
            let acc = tunnel::tests::acceptor();
            let (relay, task) = tunnel::tests::relay(move |outer| tunnel::tests::cfx_like(acc.clone(), outer, 70 * 1024)).await;
            let pin = tunnel::tests::hex(&tunnel::fingerprint(tunnel::tests::CERT));
            let setup = |relays: Vec<String>| {
                signin::clean(&signin::Setup {
                    groups: vec![signin::Group {
                        id: "rockstar".into(),
                        check: vec![format!("https://127.0.0.1:{closed}/")],
                        hosts: vec!["scui.rockstargames.com".into()],
                    }],
                    tunnels: relays.into_iter().map(|address| signin::Tunnel { address, sha256: pin.clone() }).collect(),
                    rescue: None,
                })
            };
            let report = |s: Option<netcheck::SigninReport>| {
                let mut r = netcheck::Report {
                    verdict: "ok",
                    blocking: false,
                    services: vec![],
                    server: Some(true),
                    reserve: Some(true),
                    route: Some("main"),
                    signin: s,
                    pings: vec![],
                    proxy: false,
                    plan: "",
                    ms: 1,
                };
                r.plan = netcheck::plan(&r);
                r
            };
            // (б) the first relay is dead, the second one carries data: «Играть» goes through it
            let both = setup(vec!["127.0.0.1:1".into(), relay.clone()]);
            let r = report(signin_check_of(&both).await);
            let s = r.signin.as_ref().unwrap();
            assert!(s.blocked && !s.active, "{s:?}");
            assert_eq!((s.tunnel.as_ref().map(|t| (t.ok, t.index)), r.plan), (Some((true, 2)), "via"), "{s:?}");
            assert_eq!(pick_tunnel(&both).await.map(|t| t.address), Some(relay));
            // 0.5.7: any address of any group: the first one answers, the second does not (the case of 23.11: the sign-in answers,
            // a service after it does not); the addresses of these fakes are plain http, so they skip `clean`
            use netcheck::tests::{fake, Fake};
            let url = |port: u16| format!("http://127.0.0.1:{port}/");
            let group = |id: &str, ports: &[u16]| signin::Group {
                id: id.into(),
                check: ports.iter().map(|p| url(*p)).collect(),
                hosts: vec![format!("{id}.example")],
            };
            let tunnels = both.tunnels.clone();
            let ask = |groups: Vec<signin::Group>| {
                let s = signin::Setup { groups, tunnels: tunnels.clone(), rescue: None };
                async move { (signin_check_of(&s).await.unwrap(), s) }
            };
            let (small, big) = (fake(Fake::Answer(403, 1233)).await, fake(Fake::Answer(200, 300_000)).await);
            let (s, _) = ask(vec![group("rockstar", &[small, small]), group("cfx", &[small, big])]).await;
            assert!(!s.blocked, "{s:?}");
            // of a big answer no more than 64 KB (and the piece it ends in) is read
            let read = s.groups[1].checks[1].bytes;
            assert!(read >= netcheck::VOLUME_BYTES && read < 300_000, "{read}");
            let (s, _) = ask(vec![group("rockstar", &[small, small, closed]), group("cfx", &[small])]).await;
            assert!(s.blocked, "{s:?}");
            assert_eq!(s.groups.iter().map(|g| g.ok).collect::<Vec<_>>(), [false, true]);
            // «only Cfx is cut»: the second group alone, by its second address
            let (s, setup2) = ask(vec![group("rockstar", &[small]), group("cfx", &[small, closed])]).await;
            assert_eq!((s.blocked, s.groups[0].ok, s.groups[1].ok), (true, true, false), "{s:?}");
            assert_eq!(report(Some(s)).plan, "via");
            // ... and then every host of both groups goes through the COLDZ server
            assert_eq!(signin::all_hosts(&setup2), ["rockstar.example", "cfx.example"]);
            // the «16 KB» cut: a big answer stops after 16 KB
            let cut16 = fake(Fake::Stall(99_000, 16 * 1024)).await;
            let (s, _) = ask(vec![group("rockstar", &[small, cut16])]).await;
            assert_eq!((s.blocked, s.groups[0].problem, s.groups[0].checks[1].bytes), (true, Some("slow"), 16 * 1024), "{s:?}");

            // (д) nobody answers
            task.abort();
            let dead = setup(vec!["127.0.0.1:1".into()]);
            let r = report(signin_check_of(&dead).await);
            assert_eq!(r.plan, "noroute", "{:?}", r.signin);
            assert_eq!(pick_tunnel(&dead).await, None);
            // no setup at all: nothing is asked
            assert!(signin_check_of(&signin::Setup::default()).await.is_none());
        });
    }

    /// 0.5.7: while the route is on, only what it carries is asked through it.
    #[test]
    fn checks_while_the_route_is_on() {
        let setup = config().signin.clone();
        let all: usize = setup.groups.iter().map(|g| g.check.len()).sum();
        assert_eq!(checks_to_ask(&setup, None).len(), all);
        assert_eq!(checks_to_ask(&setup, Some(&signin::all_hosts(&setup))).len(), all, "every check host is in its group's hosts");
        // a block of an older launcher: only the Rockstar sign-in page
        let old = checks_to_ask(&setup, Some(&["scui.rockstargames.com".to_string()]));
        let rockstar: Vec<&str> = old.iter().filter(|(i, _)| *i == 0).map(|(_, u)| u.as_str()).collect();
        assert_eq!(rockstar, ["https://scui.rockstargames.com/"]);
        assert_eq!(old.iter().filter(|(i, _)| *i == 1).count(), setup.groups[1].check.len());
        // the two groups of 0.5.7 stay in the built-in config (Alexander 23.11: news.json gets them back with the release)
        assert_eq!(setup.groups.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["rockstar", "cfx"]);
        // 0.9.7 (15.12): Cfx.re is switched off in the built-in setup too (`"check": []`, as in news.json since 8.12 and
        // cnl since 15.12): a launcher that never got news.json sends only the Rockstar sign-in through the relay
        let on: Vec<signin::Group> = setup.groups.iter().filter(|g| !g.check.is_empty()).cloned().collect();
        let cleaned = signin::clean(&setup);
        assert_eq!((&cleaned.groups, &cleaned.tunnels), (&on, &setup.tunnels), "nothing else in the built-in setup is dropped");
        assert_eq!(cleaned.groups.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["rockstar"]);
    }

    /// 0.9.2: the sign-in setup of news.json is taken whole (a typo there would silently drop a relay or a host), the
    /// relay in the network of the game server comes first, the raw entrance only in the built-in list and after the TLS
    /// ones (a launcher before 0.9.2 drops an entry without a pin, so news.json gets it only with the release).
    #[test]
    fn news_signin_is_taken_whole() {
        let news: serde_json::Value = serde_json::from_str(include_str!("../../news/news.json")).unwrap();
        let setup: signin::Setup = serde_json::from_value(news["signin"].clone()).unwrap();
        // 8.12: a group can be switched off in news.json by `"check": []` (cfx: a player behind an allow-list gets Cfx.re
        // straight, but through the relay FiveM's TLS to lambda and gss waited two minutes). Every launcher since 0.4.0
        // drops a group without checks in `clean`: none of its names reaches the hosts file. Nothing else is dropped.
        let on: Vec<signin::Group> = setup.groups.iter().filter(|g| !g.check.is_empty()).cloned().collect();
        let cleaned = signin::clean(&setup);
        assert_eq!((&cleaned.groups, &cleaned.tunnels), (&on, &setup.tunnels), "nothing else in news.json signin is dropped");
        for off in setup.groups.iter().filter(|g| g.check.is_empty()) {
            assert!(off.hosts.iter().all(|h| !signin::all_hosts(&cleaned).contains(h)), "{} is off, its names stay out", off.id);
        }
        assert!(!cleaned.groups.is_empty(), "at least one group goes through the relay");
        // 8.12: only cnl.cfx-services.net of Cfx.re went through the relay (adhesive closes the game when its long connection
        // dies); its group comes before the switched-off cfx: `clean` counts the names of a dropped group against the cap too.
        // 15.12: cnl is switched off as well. The relay's log against the server's log of leaves, 8-15.12: 172 of 183
        // «Early-exit trap» were players whose cnl went through the relay (42 % of their leaves, 1.4 % of the others')
        assert_eq!(signin::all_hosts(&cleaned).iter().filter(|h| !h.ends_with(".rockstargames.com") && *h != "s.rsg.sc" && !h.ends_with(".akamaized.net")).count(), 0, "only the Rockstar sign-in goes through the relay");
        assert_eq!(setup.groups.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["rockstar", "cnl", "cfx"]);
        assert!(signin::all_hosts(&setup).len() <= signin::MAX_HOSTS);
        // 8.12: more than 40 names; a launcher before 0.9.2 takes the first 40 in group order: the check hosts must be among them
        let first: Vec<String> = signin::all_hosts(&setup).into_iter().take(40).collect();
        for c in setup.groups.iter().flat_map(|g| g.check.iter()) {
            let host = reqwest::Url::parse(c).unwrap().host_str().unwrap().to_string();
            assert!(first.contains(&host), "{host} is past the first 40 names");
        }
        assert_eq!(checks_to_ask(&setup, Some(&signin::all_hosts(&setup))).len(), checks_to_ask(&setup, None).len());
        assert_eq!(setup.tunnels[0].address, "92.118.11.80:8443");
        let built_in = config().signin.clone();
        assert_eq!(built_in.tunnels[0].address, "92.118.11.80:8443");
        let raw: Vec<&str> = built_in.tunnels.iter().filter(|t| t.sha256.is_empty()).map(|t| t.address.as_str()).collect();
        assert_eq!(raw, ["92.118.11.80:8442"]);
        assert!(built_in.tunnels.last().unwrap().sha256.is_empty(), "the raw entrance is the last resort");
        // 8.12: the same names, the groups may differ (news.json moves names between groups faster than a release)
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        assert_eq!(sorted(signin::all_hosts(&built_in)), sorted(signin::all_hosts(&setup)), "the built-in names are those of news.json");
        // 0.9.7: and the same names are on: a launcher that never got news.json must not send Cfx.re through the relay
        assert_eq!(sorted(signin::all_hosts(&signin::clean(&built_in))), sorted(signin::all_hosts(&cleaned)), "the built-in names in use are those of news.json");
    }

    /// 0.9.8 (15.12.2026, a player's video): FiveM's update storage is reset by the provider, everything else answers: the
    /// relay carries that one name more, for this player only, and not a name of the Cfx.re sign-in with it.
    #[test]
    fn a_cut_update_storage_goes_through_the_relay() {
        const UPDATE: &str = "cfx-content.akamaized.net";
        let news: serde_json::Value = serde_json::from_str(include_str!("../../news/news.json")).unwrap();
        let mut setup: signin::Setup = serde_json::from_value(news["signin"].clone()).unwrap();
        if setup.rescue.is_none() {
            setup.rescue = config().signin.rescue.clone();
        }
        let setup = signin::clean(&setup);
        assert_eq!(signin::rescue_hosts(&setup), [UPDATE], "never cnl, lambda or policy: through the relay FiveM closes the game");
        // nobody gets it unasked
        let usual = signin::all_hosts(&setup);
        assert!(!usual.contains(&UPDATE.to_string()));
        let none: Vec<String> = Vec::new();
        assert!(signin::rescued_names(&setup, &none, &usual).is_empty());
        assert!(signin::rescued_names(&setup, &["lambda.fivem.net".to_string()], &none).is_empty());

        let probe = |id: &'static str, host: &str, ok: bool| netcheck::Probe {
            id,
            host: host.into(),
            ok,
            problem: (!ok).then_some("tls"),
            status: ok.then_some(200),
            bytes: 0,
            ms: 5,
            critical: true,
            flaky: false,
        };
        let cut = [probe("update", UPDATE, false), probe("auth", "lambda.fivem.net", true)];
        let names = signin::rescued_names(&setup, &netcheck::cut_hosts(&cut), &none);
        assert_eq!(names, [UPDATE]);
        assert_eq!(netcheck::rescue_needed(&cut, &names, &none), [UPDATE]);
        // the route is on without it (it was cut later): still needed
        assert_eq!(netcheck::rescue_needed(&cut, &names, &usual), [UPDATE]);
        // carried: it answers through the relay and stays in the list; silent through the relay too: nothing more to offer
        let mut with = usual.clone();
        with.push(UPDATE.into());
        let fine = [probe("update", UPDATE, true)];
        assert_eq!(signin::rescued_names(&setup, &netcheck::cut_hosts(&fine), &with), [UPDATE]);
        assert!(netcheck::rescue_needed(&fine, &names, &with).is_empty());
        assert!(netcheck::rescue_needed(&cut, &names, &with).is_empty());
        // it answers now and then: FiveM asks once, so it is needed just the same
        let flaky = [netcheck::Probe { flaky: true, ..probe("update", UPDATE, true) }];
        assert_eq!(signin::rescued_names(&setup, &netcheck::cut_hosts(&flaky), &none), [UPDATE]);
        assert_eq!(netcheck::rescue_needed(&flaky, &names, &none), [UPDATE]);
        // the license is cut as well: the relay does not carry it, no Windows prompt for nothing
        let both = [probe("update", UPDATE, false), probe("auth", "lambda.fivem.net", false)];
        assert!(netcheck::rescue_needed(&both, &names, &none).is_empty());

        // news.json can switch it off, and cannot put nonsense into the hosts file
        let off = signin::clean(&signin::Setup { rescue: Some(vec![]), ..setup.clone() });
        assert!(signin::rescued_names(&off, &[UPDATE.to_string()], &none).is_empty());
        let odd = signin::Group { id: "x".into(), check: vec![], hosts: vec!["bad host".into(), "signin.rockstargames.com".into()] };
        assert_eq!(signin::clean(&signin::Setup { rescue: Some(vec![odd]), ..setup.clone() }).rescue, Some(vec![]));
    }

    /// 0.9.7: the route is on with the names of an older news.json.
    #[test]
    fn a_changed_list_of_names_is_seen() {
        let v = |a: &[&str]| a.iter().map(|h| h.to_string()).collect::<Vec<String>>();
        assert!(!hosts_differ(&v(&["a.b", "c.d"]), &v(&["c.d", "a.b"])), "the order does not matter");
        assert!(!hosts_differ(&v(&["a.b", "a.b"]), &v(&["a.b"])), "nor does a repeated name");
        assert!(hosts_differ(&v(&["a.b", "cnl.cfx-services.net"]), &v(&["a.b"])), "a name taken out of news.json");
        assert!(hosts_differ(&v(&["a.b"]), &v(&["a.b", "c.d"])), "a name added to news.json");
        assert!(hosts_differ(&v(&["a.b"]), &v(&[])));
    }

    /// 0.5.7: what the elevated copy accepts on its command line (the rest: hosts.rs).
    #[test]
    fn elevated_copy_arguments() {
        let run = |list: &[&str]| hosts_main(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let missing = "C:\\coldz-no-such-file.txt";
        assert_eq!(run(&[]), 2);
        assert_eq!(run(&[missing]), 2);
        assert_eq!(run(&[missing, "--something"]), 2);
        assert_eq!(run(&[missing, "--coldz-watch"]), 2);
        assert_eq!(run(&[missing, "--coldz-watch", "4242424", "1", "0123456789abcdef0123456789abcdef"]), 2);
        assert_eq!(run(&[missing, "--coldz-watch", "x", "1", "0123456789abcdef0123456789abcdef"]), 2);
    }

    /// 0.5.7: `proxyCheck`: built in, and from news.json.
    #[test]
    fn proxy_check_in_the_config() {
        let built_in = &config().proxy_check;
        assert_eq!((built_in.max_ms, built_in.min_places), (3, 2));
        let places: std::collections::BTreeSet<&String> = built_in.places.values().collect();
        assert!(places.len() >= 2);
        // the addresses are the ones the launcher pings: the main server and the reserve routes of news.json
        let news: serde_json::Value = serde_json::from_str(include_str!("../../news/news.json")).unwrap();
        let mut ours: Vec<String> = vec![news["serverAddress"].as_str().unwrap().to_string()];
        ours.extend(config().relays.iter().cloned());
        for a in &ours {
            assert!(built_in.places.contains_key(a), "{a}");
        }
        let other: netcheck::ProxyCheck = serde_json::from_value(serde_json::json!({ "maxMs": 0 })).unwrap();
        assert_eq!((other.max_ms, other.places.len()), (0, 0));
    }

    #[test]
    fn nick_goes_to_the_server_as_json() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (url, server) = fake_server(200, r#"{"ok":true,"nick":"Снег"}"#).await;
            let res = post_nick(&url, "Снег", "abc123").await;
            let req = server.await.unwrap();
            assert_eq!(res, nick::NickResult { status: "ok", nick: "Снег".into(), reason: None });
            assert!(req.starts_with("POST /z_menu/nick HTTP/1.1"), "{req}");
            let body = &req[req.find("\r\n\r\n").unwrap() + 4..];
            let v: serde_json::Value = serde_json::from_str(body).unwrap();
            assert_eq!(v, serde_json::json!({ "nick": "Снег", "launcher": "abc123" }));

            let (url, server) = fake_server(200, r#"{"ok":false,"reason":"reserved"}"#).await;
            let res = post_nick(&url, "Админ", "abc123").await;
            server.await.unwrap();
            assert_eq!((res.status, res.reason.as_deref()), ("rejected", Some("reserved")));

            let (url, server) = fake_server(429, "Rate limit exceeded.").await;
            let res = post_nick(&url, "x", "abc123").await;
            server.await.unwrap();
            assert_eq!(res.reason.as_deref(), Some("often"));

            // old server without the nick: FXServer answers 404 — FiveM still starts
            let (url, server) = fake_server(404, "Not found.").await;
            assert_eq!(post_nick(&url, "x", "abc123").await.status, "unreachable");
            server.await.unwrap();

            // nobody listens
            let closed = {
                let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                l.local_addr().unwrap().port()
            };
            assert_eq!(post_nick(&nick::endpoint("127.0.0.1", closed), "x", "abc").await.status, "unreachable");
        });
    }

    /// 0.5.0: news.json in the repo is signed with the news key (scripts/sign-news.py): the launcher accepts it; a
    /// changed byte or another key is refused. Fails when news.json was edited without signing it again.
    #[test]
    fn news_signature() {
        let pubkey = &config().news_pubkey;
        assert!(!pubkey.is_empty(), "launcher.config.json newsPubkey");
        let updater_key = include_str!("../tauri.conf.json");
        assert!(!updater_key.contains(pubkey.as_str()), "the news key must not be the updater key");
        let sig = include_str!("../../news/news.json.sig");
        assert!(news_signed(BUNDLED_NEWS.as_bytes(), sig, pubkey), "news/news.json.sig does not match: run python scripts/sign-news.py");
        let mut changed = BUNDLED_NEWS.as_bytes().to_vec();
        let i = changed.iter().position(|b| *b == b'1').unwrap();
        changed[i] = b'2';
        assert!(!news_signed(&changed, sig, pubkey));
        assert!(!news_signed(BUNDLED_NEWS.as_bytes(), "", pubkey));
        assert!(!news_signed(BUNDLED_NEWS.as_bytes(), "bm90IGEgc2lnbmF0dXJl", pubkey));
        // the updater's key does not open the news
        let conf: serde_json::Value = serde_json::from_str(updater_key).unwrap();
        let upd = conf.pointer("/plugins/updater/pubkey").and_then(|k| k.as_str()).unwrap();
        assert!(!news_signed(BUNDLED_NEWS.as_bytes(), sig, upd));
        assert!(check_news(BUNDLED_NEWS.as_bytes().to_vec(), sig, pubkey).is_some());
        assert!(check_news(b"{\"x\":1}".to_vec(), "", "").is_none(), "no items: not news");
        // addresses: GitHub first, coldz.vip after it
        let urls = news_urls();
        assert!(urls[0].starts_with("https://raw.githubusercontent.com/"), "{urls:?}");
        assert!(urls.iter().any(|u| u == "https://coldz.vip/launcher/news.json"), "{urls:?}");
    }

    /// 0.5.0: two addresses: a dead one and a slow good one: the good one wins; a newer signedAt wins over an older
    /// one that came first; a wrong signature never wins.
    #[test]
    fn news_from_the_first_good_address() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _ = rustls::crypto::ring::default_provider().install_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            // serves /news.json and /news.json.sig, after `delay_ms`
            async fn site(body: String, sig: String, delay_ms: u64) -> String {
                let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let port = l.local_addr().unwrap().port();
                tokio::spawn(async move {
                    loop {
                        let Ok((mut c, _)) = l.accept().await else { return };
                        let (body, sig) = (body.clone(), sig.clone());
                        tokio::spawn(async move {
                            let mut buf = vec![0u8; 2048];
                            let n = c.read(&mut buf).await.unwrap_or(0);
                            let req = String::from_utf8_lossy(&buf[..n]).to_string();
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                            let text = if req.starts_with("GET /news.json.sig") { sig } else { body };
                            let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
                            let _ = c.write_all(reply.as_bytes()).await;
                        });
                    }
                });
                format!("http://127.0.0.1:{port}/news.json")
            }
            let dead = "http://127.0.0.1:1/news.json".to_string();
            let a = r#"{"items":[],"signedAt":"2026-11-18T10:00:00Z"}"#.to_string();
            let b = r#"{"items":[],"signedAt":"2026-11-18T12:00:00Z"}"#.to_string();
            // no key: any valid file counts (the signature itself is tested above)
            let slow = site(a.clone(), String::new(), 300).await;
            let got = first_signed(vec![dead.clone(), slow.clone()], String::new()).await.unwrap();
            assert_eq!(got.1, slow);
            let newer_late = site(b.clone(), String::new(), 900).await;
            let older_fast = site(a.clone(), String::new(), 50).await;
            let got = first_signed(vec![older_fast, newer_late.clone()], String::new()).await.unwrap();
            assert_eq!((got.1.as_str(), signed_at(&got.0.value).as_str()), (newer_late.as_str(), "2026-11-18T12:00:00Z"));
            // with the real key: an unsigned copy is not taken
            let unsigned = site(a, "bm90IGEgc2lnbmF0dXJl".into(), 10).await;
            assert!(first_signed(vec![unsigned, dead], config().news_pubkey.clone()).await.is_none());
        });
    }

    /// 0.9.0: the wizard opens by itself only for a launcher that never pressed «Играть» and did not go through it.
    #[test]
    fn the_wizard_only_on_the_first_run() {
        assert!(wizard_first(&nick::Settings::default()));
        assert!(!wizard_first(&nick::Settings { wizard_done: true, ..Default::default() }));
        // an update from 0.8: «Играть» was pressed (a nick or the route remembered)
        assert!(!wizard_first(&nick::Settings { nick: "Снег".into(), ..Default::default() }));
        assert!(!wizard_first(&nick::Settings { last_route: "203.0.113.10:30120".into(), ..Default::default() }));
        // settings.json of 0.8.x has no wizardDone: read as false, the other fields decide
        let old: nick::Settings = serde_json::from_str(r#"{"nick":"Снег","launcherId":"abc","lastRoute":"x"}"#).unwrap();
        assert!(!old.wizard_done && !wizard_first(&old));
        // no FiveM, no GTA 5 known: nothing found, nothing made up
        let none = FivemInfo { installed: false, path: None, found_by: None };
        let _ = wizard_gta(&none);
    }

    /// 0.5.0: the server's answers about the restart (0.5.3: the online graph is gone).
    #[test]
    fn restart_and_online_from_the_server() {
        let v = serde_json::json!({ "ok": true, "now": 1_000_000, "step": 300, "max": 48, "restartAt": 1_000_420,
            "points": [[999_600, 5], [999_900, 7], ["x", 1], [999_950]] });
        let i = parse_online(&v).unwrap();
        assert_eq!(i.restart_in, Some(420));
        // no restart, or one in the past (the server clock decides, not the PC)
        assert_eq!(parse_online(&serde_json::json!({ "ok": true, "now": 10, "restartAt": 0, "points": [] })).unwrap().restart_in, None);
        assert_eq!(parse_online(&serde_json::json!({ "ok": true, "now": 10, "restartAt": 5 })).unwrap().restart_in, None);
        assert_eq!(parse_online(&serde_json::json!({ "ok": false })), None);
        // FXServer 404 body and the like
        assert_eq!(parse_online(&serde_json::json!({ "error": "not found" })), None);
        // 0.9.0: the server's line under the status, alive by the server clock, no control characters
        let n = parse_online(&serde_json::json!({ "ok": true, "now": 100, "notice": { "text": " Техработы
до 18:00 ", "until": 700 } })).unwrap();
        assert_eq!((n.notice.as_deref(), n.notice_left), (Some("Техработы до 18:00"), Some(600)));
        assert_eq!(serde_json::to_value(&n).unwrap()["noticeLeft"], 600);
        assert_eq!(parse_online(&serde_json::json!({ "ok": true, "now": 100, "notice": { "text": "x", "until": 100 } })).unwrap().notice, None);
        assert_eq!(parse_online(&serde_json::json!({ "ok": true, "now": 100, "notice": { "text": "", "until": 900 } })).unwrap().notice, None);
        assert!(serde_json::to_value(parse_online(&serde_json::json!({ "ok": true, "now": 1 })).unwrap()).unwrap().get("notice").is_none());
        let long = parse_online(&serde_json::json!({ "ok": true, "now": 1, "notice": { "text": "щ".repeat(300), "until": 99 } })).unwrap();
        assert_eq!(long.notice.unwrap().chars().count(), 120);
        // the older server: /info.json vars (FXServer gives every var as a string)
        let info = serde_json::json!({ "vars": { "coldz_restart_at": "1000120", "sv_maxClients": "48" } });
        assert_eq!(parse_info_restart(&info, 1_000_000), Some(120));
        assert_eq!(parse_info_restart(&serde_json::json!({ "vars": { "coldz_restart_at": "0" } }), 1_000_000), None);
        assert_eq!(parse_info_restart(&serde_json::json!({ "vars": {} }), 1_000_000), None);
    }

    /// 0.8.0: the weather and the next event for the status line from `/info.json` vars (winter-server z_menu
    /// worldinfo.lua), «через N мин» by the server clock; an older server without them changes nothing.
    #[test]
    fn world_from_the_server() {
        let online = serde_json::json!({ "ok": true, "now": 2_000_000, "restartAt": 2_000_600 });
        let info = serde_json::json!({ "vars": {
            "coldz_temp": "-24", "coldz_hour": "23", "coldz_clock": "23:40", "coldz_night": "1", "coldz_weather": "BLIZZARD",
            "coldz_event": "crash", "coldz_event_at": "2000720", "coldz_event_label": "Обломки вертолёта", "sv_maxClients": "48"
        } });
        // the PC clock is an hour off: the server clock counts
        let i = server_info_from(Some(&online), Some(&info), 2_003_600);
        assert_eq!(i.restart_in, Some(600));
        assert_eq!((i.temp, i.hour, i.clock.as_deref(), i.night), (Some(-24), Some(23), Some("23:40"), Some(true)));
        assert_eq!((i.weather.as_deref(), i.event.as_deref(), i.event_in), (Some("BLIZZARD"), Some("crash"), Some(720)));
        // the window gets camelCase and no server label
        let js = serde_json::to_value(&i).unwrap();
        assert_eq!(js["eventIn"], 720);
        assert!(js.get("eventLabel").is_none() && js.get("event_in").is_none());

        // the event has started or waits for players (its time has come): not shown; day; no temperature
        let v = serde_json::json!({ "vars": { "coldz_temp": "", "coldz_hour": "12", "coldz_clock": "12:05", "coldz_night": "0",
            "coldz_weather": "Clear", "coldz_event": "convoy", "coldz_event_at": "2000000" } });
        let i = server_info_from(Some(&online), Some(&v), 1_000);
        assert_eq!((i.temp, i.night, i.weather.as_deref()), (None, Some(false), Some("CLEAR")));
        assert_eq!((i.event, i.event_in), (None, None));
        // no event: "" and 0
        let v = serde_json::json!({ "vars": { "coldz_weather": "SNOW", "coldz_event": "", "coldz_event_at": "0" } });
        let i = server_info_from(Some(&online), Some(&v), 1_000);
        assert_eq!((i.weather.as_deref(), i.event, i.event_in), (Some("SNOW"), None, None));

        // no /z_menu/online: the restart and the event by the PC clock
        let v = serde_json::json!({ "vars": { "coldz_restart_at": "5120", "coldz_event": "bighorde", "coldz_event_at": "5300" } });
        let i = server_info_from(None, Some(&v), 5_000);
        assert_eq!((i.restart_in, i.event.as_deref(), i.event_in), (Some(120), Some("bighorde"), Some(300)));

        // an older server (no vars) or no /info.json: only the restart, the rest None
        let old = serde_json::json!({ "vars": { "sv_maxClients": "48" } });
        let i = server_info_from(Some(&online), Some(&old), 1_000);
        assert_eq!(i, ServerInfo { restart_in: Some(600), ..ServerInfo::default() });
        assert_eq!(server_info_from(Some(&online), None, 1_000), ServerInfo { restart_in: Some(600), ..ServerInfo::default() });
        assert_eq!(server_info_from(None, None, 1_000), ServerInfo::default());

        // junk is dropped, never passed on to the window
        let bad = serde_json::json!({ "vars": { "coldz_temp": "холодно", "coldz_hour": "24", "coldz_clock": "9:5", "coldz_night": "maybe",
            "coldz_weather": "<b>SNOW</b>", "coldz_event": "a b", "coldz_event_at": "9999999" } });
        assert_eq!(server_info_from(None, Some(&bad), 1_000), ServerInfo::default());
        let bad = serde_json::json!({ "vars": { "coldz_temp": "-999", "coldz_clock": "ёё:ёё" } });
        assert_eq!(server_info_from(None, Some(&bad), 1_000), ServerInfo::default());
        // a number instead of a string (another server) is taken too
        let num = serde_json::json!({ "vars": { "coldz_temp": -7, "coldz_hour": 6 } });
        let i = server_info_from(None, Some(&num), 1_000);
        assert_eq!((i.temp, i.hour), (Some(-7), Some(6)));
    }

    /// 0.5.0: the portable build is told by `portable.txt` next to the exe; data then lives in `data\` beside it.
    #[test]
    fn portable_marker() {
        let d = std::env::temp_dir().join(format!("coldz-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("COLDZ Launcher.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        assert_eq!(portable_dir_of(&exe), None);
        std::fs::write(d.join(PORTABLE_MARK), b"").unwrap();
        assert_eq!(portable_dir_of(&exe), Some(d.join("data")));
        let _ = std::fs::remove_dir_all(&d);
        // the test exe itself is not portable
        assert_eq!(portable_dir(), None);
    }

    #[test]
    fn old_news_gets_bundled_rules() {
        let v = with_rules(serde_json::json!({ "items": [] }));
        assert!(v.get("rules").and_then(|r| r.as_array()).map_or(false, |r| !r.is_empty()));
        let own = with_rules(serde_json::json!({ "items": [], "rules": [{ "title": { "ru": "x" }, "text": { "ru": "y" } }] }));
        assert_eq!(own["rules"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn instagram_and_tiktok_links_per_window_language() {
        // 20.11: Instagram per window language: ru and es — the main account, en — _en, pt-BR — _br; one button each
        let c = config();
        for (lang, url) in [
            ("ru", "https://www.instagram.com/coldz_gta5_dayz/"),
            ("es", "https://www.instagram.com/coldz_gta5_dayz/"),
            ("en", "https://www.instagram.com/coldz_gta5_dayz_en/"),
            ("pt-BR", "https://www.instagram.com/coldz_gta5_dayz_br/"),
        ] {
            let shown: Vec<&Link> = c
                .links
                .iter()
                .filter(|l| l.icon == "instagram" && (l.langs.is_empty() || l.langs.iter().any(|x| x == lang)))
                .collect();
            assert_eq!(shown.len(), 1, "{lang}");
            assert_eq!(shown[0].url, url, "{lang}");
        }
        // 20.11: TikTok the same way: ru and es — @coldz_gta5, en — _en, pt-BR — _br
        for (lang, url) in [
            ("ru", "https://www.tiktok.com/@coldz_gta5"),
            ("es", "https://www.tiktok.com/@coldz_gta5"),
            ("en", "https://www.tiktok.com/@coldz_gta5_en"),
            ("pt-BR", "https://www.tiktok.com/@coldz_gta5_br"),
        ] {
            let shown: Vec<&Link> = c
                .links
                .iter()
                .filter(|l| l.icon == "tiktok" && (l.langs.is_empty() || l.langs.iter().any(|x| x == lang)))
                .collect();
            assert_eq!(shown.len(), 1, "tiktok {lang}");
            assert_eq!(shown[0].url, url, "tiktok {lang}");
        }
        for l in &c.links {
            for x in &l.langs {
                assert!(["ru", "en", "es", "pt-BR"].contains(&x.as_str()), "unknown lang {x}");
            }
        }
        // langs reaches the window (get_config serializes Link)
        let v = serde_json::to_value(&c.links).unwrap();
        assert!(v.as_array().unwrap().iter().any(|l| l["langs"] == serde_json::json!(["en"])));
    }

    // 0.5.4: the remote switch for CitizenFX.ini: news.json `gameBuild.preset` wins, a missing or empty key = the
    // built-in launcher.config.json
    #[test]
    fn game_build_switch() {
        use serde_json::json;
        let on = GameBuildSwitch { preset: true };
        let off = GameBuildSwitch { preset: false };
        // built in: on by default, and the shipped launcher.config.json says on
        assert!(config().game_build.preset);
        let cfg: serde_json::Value = serde_json::from_str(CONFIG_JSON).unwrap();
        assert_eq!(cfg["gameBuild"], json!({ "preset": true }));
        assert_eq!(serde_json::from_value::<GameBuildSwitch>(json!({})).unwrap(), on);
        // news.json says
        assert_eq!(preset_of_feed(&json!({ "gameBuild": { "preset": false } })), Some(false));
        assert_eq!(preset_of_feed(&json!({ "gameBuild": { "preset": true } })), Some(true));
        assert!(!preset_on(Some(false), &on));
        assert!(preset_on(Some(true), &off));
        // no key, an empty object, a null, a string: launcher.config.json decides
        for feed in [json!({}), json!({ "gameBuild": {} }), json!({ "gameBuild": null }), json!({ "gameBuild": { "preset": "no" } }), json!({ "gameBuild": [] })] {
            assert_eq!(preset_of_feed(&feed), None, "{feed}");
            assert!(preset_on(preset_of_feed(&feed), &on));
            assert!(!preset_on(preset_of_feed(&feed), &off));
        }
        // apply_feed keeps it: news_address_overrides_built_in (the same globals, one test at a time)
    }

    // 0.7.6 (texbudget.rs): the remote switch for fivem.cfg (news.json `texBudget.preset`, else launcher.config.json),
    // the player's switch in «Настройки» (on unless turned off), and what «Играть» tells the window
    #[test]
    fn tex_budget_switches() {
        use serde_json::json;
        assert!(config().tex_budget.preset);
        let cfg: serde_json::Value = serde_json::from_str(CONFIG_JSON).unwrap();
        assert_eq!(cfg["texBudget"], json!({ "preset": true }));
        assert_eq!(tex_budget_of_feed(&json!({ "texBudget": { "preset": false } })), Some(false));
        assert_eq!(tex_budget_of_feed(&json!({ "gameBuild": { "preset": false } })), None);
        for feed in [json!({}), json!({ "texBudget": {} }), json!({ "texBudget": null }), json!({ "texBudget": { "preset": 0 } })] {
            assert_eq!(tex_budget_of_feed(&feed), None, "{feed}");
        }
        // settings.json: on by default (older versions have no key), off only when the player turned it off
        let s = nick::Settings::default();
        assert_eq!((prefs_of(&s).tray, prefs_of(&s).tex_budget), (false, true));
        let off = nick::Settings { tex_budget_off: true, tray: true, ..Default::default() };
        assert_eq!((prefs_of(&off).tray, prefs_of(&off).tex_budget), (true, false));
        // 0.8.0: texBudget stays (the 0.7.6 meaning: not «Не трогать»), the mode, the level and the preset ride along
        assert_eq!(
            serde_json::to_value(prefs_with(&s, false)).unwrap(),
            json!({ "tray": false, "texBudget": true, "texBudgetMode": "auto", "texBudgetLevel": 0, "gfxPreset": "", "signinAlways": false, "signinAuto": false, "signinReason": "off" })
        );
        assert_eq!(prefs_of(&off).tex_budget_mode, "off");
        // the play answer: no budget key when nothing was raised (older windows read only action and build)
        let quiet = PlayResult { action: "launched", build: false, budget: None, gfx: None, keep_open: false };
        assert_eq!(serde_json::to_value(&quiet).unwrap(), json!({ "action": "launched", "build": false }));
        let raised =
            PlayResult { action: "launched", build: true, budget: Some(BudgetRaised { percent: 100, vram_gb: 12 }), gfx: None, keep_open: false };
        assert_eq!(serde_json::to_value(&raised).unwrap()["budget"], json!({ "percent": 100, "vramGb": 12 }));
    }

    // 0.7.6: the texts on 4 languages (docs/ПРАВИЛА.md: no long dashes, plain words), the switch in «Настройки», the line
    // after «Играть» with the numbers from `play`
    #[test]
    fn tex_budget_in_the_window() {
        let i18n = include_str!("../../ui/i18n.js");
        for key in ["launched_budget", "pref_texbudget", "pref_texbudget_hint"] {
            let lines: Vec<&str> = i18n.lines().filter(|l| l.trim_start().starts_with(&format!("{key}:"))).collect();
            assert_eq!(lines.len(), 4, "{key}: ru, en, es, pt-BR");
            for l in &lines {
                let low = l.to_lowercase();
                for bad in ["—", "vpn", "обход"] {
                    assert!(!low.contains(bad), "{bad} in {l}");
                }
                if key == "launched_budget" {
                    assert!(l.contains("{p}") && l.contains("{g}") && l.contains("Extended Texture Budget"), "{l}");
                }
            }
        }
        // 0.8.0: the switch of «Настройки» became three choices in «Графика»; its title heads them, its hint is the hint of
        // «Авто»
        let html = include_str!("../../ui/index.html");
        assert!(!html.contains("id=\"pref-texbudget\"") && html.contains("name=\"gfx-budget\"") && html.contains("data-i18n=\"pref_texbudget\""));
        let app = include_str!("../../ui/app.js");
        assert!(app.contains("invoke(\"set_tex_budget_mode\"") && !app.contains("invoke(\"set_tex_budget\"") && app.contains("\"pref_texbudget_hint\""));
        assert!(app.contains("res.budget") && app.contains("\"launched_budget\""));
    }

    // 0.8.0 (gfx.rs): the remote switch for gta5_settings.xml (news.json `gfx.preset`, else launcher.config.json), the
    // player's choices in «Графика» (settings.json; «Не трогать» unless picked), what «Играть» tells the window
    #[test]
    fn gfx_switches() {
        use serde_json::json;
        assert!(config().gfx.preset);
        let cfg: serde_json::Value = serde_json::from_str(CONFIG_JSON).unwrap();
        assert_eq!(cfg["gfx"], json!({ "preset": true }));
        assert_eq!(gfx_of_feed(&json!({ "gfx": { "preset": false } })), Some(false));
        assert_eq!(gfx_of_feed(&json!({ "gfx": { "preset": true } })), Some(true));
        assert_eq!(gfx_of_feed(&json!({ "texBudget": { "preset": false } })), None);
        for feed in [json!({}), json!({ "gfx": {} }), json!({ "gfx": null }), json!({ "gfx": { "preset": "no" } }), json!({ "gfx": [] })] {
            assert_eq!(gfx_of_feed(&feed), None, "{feed}");
            assert!(preset_on(gfx_of_feed(&feed), &config().gfx));
        }
        // the preset: only the three names, anything else is «Не трогать»
        assert_eq!(prefs_of(&nick::Settings::default()).gfx_preset, "");
        for (saved, shown) in [("potato", "potato"), ("medium", "medium"), ("good", "good"), ("ultra", ""), ("Potato", ""), (" good", "")] {
            let st = nick::Settings { gfx_preset: saved.into(), ..Default::default() };
            assert_eq!(prefs_of(&st).gfx_preset, shown, "{saved}");
        }
        // the texture budget: «Вручную» keeps its level (20 at most); the 0.7.6 switch alone means «Не трогать»
        let manual = nick::Settings { tex_budget_mode: "manual".into(), tex_budget_level: 14, gfx_preset: "good".into(), ..Default::default() };
        assert_eq!(
            serde_json::to_value(prefs_with(&manual, false)).unwrap(),
            json!({ "tray": false, "texBudget": true, "texBudgetMode": "manual", "texBudgetLevel": 14, "gfxPreset": "good", "signinAlways": false, "signinAuto": false, "signinReason": "off" })
        );
        let high = nick::Settings { tex_budget_mode: "manual".into(), tex_budget_level: 99, ..Default::default() };
        assert_eq!(prefs_of(&high).tex_budget_level, texbudget::MAX);
        let old_off = nick::Settings { tex_budget_off: true, ..Default::default() };
        assert_eq!((prefs_of(&old_off).tex_budget_mode, prefs_of(&old_off).tex_budget), ("off", false));
        let off = nick::Settings { tex_budget_mode: "off".into(), tex_budget_off: true, ..Default::default() };
        assert_eq!((prefs_of(&off).tex_budget_mode, prefs_of(&off).tex_budget), ("off", false));
        // the play answer: the preset written just now, its own key (older windows ignore it)
        let r = PlayResult { action: "launched", build: false, budget: None, gfx: Some(GfxApplied { preset: "potato", changed: 15 }), keep_open: false };
        assert_eq!(
            serde_json::to_value(&r).unwrap(),
            json!({ "action": "launched", "build": false, "gfx": { "preset": "potato", "changed": 15 } })
        );
        // what the cards read: the keys app.js uses exist (camelCase of the Rust fields)
        let info = serde_json::to_value(GfxInfo::default()).unwrap();
        for key in ["prefs", "state", "running", "card", "vram", "safeLevel", "budgetNow"] {
            assert!(info.get(key).is_some(), "gfx_info: {key}");
        }
        for key in ["file", "orig", "card"] {
            assert!(info["state"].get(key).is_some(), "gfx_info.state: {key}");
        }
        let restored = serde_json::to_value(GfxRestored { changed: 8, prefs: Prefs::default() }).unwrap();
        assert!(restored.get("changed").is_some() && restored.get("prefs").is_some());
        let pc = serde_json::to_value(pccheck::Report {
            adapters: vec![pccheck::Adapter { name: "X".into(), vram: 1, game: true }],
            disk: Some(support::Drive { root: "C:\\".into(), free: 1, total: 2, kind: "ssd" }),
            ..Default::default()
        })
        .unwrap();
        for key in ["adapters", "vram", "safeLevel", "ram", "cpu", "threads", "disk", "diskLow", "recommend", "weakerCard"] {
            assert!(pc.get(key).is_some(), "pc_check: {key}");
        }
        for key in ["name", "vram", "game"] {
            assert!(pc["adapters"][0].get(key).is_some(), "pc_check.adapters: {key}");
        }
        assert!(pc["disk"].get("root").is_some() && pc["disk"].get("free").is_some());
        let scan = serde_json::to_value(TexfixScan::default()).unwrap();
        for key in ["dirs", "bytes", "files", "links"] {
            assert!(scan["found"].get(key).is_some(), "texfix_scan.found: {key}");
        }
        assert!(scan.get("running").is_some());
        let done = serde_json::to_value(texfix::Cleaned::default()).unwrap();
        for key in ["bytes", "files", "failed"] {
            assert!(done.get(key).is_some(), "texfix_clean: {key}");
        }
    }

    // 0.8.0: «Графика и FPS» in the window. Every new text on 4 languages, short and plain (docs/ПРАВИЛА.md: no long or
    // middle dashes, no names of other games, no links), the same placeholders in every language, and used by the page;
    // every element the script looks up exists; the three cards are closed until opened
    #[test]
    fn gfx_in_the_window() {
        let i18n = include_str!("../../ui/i18n.js");
        let app = include_str!("../../ui/app.js");
        let html = include_str!("../../ui/index.html");
        let keys = [
            "gfx_title", "gfx_open", "gfx_preset_title", "gfx_keep", "gfx_potato", "gfx_medium", "gfx_good",
            "gfx_keep_hint", "gfx_potato_hint", "gfx_medium_hint", "gfx_good_hint", "gfx_applies", "gfx_restore", "gfx_restored",
            "gfx_running", "gfx_restore_running", "gfx_restore_failed", "gfx_no_file", "launched_gfx", "budget_auto",
            "budget_manual", "budget_off", "budget_manual_hint", "budget_manual_high", "budget_off_hint", "gfx_vram",
            "gfx_vram_unknown", "budget_now", "pc_open", "pc_title", "pc_loading", "pc_card", "pc_game", "pc_ram", "pc_cpu",
            "pc_threads", "pc_disk", "pc_disk_low", "pc_rec", "pc_use", "pc_rule", "pc_weaker", "pc_unknown", "pc_chosen",
            "texfix_open", "texfix_title", "texfix_text", "texfix_size", "texfix_empty", "texfix_counting", "texfix_do",
            "texfix_do_plain", "texfix_busy", "texfix_done", "texfix_partly", "texfix_running", "texfix_none", "unit_gb",
        ];
        let holes = |t: &str| {
            let mut v: Vec<String> = t.match_indices('{').filter_map(|(i, _)| t[i..].find('}').map(|j| t[i..=i + j].to_string())).collect();
            v.sort();
            v.dedup();
            v
        };
        let used = |key: &str| {
            let q = format!("\"{key}\"");
            // the preset hints are built from the preset's key: t(key + "_hint")
            app.contains(&q) || html.contains(&q) || (key.ends_with("_hint") && app.contains(&format!("\"{}\"", &key[..key.len() - 5])))
        };
        for key in keys {
            let texts: Vec<&str> = i18n.lines().filter_map(|l| l.strip_prefix(&format!("    {key}: \""))).collect();
            assert_eq!(texts.len(), 4, "{key}: ru, en, es, pt-BR");
            for t in &texts {
                assert!(t.chars().count() <= 260, "{key}: too long: {t}");
                let low = t.to_lowercase();
                for bad in ["—", "–", "gta", "grand theft", "rockstar", "dayz", "tarkov", "pubg", "http", "<", "vpn"] {
                    assert!(!low.contains(bad), "{bad} in {key}: {t}");
                }
            }
            for t in &texts[1..] {
                assert_eq!(holes(*t), holes(texts[0]), "{key}: {t}");
            }
            assert!(used(key), "{key} is not used by the page");
        }
        // the choices are buttons in one row: short in every language
        for key in ["gfx_keep", "gfx_potato", "gfx_medium", "gfx_good", "budget_auto", "budget_manual", "budget_off"] {
            for l in i18n.lines().filter_map(|l| l.strip_prefix(&format!("    {key}: \""))) {
                assert!(l.trim_end_matches(&['"', ','][..]).chars().count() <= 26, "{key}: {l}");
            }
        }
        // the elements the new code looks up
        let mut ids: Vec<&str> = app
            .split("$(\"")
            .skip(1)
            .map(|p| &p[..p.find('"').unwrap()])
            .filter(|id| ["gfx", "pc", "texfix", "btn-gfx", "btn-pc", "btn-texfix", "settings-gfx"].iter().any(|x| id == x || id.starts_with(&format!("{x}-"))))
            .collect();
        ids.sort();
        ids.dedup();
        // 0.8.0 «вариант 10»: the card #gfx, its two buttons and #gfx-summary are gone (the group is in the settings)
        assert!(ids.len() >= 21, "{ids:?}");
        for id in &ids {
            assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1, "#{id} in index.html");
        }
        for card in ["pc", "texfix"] {
            assert!(html.contains(&format!("<div class=\"dialog\" id=\"{card}\" hidden>")), "{card}");
        }
        // 0.8.0 «вариант 10»: the graphics are a group of «Настройки и помощь» (the dialog of the settings, closed until
        // opened), not a card of their own
        let settings = &html[html.find("<div class=\"dialog dialog--settings\" id=\"settings\" hidden>").expect("the settings dialog")..];
        let gfx = settings.find("id=\"settings-gfx\"").expect("the graphics group in the settings");
        assert!(!settings[1..gfx].contains("<div class=\"dialog\" id="), "the graphics group is inside the settings dialog");
        assert!(!html.contains("id=\"gfx\""), "the old card of the graphics");
        // «Не трогать» is a choice of its own (the default), and so is «Не трогать» of the budget
        assert!(html.contains("name=\"gfx-preset\" value=\"\""));
        for v in ["potato", "medium", "good"] {
            assert!(html.contains(&format!("name=\"gfx-preset\" value=\"{v}\"")) && app.contains(&format!("{v}: \"gfx_{v}\"")), "{v}");
        }
        for v in ["auto", "manual", "off"] {
            assert!(html.contains(&format!("name=\"gfx-budget\" value=\"{v}\"")), "{v}");
        }
        // after «Играть»: the line with the preset, next to the budget's one
        assert!(app.contains("res.gfx") && app.contains("\"launched_gfx\""));
        // the cleaning needs the size first: the button is off until the scan found files
        assert!(html.contains("id=\"btn-texfix-do\" disabled"));
    }

    /// 0.8.0: every command the window calls is registered (a missing one fails only when clicked), and the new ones get
    /// their arguments under the names of the Rust parameters (Tauri: camelCase of them)
    #[test]
    fn every_invoke_is_registered() {
        let app = include_str!("../../ui/app.js");
        let me = include_str!("lib.rs");
        let from = me.find("generate_handler![").expect("generate_handler") + "generate_handler![".len();
        let list: Vec<&str> = me[from..from + me[from..].find(']').unwrap()].split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        assert!(list.len() > 40, "{list:?}");
        let mut asked: Vec<&str> = app.split("invoke(\"").skip(1).map(|p| &p[..p.find('"').unwrap()]).collect();
        asked.sort();
        asked.dedup();
        assert!(asked.len() > 40, "{asked:?}");
        for name in &asked {
            assert!(list.contains(name), "invoke(\"{name}\") is not registered");
        }
        for name in ["set_tex_budget_mode", "set_gfx_preset", "gfx_info", "gfx_restore", "pc_check", "texfix_scan", "texfix_clean"] {
            assert!(list.contains(&name) && asked.contains(&name), "{name}");
        }
        assert!(!list.contains(&"set_tex_budget"));
        assert!(app.contains("invoke(\"set_gfx_preset\", { preset })"));
        assert!(app.contains("invoke(\"set_tex_budget_mode\", { mode, level })"));
        assert!(me.contains("fn set_gfx_preset(app: AppHandle, preset: String)"));
        assert!(me.contains("fn set_tex_budget_mode(app: AppHandle, mode: String, level: Option<u32>)"));
    }

    #[test]
    fn config_and_news_are_valid() {
        let c = config();
        assert!(c.server_address.trim().is_empty() || valid_address(&c.server_address));
        assert!(!c.owner_email.is_empty());
        for l in &c.links {
            assert!(l.url.is_empty() || l.url.starts_with("https://"), "link must be https: {}", l.url);
        }
        let news: serde_json::Value = serde_json::from_str(BUNDLED_NEWS).unwrap();
        assert!(valid_news(&news));
        if let Some(a) = news.get("serverAddress").and_then(|a| a.as_str()) {
            assert!(a.trim().is_empty() || valid_address(a), "news.json serverAddress: {a}");
        }
        // 0.3.5: every reserve route (built-in and in news.json) is a plain host:port the launcher accepts
        let news_relays: Vec<String> = news
            .get("relays")
            .and_then(|r| r.as_array())
            .map(|l| l.iter().map(|r| r.as_str().unwrap_or("?").to_string()).collect())
            .unwrap_or_default();
        for list in [&c.relays, &news_relays] {
            assert_eq!(&clean_relays(list, None), list, "relays must be plain host:port: {list:?}");
        }
        for r in news.get("rules").and_then(|r| r.as_array()).into_iter().flatten() {
            assert!(r.pointer("/title/ru").and_then(|t| t.as_str()).is_some(), "rule without ru title");
            assert!(r.pointer("/text/ru").and_then(|t| t.as_str()).is_some(), "rule without ru text");
        }
    }
}
