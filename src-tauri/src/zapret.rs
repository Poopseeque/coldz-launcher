//! «Помощь со связью» (0.6.0): winws из zapret-discord-youtube (Flowseal, на основе zapret bol-van), чтобы FiveM входил
//! у провайдеров, которые портят соединения с Cfx.re и Rockstar.
//!
//! Откуда (30.11.2026): игрок прислал Александру архив zapret-discord-youtube 1.9.8b и рецепт «general (ALT)» + Game
//! Filter TCP + домены Cfx.re в списке: с ним FiveM у него входит. Все исполняемые файлы его архива совпали байт в байт с
//! официальным выпуском 1.9.8b на GitHub (git blob у тега), отличались только списки.
//!
//! Что делает лаунчер:
//!   * в установщик ничего не кладётся: драйвер WinDivert некоторые антивирусы помечают как «потенциально опасное ПО», и
//!     тогда под подозрение попал бы весь лаунчер у всех игроков. Архив скачивается, только когда игрок включил «Помощь со
//!     связью», с официального выпуска (`ZIP_URL`), и принимается, только если SHA-256 архива равен вшитому `ZIP_SHA256`.
//!     Из архива берутся 8 файлов `bin/` (у каждого свой вшитый SHA-256, `BINS`) и три списка;
//!   * свои списки: `hosts.txt` (`HOSTS` + `news.json` → `netfix.hosts`) и в исключения IP сервера COLDZ, запасных
//!     серверов и релеев: игровое соединение winws не трогает никогда;
//!   * 0.9.2 (игрок из Москвы 7.12, его net-check.log): с winws вход Cfx.re ломался весь («tls, 0 байт» у lambda, policy-live,
//!     gss, frontend, cfx-content), без него всё отвечало. Поэтому имена Cfx.re и Rockstar (`FIVEM_EXCLUDE`) winws больше
//!     не трогает: они в `list-exclude.txt`, а из `hosts.txt` и `netfix.hosts` убираются. Где вход FiveM режут, его ведёт
//!     вход через сервер COLDZ (signin.rs, tunnel.rs); помощь со связью остаётся для Discord и Telegram;
//!   * winws нужен WinDivert, а он работает только с правами администратора. Поэтому, как и вход через сервер COLDZ
//!     (hosts.rs), лаунчер запускает сам себя ещё раз через запрос Windows: `--coldz-net <папка> --coldz-watch <pid>
//!     <время запуска> <имя>`. Повышенная копия сама проверяет каждый файл (хеши бинарников, строки списков), копирует
//!     их в `C:\Program Files\COLDZ\net-<версия>` (туда обычный пользователь писать не может, и путь без кириллицы для
//!     cygwin), собирает строку запуска сама (из папки игрока не берёт ничего, кроме проверенного) и запускает winws без
//!     окна в задании Windows «убить вместе со мной». Затем ждёт: закрытие/падение лаунчера, событие «stop» или конец
//!     winws, и снимает winws. После перезагрузки ничего не запускается: автозапуска, службы, задания нет;
//!   * уже работает winws (у игрока свой zapret) — второй не запускаем: два WinDivert с одними правилами мешают друг
//!     другу. Лаунчер пишет, что помощь уже включена;
//!   * в окне нет слов «обход», «zapret», «DPI»: «Помощь со связью с FiveM» (правила лаунчера, docs/ПРАВИЛА.md).
//!
//! Стратегия — «general (ALT)» 1.9.8b с Game Filter = TCP, без частей для Discord и Google (лаунчеру они не нужны): см.
//! `args`. Списки: свой hostlist вместо `list-general.txt`, `ipset-all` — полный из архива (`ipset-all.txt.backup`, его
//! service.bat подставляет пунктом «ipset: loaded»).

use std::path::{Path, PathBuf};

/// Версия zapret-discord-youtube, с которой проверен рецепт игрока.
pub const VERSION: &str = "1.9.8b";
pub const ZIP_URL: &str =
    "https://github.com/Flowseal/zapret-discord-youtube/releases/download/1.9.8b/zapret-discord-youtube-1.9.8b.zip";
/// SHA-256 официального архива (GitHub, поле `digest` у файла выпуска, 1 484 456 байт).
pub const ZIP_SHA256: &str = "59513e7c52d1364cf53f0af8bd97d9a2e322d86c22eb8f6d0b8d96a10250affe";
const ZIP_MAX: usize = 8 * 1024 * 1024;

/// Файлы из `bin/` архива и их SHA-256 (посчитаны с файлов, совпавших с git blob тега 1.9.8b).
pub const BINS: &[(&str, &str)] = &[
    ("winws.exe", "affb4f69d2ea302a7abccd5325d81826e140ddae014f1e070bc4a6c0dd555188"),
    ("cygwin1.dll", "103104a52e5293ce418944725df19e2bf81ad9269b9a120d71d39028e821499b"),
    ("WinDivert.dll", "c1e060ee19444a259b2162f8af0f3fe8c4428a1c6f694dce20de194ac8d7d9a2"),
    ("WinDivert64.sys", "8da085332782708d8767bcace5327a6ec7283c17cfb85e40b03cd2323a90ddc2"),
    ("stun.bin", "9cd5469309780ca56c0bd97266524a48c7ee529d02c3179cfecb20b260a59641"),
    ("quic_initial_www_google_com.bin", "f4589c57749f956bb30538197a521d7005f8b0a8723b4707e72405e51ddac50a"),
    ("tls_clienthello_www_google_com.bin", "936c2bee4cfb80aa3c426b2dcbcc834b3fbcd1adb17172959dc569c73a14275c"),
    ("tls_clienthello_max_ru.bin", "4ee0870abe0a0128600b0095189987ba1d210dae8bf963bc725aff49cf922624"),
    // 0.7.3: образец для голоса Discord (как в «general (ALT)»)
    ("quic_initial_dbankcloud_ru.bin", "f7a1c1cffc8f65bd47412b7ca5588653d21eec916bb79203c9914890a62874df"),
];

/// Списки на диске: (имя, что в нём: имена или адреса, предел размера).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Names,
    Nets,
}
pub const LISTS: &[(&str, Kind, usize)] = &[
    ("hosts.txt", Kind::Names, 64 * 1024),
    ("list-exclude.txt", Kind::Names, 64 * 1024),
    ("ipset-all.txt", Kind::Nets, 4 * 1024 * 1024),
    ("ipset-exclude.txt", Kind::Nets, 64 * 1024),
];

/// 0.9.2: имена входа FiveM (Cfx.re, Rockstar и их файлы на akamaized), которые winws не трогает никогда (`list-exclude.txt`,
/// поддомены входят сами). До 0.9.2 они стояли в `HOSTS` (рецепт игрока 30.11 и README 7г).
pub const FIVEM_EXCLUDE: &[&str] = &[
    "cfx.re",
    "fivem.net",
    "cfx-services.net",
    "cfx-content.akamaized.net",
    "cfx-downloads.akamaized.net",
    "rockstargames.com",
    "rsg.sc",
    "gamedownloads-rockstargames-com.akamaized.net",
    "take2games.com",
];

/// Имя из `FIVEM_EXCLUDE` или его поддомен.
pub fn fivem_name(name: &str) -> bool {
    FIVEM_EXCLUDE.iter().any(|x| name == *x || name.ends_with(&format!(".{x}")))
}

/// Имена, соединения с которыми winws чинит по имени (поддомены входят сами): Discord и Telegram. 0.9.2: имена Cfx.re и
/// Rockstar отсюда убраны (`FIVEM_EXCLUDE`).
pub const HOSTS: &[&str] = &[
    // 0.7.3 (Александр 01.12: свой «запрет» игрока выгружается, Discord должен работать и через наш): домены Discord из
    // lists/list-general.txt выпуска 1.9.8b
    "discord.com",
    "discord.gg",
    "discord.app",
    "discord.co",
    "discord.dev",
    "discord.gift",
    "discord.gifts",
    "discord.media",
    "discord.new",
    "discord.store",
    "discord.status",
    "discord.design",
    "discordapp.com",
    "discordapp.net",
    "discordcdn.com",
    "discordstatus.com",
    "discord-activities.com",
    "discordactivities.com",
    "discordsays.com",
    "discordsez.com",
    "discordmerch.com",
    "discordpartygames.com",
    "discord-attachments-uploads-prd.storage.googleapis.com",
    // 0.7.5 (Александр 01.12: «добавить бы телегу»): домены Telegram из lists/list-general.txt выпуска 1.9.8b
    "telegram.org",
    "t.me",
    "telegram.me",
    "web.telegram.org",
    "api.telegram.org",
    "my.telegram.org",
    "core.telegram.org",
    "tdesktop.com",
    "telegra.ph",
    "telesco.pe",
    "cdn-telegram.org",
    "telegram-cdn.org",
];

/// 0.7.5: сети серверов Telegram (официальный список https://core.telegram.org/resources/cidr.txt, 01.12.2026). Приложение
/// Telegram ходит к ним по адресу, без имени сайта, поэтому они дописываются в `ipset-all.txt`: к ним применяются те же части
/// стратегии, что к остальным сетям из него.
pub const TELEGRAM_NETS: &[&str] = &[
    "91.108.56.0/22",
    "91.108.4.0/22",
    "91.108.8.0/22",
    "91.108.16.0/22",
    "91.108.12.0/22",
    "149.154.160.0/20",
    "91.105.192.0/23",
    "91.108.20.0/22",
    "185.76.151.0/24",
    "2001:b28:f23d::/48",
    "2001:b28:f23f::/48",
    "2001:67c:4e8::/48",
    "2001:b28:f23c::/48",
    "2a0a:f280::/32",
];

/// Имя в списке: строчные латинские буквы, цифры, точка, дефис; хотя бы одна точка.
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 253
        && s.contains('.')
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

/// Адрес или сеть: IPv4/IPv6 с необязательной маской.
pub fn valid_net(s: &str) -> bool {
    let (ip, mask) = match s.split_once('/') {
        Some((ip, m)) => (ip, Some(m)),
        None => (s, None),
    };
    let Ok(addr) = ip.parse::<std::net::IpAddr>() else { return false };
    match mask {
        None => true,
        Some(m) => m.parse::<u8>().is_ok_and(|m| m <= if addr.is_ipv4() { 32 } else { 128 }),
    }
}

/// Строки списка, каждая проверена: пустые и комментарии (`#`) выкидываются. None — что-то в файле не наше.
pub fn clean_list(raw: &[u8], kind: Kind) -> Option<String> {
    let text = std::str::from_utf8(raw).ok()?;
    let mut out = String::new();
    for line in text.lines() {
        let l = line.trim().trim_start_matches('\u{feff}');
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let ok = match kind {
            Kind::Names => valid_name(l),
            Kind::Nets => valid_net(l),
        };
        if !ok {
            return None;
        }
        out.push_str(l);
        out.push('\n');
    }
    Some(out)
}

/// 0.9.4 (Александр 10.12: «те же самые, что у Фокса, пусть у нас больше запретов было»): сети сверх `ipset-all` выпуска
/// 1.9.8b — Flowseal main `.service/ipset-service.txt` на 10.12.2026 и список игрока Foxs (его zapret 1.9.8b, 29.07),
/// без тех, что уже есть в 1.9.8b. Вшиты в лаунчер: архив 1.9.8b раскладывается один раз, а этот список дописывается
/// к `ipset-all.txt` при каждом включении помощи (`write_lists`). Обновить: новый файл `lists/ipset-extra.txt` и выпуск.
const IPSET_EXTRA: &str = include_str!("../lists/ipset-extra.txt");

/// Строки `IPSET_EXTRA` без комментариев и пустых; только то, что проходит `valid_net`.
fn ipset_extra() -> impl Iterator<Item = &'static str> {
    IPSET_EXTRA.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && valid_net(l))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Строка запуска winws («general (ALT)», Game Filter TCP, без Discord и Google). `dir` — папка, где лежат файлы.
pub fn args(dir: &Path) -> Vec<String> {
    let f = |name: &str| dir.join(name).display().to_string();
    let hosts = format!("--hostlist={}", f("hosts.txt"));
    let lx = format!("--hostlist-exclude={}", f("list-exclude.txt"));
    let ix = format!("--ipset-exclude={}", f("ipset-exclude.txt"));
    let ia = format!("--ipset={}", f("ipset-all.txt"));
    let quic = format!("--dpi-desync-fake-quic={}", f("quic_initial_www_google_com.bin"));
    let tls = |name: &str| format!("--dpi-desync-fake-tls={}", f(name));
    let http = format!("--dpi-desync-fake-http={}", f("tls_clienthello_max_ru.bin"));
    let split = ["--dpi-desync=fake,fakedsplit", "--dpi-desync-repeats=6", "--dpi-desync-fooling=ts", "--dpi-desync-fakedsplit-pattern=0x00"];
    let mut a: Vec<String> = vec!["--wf-tcp=80,443,1024-65535".into(), "--wf-udp=443,19294-19344,50000-50100".into()];
    // 1. QUIC к нашим именам
    a.extend(["--filter-udp=443".into(), hosts.clone(), lx.clone(), ix.clone(), "--dpi-desync=fake".into(), "--dpi-desync-repeats=6".into(), quic.clone(), "--new".into()]);
    // 1а. 0.7.3: голос Discord (как в «general (ALT)»)
    let dbank = f("quic_initial_dbankcloud_ru.bin");
    a.extend(["--filter-udp=19294-19344,50000-50100".into(), "--filter-l7=discord,stun".into(), "--dpi-desync=fake".into()]);
    a.extend([format!("--dpi-desync-fake-discord={dbank}"), format!("--dpi-desync-fake-stun={dbank}"), "--dpi-desync-repeats=6".into(), "--new".into()]);
    // 1б. 0.7.3: медиасерверы Discord на своих портах
    a.extend(["--filter-tcp=2053,2083,2087,2096,8443".into(), "--hostlist-domains=discord.media".into()]);
    a.extend(split.iter().map(|s| s.to_string()));
    a.extend([tls("tls_clienthello_www_google_com.bin"), "--new".into()]);
    // 2. TLS/HTTP к нашим именам
    a.extend(["--filter-tcp=80,443".into(), hosts, lx.clone(), ix.clone()]);
    a.extend(split.iter().map(|s| s.to_string()));
    a.extend([tls("stun.bin"), tls("tls_clienthello_www_google_com.bin"), http.clone(), "--new".into()]);
    // 3. QUIC к сетям ipset-all
    a.extend(["--filter-udp=443".into(), ia.clone(), lx.clone(), ix.clone(), "--dpi-desync=fake".into(), "--dpi-desync-repeats=6".into(), quic, "--new".into()]);
    // 4. TLS/HTTP к сетям ipset-all
    a.extend(["--filter-tcp=80,443,8443".into(), ia.clone(), lx, ix.clone()]);
    a.extend(split.iter().map(|s| s.to_string()));
    a.extend([tls("stun.bin"), tls("tls_clienthello_www_google_com.bin"), http.clone(), "--new".into()]);
    // 5. Game Filter TCP: остальные порты к сетям ipset-all, только первые пакеты
    a.extend(["--filter-tcp=1024-65535".into(), ia, ix, "--dpi-desync=fake,fakedsplit".into(), "--dpi-desync-repeats=6".into()]);
    a.extend(["--dpi-desync-any-protocol=1".into(), "--dpi-desync-cutoff=n4".into(), "--dpi-desync-fooling=ts".into()]);
    a.extend(["--dpi-desync-fakedsplit-pattern=0x00".into(), tls("stun.bin"), tls("tls_clienthello_www_google_com.bin"), http]);
    a
}

// ---------------------------------------------------------------- the launcher's side: files

/// Все бинарники на месте и с верными хешами.
pub fn ready(dir: &Path) -> bool {
    BINS.iter().all(|(name, sha)| std::fs::read(dir.join(name)).is_ok_and(|b| sha256_hex(&b) == *sha))
        && LISTS.iter().skip(1).all(|(name, _, _)| dir.join(format!("{name}.orig")).is_file())
}

/// Почему файлы не готовы.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareError {
    /// Архив не скачался.
    Network,
    /// Скачалось не то: хеш архива или файла внутри не совпал, архив не читается.
    Bad,
    /// Не записалось на диск.
    Disk,
}

impl PrepareError {
    pub fn key(self) -> &'static str {
        match self {
            PrepareError::Network => "network",
            PrepareError::Bad => "bad",
            PrepareError::Disk => "disk",
        }
    }
}

/// Файл архива по имени в папке (`<папка-выпуска>/bin/winws.exe` или `bin/winws.exe`).
fn zip_entry<R: std::io::Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, folder: &str, name: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let want = format!("{folder}/{name}");
    let found = zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).find(|n| {
        let n = n.replace('\\', "/");
        n == want || n.ends_with(&format!("/{want}"))
    })?;
    let mut f = zip.by_name(&found).ok()?;
    if f.size() > ZIP_MAX as u64 {
        return None;
    }
    let mut out = Vec::with_capacity(f.size() as usize);
    f.read_to_end(&mut out).ok()?;
    Some(out)
}

/// Раскладывает архив (уже проверенный по хешу) в `dir`: бинарники с проверкой хеша каждого и три списка.
pub fn unpack(zip_bytes: &[u8], dir: &Path, bins: &[(&str, &str)]) -> Result<(), PrepareError> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|_| PrepareError::Bad)?;
    std::fs::create_dir_all(dir).map_err(|_| PrepareError::Disk)?;
    for (name, sha) in bins {
        let b = zip_entry(&mut zip, "bin", name).ok_or(PrepareError::Bad)?;
        if sha256_hex(&b) != *sha {
            return Err(PrepareError::Bad);
        }
        std::fs::write(dir.join(name), &b).map_err(|_| PrepareError::Disk)?;
    }
    // полный ipset: в выпуске он лежит как .backup (service.bat меняет их местами), берём больший
    let a = zip_entry(&mut zip, "lists", "ipset-all.txt").unwrap_or_default();
    let b = zip_entry(&mut zip, "lists", "ipset-all.txt.backup").unwrap_or_default();
    let ipset = if b.len() > a.len() { b } else { a };
    for (name, raw) in [
        ("ipset-all.txt", Some(ipset)),
        ("list-exclude.txt", zip_entry(&mut zip, "lists", "list-exclude.txt")),
        ("ipset-exclude.txt", zip_entry(&mut zip, "lists", "ipset-exclude.txt")),
    ] {
        let kind = LISTS.iter().find(|l| l.0 == name).map(|l| l.1).unwrap_or(Kind::Nets);
        let text = clean_list(&raw.ok_or(PrepareError::Bad)?, kind).ok_or(PrepareError::Bad)?;
        std::fs::write(dir.join(format!("{name}.orig")), text).map_err(|_| PrepareError::Disk)?;
    }
    Ok(())
}

/// Свои списки поверх архивных: `hosts.txt` (имена) и исключения (+ IP сервера COLDZ, запасных серверов, релеев).
pub fn write_lists(dir: &Path, extra_hosts: &[String], our_ips: &[std::net::IpAddr]) -> Result<(), PrepareError> {
    let mut names: Vec<String> = HOSTS.iter().map(|s| s.to_string()).collect();
    for h in extra_hosts {
        let h = h.trim().to_ascii_lowercase();
        if valid_name(&h) && !fivem_name(&h) && !names.contains(&h) && names.len() < 200 {
            names.push(h);
        }
    }
    let w = |name: &str, text: String| std::fs::write(dir.join(name), text).map_err(|_| PrepareError::Disk);
    w("hosts.txt", names.join("\n") + "\n")?;
    let orig = |name: &str| std::fs::read_to_string(dir.join(format!("{name}.orig"))).map_err(|_| PrepareError::Bad);
    let mut exclude = orig("list-exclude.txt")?;
    if !exclude.is_empty() && !exclude.ends_with('\n') {
        exclude.push('\n');
    }
    for name in FIVEM_EXCLUDE {
        exclude.push_str(name);
        exclude.push('\n');
    }
    w("list-exclude.txt", exclude)?;
    let mut all = orig("ipset-all.txt")?;
    if !all.is_empty() && !all.ends_with('\n') {
        all.push('\n');
    }
    // 0.9.4: сети сверх ipset-all 1.9.8b (IPSET_EXTRA) и Telegram, без повторов
    let mut seen: std::collections::HashSet<String> = all.lines().map(str::to_string).collect();
    for net in TELEGRAM_NETS.iter().copied().chain(ipset_extra()) {
        if seen.insert(net.to_string()) {
            all.push_str(net);
            all.push('\n');
        }
    }
    w("ipset-all.txt", all)?;
    let mut ex = orig("ipset-exclude.txt")?;
    for ip in our_ips {
        ex.push_str(&format!("{ip}\n"));
    }
    w("ipset-exclude.txt", ex)
}

/// Скачивает и раскладывает архив, если файлов ещё нет. `fetch` отдаёт байты архива (в лаунчере — reqwest с пределом).
pub fn prepare_with(dir: &Path, zip_bytes: impl FnOnce() -> Result<Vec<u8>, PrepareError>, zip_sha: &str, bins: &[(&str, &str)]) -> Result<bool, PrepareError> {
    let have = bins.iter().all(|(n, s)| std::fs::read(dir.join(n)).is_ok_and(|b| sha256_hex(&b) == *s))
        && ["ipset-all.txt", "list-exclude.txt", "ipset-exclude.txt"].iter().all(|n| dir.join(format!("{n}.orig")).is_file());
    if have {
        return Ok(false);
    }
    let bytes = zip_bytes()?;
    if bytes.len() > ZIP_MAX || sha256_hex(&bytes) != zip_sha {
        return Err(PrepareError::Bad);
    }
    unpack(&bytes, dir, bins)?;
    Ok(true)
}

/// Скачивание архива: только `ZIP_URL` (GitHub отдаёт его переадресацией на свой CDN), не больше `ZIP_MAX`.
pub async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, PrepareError> {
    let resp = tokio::time::timeout(std::time::Duration::from_secs(120), client.get(url).send())
        .await
        .map_err(|_| PrepareError::Network)?
        .map_err(|_| PrepareError::Network)?;
    if !resp.status().is_success() {
        return Err(PrepareError::Network);
    }
    if resp.content_length().is_some_and(|n| n as usize > ZIP_MAX) {
        return Err(PrepareError::Bad);
    }
    let mut resp = resp;
    let mut out = Vec::new();
    loop {
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(30), resp.chunk())
            .await
            .map_err(|_| PrepareError::Network)?
            .map_err(|_| PrepareError::Network)?;
        let Some(c) = chunk else { break };
        out.extend_from_slice(&c);
        if out.len() > ZIP_MAX {
            return Err(PrepareError::Bad);
        }
    }
    Ok(out)
}

/// Работает ли уже winws (свой zapret игрока, или наш от прошлого запуска).
pub fn winws_running() -> bool {
    crate::running::processes().iter().any(|p| p.exe.eq_ignore_ascii_case("winws.exe"))
}

// ---------------------------------------------------------------- the elevated side

/// Коды выхода повышенной копии.
pub mod code {
    pub const OK: i32 = 0;
    pub const ARGS: i32 = 2;
    /// Файл не наш: хеш бинарника, строка списка, размер.
    pub const NOT_OURS: i32 = 3;
    /// Не записалось в Program Files.
    pub const COPY: i32 = 4;
    /// Лаунчера, который просил, нет.
    pub const GONE: i32 = 5;
    /// winws завершился сразу (драйвер не загрузился: антивирус, политика).
    pub const WINWS_DIED: i32 = 6;
    /// winws уже работает.
    pub const ALREADY: i32 = 7;
}

/// Проверенное содержимое папки игрока: (имя, байты).
pub fn verified_files(src: &Path, bins: &[(&str, &str)]) -> Result<Vec<(String, Vec<u8>)>, i32> {
    let mut out = Vec::new();
    for (name, sha) in bins {
        let b = std::fs::read(src.join(name)).map_err(|_| code::NOT_OURS)?;
        if b.len() > ZIP_MAX || sha256_hex(&b) != *sha {
            return Err(code::NOT_OURS);
        }
        out.push((name.to_string(), b));
    }
    for (name, kind, limit) in LISTS {
        let raw = std::fs::read(src.join(name)).map_err(|_| code::NOT_OURS)?;
        if raw.len() > *limit {
            return Err(code::NOT_OURS);
        }
        let text = clean_list(&raw, *kind).ok_or(code::NOT_OURS)?;
        if text.is_empty() && *name == "hosts.txt" {
            return Err(code::NOT_OURS);
        }
        out.push((name.to_string(), text.into_bytes()));
    }
    Ok(out)
}

/// Папка, откуда работает winws: `C:\Program Files\COLDZ\net-<версия>` (путь — из реестра машины, не из окружения).
pub fn run_dir() -> PathBuf {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        let pf: Option<String> = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion")
            .and_then(|k| k.get_value("ProgramFilesDir"))
            .ok();
        let pf = pf.filter(|p| Path::new(p).is_absolute()).unwrap_or_else(|| "C:\\Program Files".into());
        return PathBuf::from(pf).join("COLDZ").join(format!("net-{VERSION}"));
    }
    #[allow(unreachable_code)]
    std::env::temp_dir().join("coldz-net")
}

/// Кладёт проверенные файлы в `dir` (лишние файлы оттуда убирает: рядом с winws не должно быть чужих dll).
pub fn install(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<(), i32> {
    std::fs::create_dir_all(dir).map_err(|_| code::COPY)?;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name != "winws.log" && !files.iter().any(|(n, _)| *n == name) {
                let p = e.path();
                let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            }
        }
    }
    for (name, bytes) in files {
        let p = dir.join(name);
        if std::fs::read(&p).is_ok_and(|b| b == *bytes) {
            continue;
        }
        std::fs::write(&p, bytes).map_err(|_| code::COPY)?;
    }
    Ok(())
}

/// Последние строки `winws.log` (что winws сказал при запуске), для журнала лаунчера.
pub fn log_tail(max: usize) -> Vec<String> {
    let text = std::fs::read(run_dir().join("winws.log")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let lines: Vec<String> = text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.chars().take(300).collect()).collect();
    lines[lines.len().saturating_sub(max)..].to_vec()
}

/// `--coldz-net <папка> --coldz-watch <pid> <created> <name> [--stop-others]` (main.rs). 0.7.3: с `--stop-others` копия
/// сначала выгружает VPN и чужие «запреты» из вшитого списка (conflicts.rs) и запускает их службы обратно в конце.
pub fn net_main(args: &[String]) -> i32 {
    let [src, flag, rest @ ..] = args else { return code::ARGS };
    if flag != "--coldz-watch" {
        return code::ARGS;
    }
    let Some(watch) = crate::hosts::Watch::parse(rest) else { return code::ARGS };
    let stop_others = rest.get(3).map(String::as_str) == Some("--stop-others");
    if rest.len() > 3 && !stop_others {
        return code::ARGS;
    }
    #[cfg(windows)]
    return win::guard(Path::new(src), &watch, stop_others);
    #[cfg(not(windows))]
    {
        let _ = (src, watch, stop_others);
        code::ARGS
    }
}

#[cfg(windows)]
pub use win::request;

#[cfg(not(windows))]
pub fn request(_src: &Path, _owner: isize, _stop_others: bool) -> Result<Option<crate::hosts::Helper>, crate::hosts::Refused> {
    Err(crate::hosts::Refused::Failed)
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::hosts::win::{launcher, open_event, owned, raw, start_elevated, Ask, Asked};
    use crate::hosts::{Helper, Refused, Watch};
    use std::os::windows::io::{AsRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        SetEvent, WaitForMultipleObjects, EVENT_MODIFY_STATE, INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
    };

    /// Сколько winws должен прожить, чтобы считаться запущенным (ошибка драйвера видна сразу).
    const SETTLE: Duration = Duration::from_millis(1500);
    /// Сколько лаунчер ждёт, пока копия скажет «запущено» (антивирус может сначала посмотреть файлы).
    const READY_TIMEOUT: Duration = Duration::from_secs(90);
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// Задание Windows: процессы в нём умирают, как только закрыт последний его дескриптор (то есть вместе с копией,
    /// даже если её сняли в диспетчере задач).
    fn kill_on_close_job() -> Option<OwnedHandle> {
        unsafe {
            let job = owned(CreateJobObjectW(std::ptr::null(), std::ptr::null()))?;
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                raw(&job),
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            (ok != 0).then_some(job)
        }
    }

    pub(super) fn guard(src: &Path, watch: &Watch, stop_others: bool) -> i32 {
        let launcher = match launcher(watch) {
            Asked::Launcher(h) => Some(h),
            // подтвердил другой пользователь Windows: за его процессом не уследить, ждём «stop» и конец winws
            Asked::OtherUser => None,
            Asked::Gone => return code::GONE,
        };
        let ready = open_event(&watch.event("ready"), EVENT_MODIFY_STATE);
        let stop = open_event(&watch.event("stop"), SYNCHRONIZATION_SYNCHRONIZE);
        let (Some(ready), Some(stop)) = (ready, stop) else { return code::GONE };
        // 0.7.3: VPN и чужие «запреты» (игрок согласился в окне): найти заново по вшитому списку, выгрузить
        let restore = if stop_others {
            let r = crate::conflicts::stop_all(&crate::conflicts::find());
            std::thread::sleep(Duration::from_millis(1000));
            r
        } else {
            Vec::new()
        };
        let back = |code: i32| {
            crate::conflicts::restore_all(&restore);
            code
        };
        if winws_running() {
            return back(code::ALREADY);
        }
        let files = match verified_files(src, BINS) {
            Ok(f) => f,
            Err(c) => return back(c),
        };
        let dir = run_dir();
        if let Err(c) = install(&dir, &files) {
            return back(c);
        }
        let Some(job) = kill_on_close_job() else { return back(code::COPY) };
        let log = std::fs::File::create(dir.join("winws.log")).ok();
        let mut cmd = std::process::Command::new(dir.join("winws.exe"));
        cmd.args(args(&dir)).current_dir(&dir).creation_flags(CREATE_NO_WINDOW).stdin(std::process::Stdio::null());
        match log.as_ref().and_then(|f| Some((f.try_clone().ok()?, f.try_clone().ok()?))) {
            Some((o, e)) => {
                cmd.stdout(o).stderr(e);
            }
            None => {
                cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            }
        }
        let Ok(mut child) = cmd.spawn() else { return back(code::WINWS_DIED) };
        unsafe { AssignProcessToJobObject(raw(&job), child.as_raw_handle() as HANDLE) };
        std::thread::sleep(SETTLE);
        if !matches!(child.try_wait(), Ok(None)) {
            return back(code::WINWS_DIED);
        }
        unsafe { SetEvent(raw(&ready)) };
        let winws = child.as_raw_handle() as HANDLE;
        let mut handles = vec![raw(&stop), winws];
        if let Some(l) = launcher.as_ref() {
            handles.push(raw(l));
        }
        unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, INFINITE) };
        let _ = child.kill();
        let _ = child.wait();
        drop(job);
        // 0.7.3: что выгрузили при включении (свой zapret игрока, службы VPN) — обратно
        back(code::OK)
    }

    /// Запускает повышенную копию (один запрос Windows) и ждёт, пока winws заработает. Ok(Some) — копия осталась и снимет
    /// winws сама; Ok(None) не бывает (копия без слежки тоже ждёт «stop»). Err: Cancelled — «Нет» на запросе; Failed —
    /// копия завершилась с ошибкой (код — в `last_code`).
    pub fn request(src: &Path, owner: isize, stop_others: bool) -> Result<Option<Helper>, Refused> {
        let ask = Ask::new()?;
        let tail = if stop_others { " --stop-others" } else { "" };
        let process = start_elevated(&format!("--coldz-net \"{}\" {}{tail}", src.display(), ask.watch.args()), owner)?;
        let h = raw(&process);
        let out = ask.wait(process, READY_TIMEOUT);
        if out.is_err() {
            let mut c: u32 = 1;
            unsafe { windows_sys::Win32::System::Threading::GetExitCodeProcess(h, &mut c) };
            LAST_CODE.store(c, std::sync::atomic::Ordering::Relaxed);
        }
        out
    }

    pub(super) static LAST_CODE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
}

/// Код выхода повышенной копии при последней неудаче (для журнала и окна).
pub fn last_code() -> u32 {
    #[cfg(windows)]
    return win::LAST_CODE.load(std::sync::atomic::Ordering::Relaxed);
    #[allow(unreachable_code)]
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("coldz-net-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_and_nets() {
        assert!(valid_name("cfx.re"));
        assert!(valid_name("cfx-content.akamaized.net"));
        assert!(!valid_name("*.cfx.re"));
        assert!(!valid_name("CFX.re"));
        assert!(!valid_name("localhost"));
        assert!(!valid_name("a b.c"));
        assert!(!valid_name("--wf-tcp=1"));
        assert!(valid_net("23.192.0.0/11"));
        assert!(valid_net("::1"));
        assert!(valid_net("fc00::/7"));
        assert!(valid_net("92.118.11.28"));
        assert!(!valid_net("23.192.0.0/33"));
        assert!(!valid_net("1.2.3"));
        assert!(!valid_net("--ipset=x"));
    }

    #[test]
    fn lists_are_checked_line_by_line() {
        assert_eq!(clean_list(b"\xef\xbb\xbfcfx.re\r\n# x\n\nfivem.net\n", Kind::Names).unwrap(), "cfx.re\nfivem.net\n");
        assert!(clean_list(b"cfx.re\n--dpi-desync=fake\n", Kind::Names).is_none());
        assert!(clean_list(b"1.2.3.0/24\ncfx.re\n", Kind::Nets).is_none());
        assert!(clean_list(b"\xff\xfe", Kind::Names).is_none());
    }

    #[test]
    fn winws_args_name_only_our_files() {
        let dir = Path::new("C:\\Program Files\\COLDZ\\net-1.9.8b");
        let a = args(dir);
        assert_eq!(a[0], "--wf-tcp=80,443,1024-65535");
        assert_eq!(a.iter().filter(|x| *x == "--new").count(), 6);
        for x in a.iter().filter(|x| k_is_file(x)) {
            let path = x.split_once('=').unwrap().1;
            let p = Path::new(path);
            assert_eq!(p.parent(), Some(dir), "{x}");
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            assert!(BINS.iter().any(|b| b.0 == name) || LISTS.iter().any(|l| l.0 == name), "{x}");
        }
        // 0.7.3: Discord есть (голос и медиа), Google нет
        assert!(a.iter().any(|x| x == "--filter-l7=discord,stun") && a.iter().any(|x| x == "--hostlist-domains=discord.media"));
        assert!(!a.iter().any(|x| x.contains("list-google")));
        assert!(HOSTS.contains(&"discord.com") && HOSTS.contains(&"discord.gg"));
    }

    fn k_is_file(x: &str) -> bool {
        ["--hostlist=", "--hostlist-exclude=", "--ipset=", "--ipset-exclude=", "--dpi-desync-fake-"].iter().any(|k| x.starts_with(k))
    }

    /// Поддельный «выпуск»: zip с папкой, как у настоящего, и свои хеши.
    fn fake_zip(bins: &[(&str, &[u8])], lists: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            for (n, b) in bins {
                z.start_file(format!("zapret-discord-youtube-1.9.8b/bin/{n}"), o).unwrap();
                z.write_all(b).unwrap();
            }
            for (n, b) in lists {
                z.start_file(format!("zapret-discord-youtube-1.9.8b/lists/{n}"), o).unwrap();
                z.write_all(b).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn ipset_extra_is_clean_and_big() {
        // каждая строка файла (кроме комментариев) — сеть, иначе повышенная копия не примет ipset-all
        assert!(clean_list(IPSET_EXTRA.as_bytes(), Kind::Nets).is_some());
        assert!(ipset_extra().count() > 9000);
        // сервер COLDZ и сайт в общий список не попали (их и так исключает ipset-exclude)
        for ip in ["92.118.11.28", "46.247.40.34"] {
            assert!(!ipset_extra().any(|n| n == ip || n == format!("{ip}/32")));
        }
    }

    #[test]
    fn prepare_takes_only_a_matching_archive() {
        let dir = tmp("prepare");
        let exe = b"MZ fake winws".as_slice();
        let sha = sha256_hex(exe);
        let bins = [("winws.exe", sha.as_str())];
        let lists: &[(&str, &[u8])] = &[
            ("ipset-all.txt", b"203.0.113.113/32\n"),
            ("ipset-all.txt.backup", b"23.192.0.0/11\n104.16.0.0/14\n"),
            ("list-exclude.txt", b"vk.com\n"),
            ("ipset-exclude.txt", b"10.0.0.0/8\n"),
        ];
        let z = fake_zip(&[("winws.exe", exe)], lists);
        let zsha = sha256_hex(&z);
        // чужой хеш архива — ничего не пишется
        assert_eq!(prepare_with(&dir, || Ok(z.clone()), &"0".repeat(64), &bins), Err(PrepareError::Bad));
        assert!(!dir.join("winws.exe").exists());
        // сеть
        assert_eq!(prepare_with(&dir, || Err(PrepareError::Network), &zsha, &bins), Err(PrepareError::Network));
        // свой
        assert_eq!(prepare_with(&dir, || Ok(z.clone()), &zsha, &bins), Ok(true));
        assert_eq!(std::fs::read(dir.join("winws.exe")).unwrap(), exe);
        // полный ipset взят из .backup
        assert_eq!(std::fs::read_to_string(dir.join("ipset-all.txt.orig")).unwrap(), "23.192.0.0/11\n104.16.0.0/14\n");
        // второй раз не качает
        assert_eq!(prepare_with(&dir, || panic!("no download"), &zsha, &bins), Ok(false));
        // списки: свои имена и IP сервера в исключениях
        let ip: std::net::IpAddr = "92.118.11.28".parse().unwrap();
        write_lists(&dir, &["extra.example.com".into(), "BAD NAME".into(), "lambda.fivem.net".into()], &[ip]).unwrap();
        let hosts = std::fs::read_to_string(dir.join("hosts.txt")).unwrap();
        assert!(hosts.starts_with("discord.com\n") && hosts.contains("extra.example.com") && !hosts.contains("BAD"));
        // 0.9.2: имена входа FiveM winws не трогает: их нет в своём списке, они в исключениях
        assert!(!hosts.lines().any(fivem_name), "{hosts}");
        let exclude = std::fs::read_to_string(dir.join("list-exclude.txt")).unwrap();
        assert!(exclude.starts_with("vk.com\n") && FIVEM_EXCLUDE.iter().all(|x| exclude.lines().any(|l| l == *x)), "{exclude}");
        assert!(std::fs::read_to_string(dir.join("ipset-exclude.txt")).unwrap().ends_with("92.118.11.28\n"));
        // 0.7.5: сети Telegram дописаны к полному ipset
        let all = std::fs::read_to_string(dir.join("ipset-all.txt")).unwrap();
        assert!(all.starts_with("23.192.0.0/11\n") && all.contains("149.154.160.0/20\n"));
        // 0.9.4: вшитые сети дописаны, все строки годные, без повторов
        assert!(all.lines().any(|l| l == "101.0.112.0/21"), "нет сети из ipset-extra");
        assert!(all.lines().all(valid_net));
        let uniq: std::collections::HashSet<&str> = all.lines().collect();
        assert_eq!(uniq.len(), all.lines().count());
        // повышенная копия принимает эти файлы
        let files = verified_files(&dir, &bins).unwrap();
        assert_eq!(files.len(), 1 + LISTS.len());
        // подменённый бинарник — отказ
        std::fs::write(dir.join("winws.exe"), b"MZ evil").unwrap();
        assert_eq!(verified_files(&dir, &bins).unwrap_err(), code::NOT_OURS);
        std::fs::write(dir.join("winws.exe"), exe).unwrap();
        // строка-параметр в списке — отказ
        std::fs::write(dir.join("hosts.txt"), "cfx.re\n--wf-l3=ipv4\n").unwrap();
        assert_eq!(verified_files(&dir, &bins).unwrap_err(), code::NOT_OURS);
        // архив с чужим бинарником под верным хешем архива — отказ по хешу файла
        let z2 = fake_zip(&[("winws.exe", b"MZ other")], lists);
        let d2 = tmp("prepare2");
        assert_eq!(prepare_with(&d2, || Ok(z2.clone()), &sha256_hex(&z2), &bins), Err(PrepareError::Bad));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&d2);
    }

    #[test]
    fn install_removes_strangers() {
        let dir = tmp("install");
        std::fs::write(dir.join("version.dll"), b"planted").unwrap();
        std::fs::write(dir.join("winws.log"), b"old").unwrap();
        install(&dir, &[("winws.exe".into(), b"MZ".to_vec())]).unwrap();
        assert!(!dir.join("version.dll").exists());
        assert!(dir.join("winws.log").exists());
        assert_eq!(std::fs::read(dir.join("winws.exe")).unwrap(), b"MZ");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn built_in_table_is_sane() {
        assert_eq!(ZIP_SHA256.len(), 64);
        assert!(BINS.iter().all(|(_, s)| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())));
        assert!(HOSTS.iter().all(|h| valid_name(h)));
        assert!(FIVEM_EXCLUDE.iter().all(|h| valid_name(h)) && !HOSTS.iter().any(|h| fivem_name(h)));
        assert!(fivem_name("lambda.fivem.net") && fivem_name("cfx.re") && !fivem_name("notcfx.re") && !fivem_name("discord.com"));
        assert!(TELEGRAM_NETS.iter().all(|n| valid_net(n)));
        assert!(HOSTS.contains(&"telegram.org") && HOSTS.contains(&"t.me"));
        assert!(ZIP_URL.starts_with("https://github.com/Flowseal/zapret-discord-youtube/releases/download/1.9.8b/"));
    }
}
