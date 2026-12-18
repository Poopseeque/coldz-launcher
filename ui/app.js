// COLDZ launcher UI. All real work (FiveM, network, updates) is done in Rust
// through invoke(); this file only draws the screen.
// Opened in a normal browser (no Tauri), it runs on preview data so the look can be checked.
(function () {
  const T = window.__TAURI__ || previewTauri();
  const invoke = T.core.invoke;
  const appWindow = T.window.getCurrentWindow();
  const $ = (id) => document.getElementById(id);

  const STATUS_EVERY_MS = 20000;
  const FIVEM_POLL_MS = 5000;   // while FiveM is missing: notice the install by itself
  const LANGS = ["ru", "en", "es", "pt-BR"];

  let lang = "ru";
  let cfg = null;
  let fivemInstalled = false;
  let newsData = null;
  let newsSource = "bundled";
  let fivemMessage = null;   // { key, until }
  let busy = false;
  // 10.12.2026 (src-tauri/src/trapretry.rs): automatic «Играть» after FiveM's «Early-exit trap», counted since the last
  // «Играть» the player pressed himself. 0.9.8: also after «Error updating FiveM», 0.9.9: and after FiveM's failed sign-in:
  // one count for all three, cleared only by a «Играть» of the player (no loop)
  let trapAuto = 0;
  // 0.9.5 (src-tauri/src/signinfail.rs): FiveM wrote «Failed to connect to authentication services» after this «Играть»:
  // once per start (every «Играть» clears it, 0.9.9 also the automatic one: the next start may fail again and be retried)
  let signinFailSeen = false;
  let address = "";          // address in use ("" = not published yet)
  let route = null;          // 0.3.5: "main" | "reserve" | "none" | null (src-tauri/src/route.rs)
  let tab = "home";          // 0.8.0: the tabs of the title bar: home | news | rules | help | support
  let pingMs = null;         // 0.8.0: the ping of the last status (the «Помощь» chip; the status line has no ping)
  // 0.5.0: { restartIn, at } (server_info, once a minute); 0.5.3: online graph removed; 0.8.0: + the weather and the next
  // event (temp, hour, night, weather, event, eventIn), src-tauri/src/lib.rs `server_info`
  let serverInfo = null;
  const INFO_EVERY_MS = 60000;
  // 0.5.8: the launcher lives in the tray for days; news and launcher updates were asked only at the start, so a tray copy
  // never saw a new release. Asked again by themselves and when the window is opened.
  const NEWS_EVERY_MS = 30 * 60 * 1000;
  const NEWS_ON_FOCUS_MS = 10 * 60 * 1000;
  const UPDATE_EVERY_MS = 3 * 60 * 60 * 1000;
  const RESTART_WARN_S = 120;  // «Играть» asks this long before the restart
  let crashHint = null;      // 0.5.0: { key, detail, gb, at } after a fresh FiveM crash (src-tauri/src/support.rs)

  // ------------------------------------------------------------ language
  function storageGet(k) { try { return localStorage.getItem(k); } catch { return null; } }
  function storageSet(k, v) { try { localStorage.setItem(k, v); } catch { /* ignore */ } }

  function detectLang() {
    const saved = storageGet("lang");
    if (LANGS.includes(saved)) return saved;
    const nav = (navigator.language || "ru").toLowerCase();
    if (/^(ru|uk|be|kk)/.test(nav)) return "ru";
    if (nav.startsWith("es")) return "es";
    if (nav.startsWith("pt")) return "pt-BR";
    return "en";
  }

  function t(key, vars) {
    let s = (I18N[lang] && I18N[lang][key]) || I18N.ru[key] || key;
    if (vars) for (const [k, v] of Object.entries(vars)) s = s.replace(`{${k}}`, v);
    return s;
  }

  function applyLang() {
    document.documentElement.lang = lang;
    $("lang").value = lang;
    document.querySelectorAll("[data-i18n]").forEach((el) => { el.textContent = t(el.dataset.i18n); });
    document.querySelectorAll("[data-i18n-title]").forEach((el) => { el.title = t(el.dataset.i18nTitle); });
    document.querySelectorAll("[data-i18n-placeholder]").forEach((el) => { el.placeholder = t(el.dataset.i18nPlaceholder); });
    // 01.12: the line under COLDZ, words split by red dots
    const tag = $("tagline");
    tag.replaceChildren();
    t("tagline").split("|").forEach((w, i) => {
      if (i) tag.append(el("i"));
      tag.append(el("span", "", w.trim()));
    });
    renderNick();
    renderStatusText();
    renderAddress();
    renderFivem();
    renderNews();
    renderRules();
    renderTabs();
    renderFeatured();
    renderSupport();
    renderNet();
    renderReport();
    renderSettings();
    renderGfx();
    renderPc();
    renderTexfix();
    renderRestart();
    if (!$("authfail").hidden) openAuthFail();
    renderWorld();
    renderPlayLine();
    renderWizard();
    renderTiles();
    renderUpdate();
    if (cfg) renderLinks();   // 20.11: Instagram button follows the window language
  }

  // ------------------------------------------------------------ status + address
  function renderStatusText() {
    const state = $("status").dataset.state;
    const key = { online: "online", offline: "offline", unset: "unset" }[state] || "checking";
    $("status-text").textContent = t(key);
  }

  function renderAddress() {
    const text = $("address-text");
    text.replaceChildren();
    if (address) {
      text.append(t("address") + " ", el("b", null, address));
    } else {
      text.textContent = t("address_unknown");
    }
    $("btn-copy").hidden = !address;
    $("btn-copy").textContent = t("copy");
    // 0.3.5: which route «Играть» uses (main server / reserve route); nothing while not chosen or nothing answered
    const shown = address && (route === "main" || route === "reserve");
    $("route-text").hidden = !shown;
    $("route-text").dataset.route = shown ? route : "";
    $("route-text").textContent = shown ? t("route_" + route) : "";
  }

  async function refreshStatus() {
    try {
      const s = await invoke("server_status");
      address = s.address || "";
      route = s.route || null;
      $("status").dataset.state = !address ? "unset" : s.online ? "online" : "offline";
      $("players").textContent = s.online ? s.players : "—";
      $("max-players").textContent = s.maxPlayers || (cfg && cfg.maxPlayers) || 48;
      pingMs = s.online && s.pingMs != null ? s.pingMs : null;
    } catch (e) {
      $("status").dataset.state = "offline";
      pingMs = null;
    }
    renderStatusText();
    renderAddress();
    renderFivem();
    renderTiles();
  }

  async function copyAddress() {
    if (!address) return;
    let ok = false;
    try { await navigator.clipboard.writeText(address); ok = true; } catch { /* fallback below */ }
    if (!ok) {
      const area = el("textarea");
      area.value = address;
      document.body.append(area);
      area.select();
      try { ok = document.execCommand("copy"); } catch { ok = false; }
      area.remove();
    }
    if (ok) {
      $("btn-copy").textContent = t("copied");
      setTimeout(() => { $("btn-copy").textContent = t("copy"); }, 1500);
    }
  }

  // ------------------------------------------------------------ nickname (13.11)
  // The nick on the server: sent to our server on "Play" (src-tauri/src/nick.rs), empty = the FiveM name.
  // Same rules as the server (winter-server z_menu/shared/nick.lua) and nick.rs: Latin and Cyrillic letters, digits,
  // space, - and _; at least one letter or digit; up to 40 bytes. Staff words ("admin"...) are checked by the server.
  const NICK_MAX_BYTES = 40;
  const NICK_ALLOWED = /^[0-9A-Za-z \-_А-яЁё]+$/;
  const NICK_ALNUM = /[0-9A-Za-zА-яЁё]/;
  const NICK_REASONS = ["chars", "long", "reserved", "often"];
  let nickNote = null;       // the server's answer under the field: { key, vars, state }

  function nickCheck(raw) {
    const nick = String(raw || "").replace(/\s+/g, " ").trim();
    if (!nick) return { nick };
    if (!NICK_ALLOWED.test(nick) || !NICK_ALNUM.test(nick)) return { error: "chars" };
    if (new TextEncoder().encode(nick).length > NICK_MAX_BYTES) return { error: "long" };
    return { nick };
  }

  function nickInvalid() { return !!nickCheck($("nick").value).error; }

  function renderNick() {
    const box = $("nick-box");
    const hint = $("nick-hint");
    const c = nickCheck($("nick").value);
    if (c.error) {
      box.dataset.state = "bad";
      hint.textContent = t("nick_" + c.error);
    } else if (nickNote) {
      box.dataset.state = nickNote.state;
      hint.textContent = t(nickNote.key, nickNote.vars);
    } else {
      box.dataset.state = "";
      hint.textContent = t(c.nick ? "nick_hint" : "nick_hint_empty");
    }
  }

  // Tells the server the nick. false — the server said no (the reason is shown under the field): FiveM is not started.
  // No answer (old server, no internet) — FiveM starts anyway with the nick the player already had.
  async function sendNick(nick) {
    let res;
    try {
      res = await invoke("send_nick", { nick });
    } catch (err) {
      nickNote = { key: err === "long" ? "nick_long" : "nick_chars", state: "bad" };
      return false;
    }
    if (res && res.status === "rejected") {
      nickNote = { key: "nick_" + (NICK_REASONS.includes(res.reason) ? res.reason : "bad"), state: "bad" };
      return false;
    }
    nickNote = res && res.status === "ok"
      ? { key: res.nick ? "nick_sent" : "nick_sent_fivem", vars: { n: res.nick }, state: "ok" }
      : { key: "nick_unreachable", state: "" };
    return true;
  }

  function onNickInput() {
    nickNote = null;
    renderNick();
    renderFivem();
  }

  // ------------------------------------------------------------ FiveM + play
  function renderFivem() {
    const box = $("fivem");
    const text = $("fivem-text");
    const actions = $("fivem-actions");
    $("play").disabled = busy || !fivemInstalled || !address || nickInvalid();
    const showing = !!(fivemMessage && Date.now() < fivemMessage.until);
    // «Закрыть FiveM» — только пока висит сообщение «FiveM завис» (stuck)
    $("fivem-stuck").hidden = !(showing && fivemMessage.stuck);
    $("fivem-net").hidden = true;
    $("fivem-hint").hidden = true;
    $("fivem-storage").hidden = true;
    $("storage-bar").hidden = true;
    delete box.dataset.step;
    // 0.6.0: «Играть» starts the help with the connection: the download, then «Windows спросит разрешение»
    if (netfixStep) {
      box.dataset.state = "via";
      box.dataset.step = netfixStep;
      text.textContent = t("netfix_" + netfixStep);
      actions.hidden = true;
      return;
    }
    // 0.5.7: «Играть» connects through the COLDZ server: one line per step («Windows спросит разрешение» before it asks)
    if (viaStep) {
      box.dataset.state = "via";
      box.dataset.step = viaStep;
      text.textContent = t("via_" + viaStep);
      actions.hidden = true;
      return;
    }
    // 0.5.4: the game file for the server is being downloaded (or stopped): that line and its buttons
    if (storageUi) {
      const s = storageUi;
      box.dataset.state = s.running || s.error === "cancelled" ? "message" : "net";
      text.textContent = storageText();
      actions.hidden = true;
      $("fivem-storage").hidden = false;
      $("btn-storage-cancel").hidden = !s.running;
      $("btn-storage-skip").hidden = !!s.running;
      $("storage-bar").hidden = !s.running;
      $("storage-bar-fill").style.width = (s.total ? Math.min(100, (s.done / s.total) * 100) : 0).toFixed(1) + "%";
      return;
    }
    if (showing) {
      box.dataset.state = "message";
      text.textContent = t(fivemMessage.key, { a: address || "—" }) + (fivemMessage.also ? " " + t(fivemMessage.also) : "")
        + (fivemMessage.extra ? " " + fivemMessage.extra : "");
      actions.hidden = true;
      return;
    }
    fivemMessage = null;
    if (box.dataset.state === "checking" && !cfg) {
      text.textContent = t("fivem_checking");
      return;
    }
    // 0.3.4: the last connection check says FiveM will not start or join: that line instead of «можно играть».
    // «Играть» stays enabled (0.5.7: it fixes what it can by itself, the rest is one card).
    const advice = fivemInstalled ? netAdvice(net.report) : null;
    if (advice) {
      box.dataset.state = net.running ? "netcheck" : net.report.plan === "via" ? "via" : "net";
      text.textContent = t(net.running ? "net_checking_short" : advice);
      actions.hidden = true;
      // 0.5.7: «Играть» takes care of it itself: no links, so the line fits together with the update notice
      $("fivem-net").hidden = net.report.plan === "via";
      $("btn-net-retry").disabled = !!net.running;
      return;
    }
    // 0.5.0: after a fresh FiveM crash, one simple line about the likely cause (until the player hides it)
    const hint = fivemInstalled ? visibleHint() : null;
    if (hint) {
      box.dataset.state = "hint";
      text.textContent = hintText(hint);
      actions.hidden = true;
      $("fivem-hint").hidden = false;
      return;
    }
    box.dataset.state = fivemInstalled ? "ok" : "missing";
    text.textContent = t(fivemInstalled ? "fivem_found" : "fivem_missing");
    actions.hidden = fivemInstalled;
  }

  // ------------------------------------------------------------ game file for the server (0.5.4, storage.rs)
  // FiveM's override update.rpf (1.4 GB for a server on 3258 with a fresh GTA): downloaded before FiveM starts, so FiveM
  // does not download it inside the game. null | { done, total, phase: "download"|"check", running, error }
  let storageUi = null;
  const STORAGE_ERRORS = { cancelled: "storage_paused", network: "storage_network", remote: "storage_remote", bad: "storage_bad", space: "storage_space", disk: "storage_disk" };
  function storageText() {
    const s = storageUi;
    const v = { d: Math.round(s.done / 1e6), t: Math.round(s.total / 1e6), g: Math.max(1, Math.ceil((s.total - s.done) / 1e9 + 0.5)) };
    if (s.running) return t(s.phase === "check" ? "storage_checking" : "storage_progress", v);
    return t(STORAGE_ERRORS[s.error] || "storage_network", v);
  }
  // true: the file is there now (or nothing to do any more): go on to FiveM
  async function downloadStorage(need) {
    storageUi = { done: need.have || 0, total: need.total, phase: "download", running: true, error: null };
    renderFivem();
    try {
      await invoke("storage_download");
      storageUi = null;
      renderFivem();
      return true;
    } catch (err) {
      if (err === "none") {
        storageUi = null;
        return true;
      }
      storageUi = Object.assign({}, storageUi, { running: false, error: String(err) });
      renderFivem();
      return false;
    }
  }
  function onStorageProgress(p) {
    if (!storageUi || !storageUi.running || !p) return;
    Object.assign(storageUi, p);
    renderFivem();
  }

  // ------------------------------------------------------------ crash hint + support report (0.5.0)
  const hintId = (h) => h.key + ":" + h.at;
  function visibleHint() {
    return crashHint && storageGet("hintHidden") !== hintId(crashHint) ? crashHint : null;
  }
  function hintText(h) {
    return t("hint_" + h.key, { f: h.detail ? " (" + h.detail + ")" : "", d: h.detail, g: h.gb, p: h.detail });
  }
  function hideHint() {
    if (crashHint) storageSet("hintHidden", hintId(crashHint));
    renderFivem();
  }
  async function loadHint() {
    try { crashHint = (await invoke("crash_hint")) || null; } catch { crashHint = null; }
    renderFivem();
  }

  function formatSize(n) {
    if (n >= 1024 * 1024 * 1024) return (n / 1024 / 1024 / 1024).toFixed(1) + " " + t("unit_gb");
    if (n >= 1024 * 1024) return (n / 1024 / 1024).toFixed(1) + " " + t("unit_mb");
    if (n >= 1024) return Math.round(n / 1024) + " " + t("unit_kb");
    return n + " " + t("unit_b");
  }
  // 0.8.0: video memory as players know it, the size on the box (src-tauri/src/texbudget.rs `gigabytes`): Windows
  // reports a little less, 31.4 GiB for a 32 GB card
  function boxGb(n) {
    return Math.floor((n + 717 * 1024 * 1024) / (1024 * 1024 * 1024));
  }

  // ------------------------------------------------------------ restart notice (0.5.0; online graph removed in 0.5.3)
  // Seconds left until the announced restart, counted from when the server answered. null: none announced.
  function restartLeft() {
    if (!serverInfo || serverInfo.restartIn == null) return null;
    const left = serverInfo.restartIn - (Date.now() - serverInfo.at) / 1000;
    return left > -60 ? left : null;
  }
  // 0.9.0 (README 7ч): the server's line («Техработы до 18:00», znotice or F10), while it lives. The same place as the
  // restart: one line, not two. A restart within the hour wins (it counts down to the minute); the line is then the hint
  function noticeText() {
    if (!serverInfo || !serverInfo.notice || serverInfo.noticeLeft == null) return "";
    return serverInfo.noticeLeft - (Date.now() - serverInfo.at) / 1000 > 0 ? serverInfo.notice : "";
  }
  function renderRestart() {
    const left = restartLeft();
    const shown = left != null && left <= 3600;
    const notice = noticeText();
    const line = $("restart-text");
    line.hidden = !shown && !notice;
    line.textContent = shown ? (left < 60 ? t("restart_now") : t("restart_in", { n: Math.ceil(left / 60) })) : notice;
    line.title = notice;
    line.classList.toggle("status__notice", !shown && !!notice);
    if (!$("restart").hidden) {
      $("restart-card-text").textContent = left != null && left < 60 ? t("restart_text_now") : t("restart_text", { n: Math.max(1, Math.ceil((left || 0) / 60)) });
    }
  }
  async function refreshInfo() {
    try {
      const i = await invoke("server_info");
      serverInfo = i ? Object.assign({}, i, { at: Date.now() }) : null;
    } catch { serverInfo = null; }
    renderRestart();
    renderWorld();
    refreshPlayLine();
  }

  // 0.9.0 (src-tauri/src/launchapi.rs, README 7х): one line under «Играть»: the queue when the server is full («Вы 8-й в
  // очереди, ~4 мин»; a subscriber: «очередь без ожидания»), else who of the clan plays now. Nothing known: no line
  let playLines = null;
  async function refreshPlayLine() {
    try { playLines = await invoke("play_lines"); } catch { playLines = null; }
    renderPlayLine();
  }
  function renderPlayLine() {
    const line = $("play-line");
    const qd = playLines && playLines.queue;
    const cl = playLines && playLines.clan;
    let text = "";
    let kind = "";
    if (qd) {
      kind = "queue";
      if (qd.priority) text = qd.position ? t("queue_priority_pos", { n: qd.position }) : t("queue_priority");
      else if (qd.position) text = qd.minutes ? t("queue_pos", { n: qd.position, m: qd.minutes }) : t("queue_pos_nomin", { n: qd.position });
      else text = t("queue_full");
    } else if (cl && cl.online && cl.online.length) {
      kind = "clan";
      text = t("clan_online", { names: cl.online.join(", ") });
    }
    line.hidden = !text;
    line.textContent = text;
    line.title = cl && kind === "clan" ? cl.name + ": " + cl.online.join(", ") : text;
    line.dataset.kind = kind;
  }

  // 0.8.0: the weather and the next event in the status line (server_info: /info.json vars of z_menu worldinfo.lua). The words
  // are the window's own, by the server's keys; an unknown key shows no word. Nothing known (an older server): no cell.
  // The in-game clock runs fast (a game minute is ~10 s), so only the part of the day is shown, not the minute.
  const WEATHER = ["blizzard", "snow", "xmas", "snowlight", "foggy", "overcast", "clouds", "clear", "extrasunny", "clearing", "rain", "thunder", "smog", "halloween"];
  const EVENTS = ["crash", "plane", "train", "ifv", "humvee", "convoy", "drone", "squad", "bighorde"];
  function eventLeft() {
    if (!serverInfo || serverInfo.eventIn == null || !serverInfo.event) return null;
    const left = serverInfo.eventIn - (Date.now() - serverInfo.at) / 1000;
    return left > 0 ? left : null;
  }
  function renderWorld() {
    const i = serverInfo || {};
    const w = String(i.weather || "").toLowerCase();
    const sky = WEATHER.includes(w) ? t("weather_" + w) : "";
    let part = "";
    if (i.night === true) part = t("world_night");
    else if (i.hour != null) part = t(i.hour >= 5 && i.hour < 12 ? "world_morning" : i.hour < 18 && i.hour >= 12 ? "world_day" : i.hour >= 18 && i.hour < 22 ? "world_evening" : "world_night");
    else if (i.night === false) part = t("world_day");
    const left = eventLeft();
    const ev = left != null ? t("world_in", { s: t(EVENTS.includes(i.event) ? "event_" + i.event : "event_other"), n: Math.max(1, Math.ceil(left / 60)) }) : "";
    const temp = i.temp != null ? (i.temp < 0 ? "−" : "") + Math.abs(i.temp) + "°" : "";
    const box = $("world");
    box.hidden = !(temp || sky || part || ev);
    $("world-temp").textContent = temp;
    $("world-temp").hidden = !temp;
    $("world-time").textContent = part;
    $("world-sky").textContent = sky;
    $("world-dot").hidden = !(part && sky);
    $("world-event").textContent = ev;
    $("world-event").hidden = !ev;
    box.title = [t("world_kick"), [part, sky].filter(Boolean).join(", "), ev].filter(Boolean).join("\n");
  }
  function openRestart() {
    $("restart").hidden = false;
    renderRestart();
    $("btn-restart-close").focus();
  }
  function formatTime(unix) {
    try { return new Intl.DateTimeFormat(lang, { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" }).format(new Date(unix * 1000)); }
    catch { return ""; }
  }

  const report = { plan: null, busy: false, result: null };
  async function openReport(fromSettings) {
    backToSettings = fromSettings === true;
    $("settings").hidden = true;
    $("report").hidden = false;
    report.plan = null;
    report.result = null;
    $("report-dump").checked = false;
    renderReport();
    $("btn-report-close").focus();
    try { report.plan = await invoke("support_preview"); } catch (e) { console.warn("report:", e); report.plan = { files: [], dump: null, dumpsToday: 0 }; }
    renderReport();
  }
  function renderReport() {
    if ($("report").hidden) return;
    const list = $("report-list");
    list.replaceChildren();
    const p = report.plan;
    if (!p) {
      const li = el("li");
      li.dataset.state = "wait";
      li.append(el("span", null, t("report_loading")), el("span", "netlist__state", ""));
      list.append(li);
    } else {
      for (const f of p.files || []) {
        const li = el("li");
        li.dataset.state = "ok";
        const system = f.name === "system.txt";
        li.append(el("span", null, system ? f.name + ": " + t("report_system") : f.name), el("span", "netlist__state", system ? "" : formatSize(f.size)));
        list.append(li);
      }
    }
    const dump = p && p.dump;
    $("report-dump-box").hidden = !dump;
    if (dump) $("report-dump-text").textContent = t("report_dump", { s: formatSize(dump.size), d: formatTime(dump.at) });
    $("report-dumps").hidden = !(p && p.dumpsToday > 0);
    if (p) $("report-dumps").textContent = t("report_dumps", { n: p.dumpsToday });
    const r = report.result;
    $("report-result").hidden = !r;
    if (r) {
      $("report-result").dataset.state = r.ok ? "ok" : "bad";
      $("report-result").textContent = r.ok ? t("report_done", { n: r.name }) : t("report_failed");
    }
    const make = $("btn-report-make");
    make.disabled = !p || report.busy;
    make.textContent = t(report.busy ? "report_making" : "report_make");
  }
  async function makeReport() {
    if (report.busy || !report.plan) return;
    report.busy = true;
    renderReport();
    try {
      const done = await invoke("support_create", { withDump: $("report-dump").checked });
      report.result = { ok: true, name: done.name };
    } catch (e) {
      console.warn("report:", e);
      report.result = { ok: false };
    }
    report.busy = false;
    renderReport();
  }

  function openSettings() {
    $("settings").hidden = false;
    gfxStatus = null;
    renderSettings();
    renderGfx();
    $("btn-settings-close").focus();
    refreshGfx();
    gtaStatus = null;
    refreshGta();
    helperNote = null;
    refreshHelper();
  }

  // ------------------------------------------------------------ 0.9.1: the GTA folder FiveM uses (README 7ы)
  // For players with two copies of GTA 5: «Настройки» shows the folder FiveM starts and changes it (the Windows dialog for
  // GTA5.exe, or one click on another copy the launcher knows). Rust writes only `IVPath` of CitizenFX.ini, only while
  // FiveM is closed (src-tauri/src/lib.rs set_gta_folder).
  let gta = null;         // GtaFolder from Rust
  let gtaStatus = null;   // { key, bad }
  async function refreshGta() {
    try { gta = await invoke("gta_folder"); } catch { gta = null; }
    renderGta();
  }
  function renderGta() {
    if ($("settings").hidden) return;
    const g = gta || {};
    const path = $("gta-path");
    const state = $("gta-state");
    path.hidden = !g.path;
    if (g.path) path.textContent = g.path;
    const stateKey = !g.fivem ? "gta_no_fivem" : !g.path ? "gta_folder_none" : !g.ok ? "gta_folder_missing" : null;
    state.hidden = !stateKey;
    if (stateKey) { state.textContent = t(stateKey); state.dataset.state = g.fivem && !g.path ? "" : "bad"; }
    $("btn-gta-change").disabled = !g.fivem;
    const others = g.fivem ? g.others || [] : [];
    $("gta-others-row").hidden = others.length === 0;
    const box = $("gta-others");
    box.textContent = "";
    for (const dir of others) {
      const b = document.createElement("button");
      b.className = "btn btn--sm";
      b.textContent = dir;
      b.onclick = () => changeGta(dir);
      box.appendChild(b);
    }
    const st = $("gta-status");
    st.hidden = !gtaStatus;
    if (gtaStatus) { st.textContent = t(gtaStatus.key); st.dataset.state = gtaStatus.bad ? "bad" : "ok"; }
  }
  const GTA_ERRORS = { fivem_running: 1, no_fivem: 1, not_gta: 1, gta_enhanced: 1, chars: 1, read_only: 1, save_failed: 1 };
  // dir: one of the other copies; null: the Windows dialog. Returns GtaFolder after a change, null otherwise.
  async function changeGta(dir) {
    const btn = $("btn-gta-change");
    btn.disabled = true;
    let res = null;
    const before = gta && gta.path;
    try {
      res = await invoke("set_gta_folder", { dir: dir || null, title: t("gta_pick_title") });
      if (res) {
        gta = res;
        gtaStatus = { key: before && res.path && before.toLowerCase() === res.path.toLowerCase() ? "gta_same" : "gta_changed", bad: false };
      }
    } catch (err) {
      const code = err === "no_fivem" ? "gta_no_fivem" : "gta_err_" + (GTA_ERRORS[err] ? err : "save_failed");
      gtaStatus = { key: code, bad: true };
    } finally {
      btn.disabled = false;
    }
    renderGta();
    return res;
  }
  function renderSettings() {
    if ($("settings").hidden) return;
    $("pref-tray").checked = !!prefs.tray;
    $("pref-netfix").checked = !!netfix.enabled;
    const state = netfix.external ? "netfix_external" : netfix.active ? "netfix_on" : netfix.enabled ? "netfix_waits" : null;
    $("netfix-state").hidden = !state;
    if (state) $("netfix-state").textContent = t(state);
    // 0.9.2: «Всегда входить через сервер COLDZ»: what it is doing now, or what went wrong at the last try
    // 0.9.9 (src-tauri/src/signinauto.rs): the box shows what «Играть» does (signinAuto), the player's choice or the launcher's
    // rule (the PC is in Russia, or it was needed here); under it one line: «turns on by itself», or the hint of 0.9.2
    $("pref-signin").checked = !!prefs.signinAuto;
    const byRule = prefs.signinAuto && prefs.signinReason !== "chosen";
    $("pref-signin-hint").textContent = t(byRule ? "pref_signin_auto" : "pref_signin_hint");
    const via = viaStep === "connect" ? "via_button" : viaStep === "prompt" || viaStep === "prompt_once" ? "via_" + viaStep : viaStopping || signinNote
      || (signinActive() ? "signin_always_on" : prefs.signinAuto ? "signin_always_waits" : null);
    $("signin-state").hidden = !via;
    if (via) $("signin-state").textContent = t(via);
    renderHelper();
  }

  // 0.9.9 (Александр 18.12: «Да, убирай окно», src-tauri/src/helper.rs, README 9): the Windows permission given once. One
  // line in «Связь»: given (with «Убрать»: one Windows prompt takes it back), or that Windows asks once; nothing for the
  // portable launcher or a standard user (they get the prompt as before).
  let helper = { granted: false, can: false, off: false };
  let helperNote = null;   // the key of what «Убрать» did
  let helperBusy = false;
  async function refreshHelper() {
    helper = (await invoke("helper_info").catch(() => null)) || helper;
    renderHelper();
  }
  function renderHelper() {
    const show = helper.granted || helper.can || !!helperNote;
    $("helper-row").hidden = !show;
    if (!show) return;
    const state = helper.granted ? "helper_granted" : helper.off ? "helper_off" : "helper_not_yet";
    $("helper-state").textContent = t(state) + (helperNote ? " " + t(helperNote) : "");
    // «Убрать» while it is given; «Разрешить» after he took it back (the next prompt gives it again)
    const allow = !helper.granted && helper.off && helper.can;
    $("btn-helper-remove").hidden = !helper.granted && !allow;
    $("btn-helper-remove").disabled = helperBusy;
    $("btn-helper-remove").textContent = t(helperBusy ? "helper_removing" : allow ? "helper_allow" : "helper_remove");
  }
  async function removeHelper() {
    if (helperBusy) return;
    if (!helper.granted) {
      helper = (await invoke("helper_allow").catch(() => null)) || helper;
      helperNote = null;
      renderHelper();
      return;
    }
    helperBusy = true;
    helperNote = null;
    renderHelper();
    try {
      helper = (await invoke("helper_remove")) || helper;
      helperNote = "helper_removed";
    } catch (e) {
      helperNote = String(e || "") === "cancelled" ? "helper_remove_cancelled" : "helper_remove_failed";
    }
    helperBusy = false;
    // the sign-in through the COLDZ server goes off with it
    const now = await invoke("signin_status").catch(() => null);
    if (now && net.report && net.report.signin) net.report.signin.active = !!now.active;
    renderSettings();
    renderFivem();
  }

  // ------------------------------------------------------------ 0.6.0: помощь со связью с FiveM (src-tauri/src/zapret.rs)
  // The checkbox in «Настройки»; «Играть» then starts it first: a one-time download, one Windows prompt, and it runs until
  // the launcher closes. A failure never stops «Играть»: FiveM starts as usual and the line says what happened.
  let netfix = { enabled: false, active: false, external: false, ready: false };
  let netfixStep = null;   // null | "download" | "prompt" (src-tauri/src/lib.rs `netfix-step`)
  // 0.9.2: «Играть» no longer tries it by itself for FiveM (0.6.1-0.9.1 did, for the plans via/noroute/cfx/via_bad): it does
  // not touch the FiveM sign-in any more (src-tauri/src/zapret.rs FIVEM_EXCLUDE), the COLDZ server carries that.
  const NETFIX_ERRORS = { network: "netfix_network", bad: "netfix_bad", disk: "netfix_disk", cancelled: "netfix_cancelled", driver: "netfix_driver", declined: "netfix_declined" };
  function onNetfixStep(step) {
    netfixStep = ["download", "prompt"].includes(step) ? step : null;
    renderFivem();
  }
  async function setNetfix(on) {
    if (on) netfixDeclined = false;
    try { netfix = (await invoke("netfix_set", { on })) || netfix; } catch (e) { console.warn("netfix:", e); }
    renderSettings();
  }
  // 0.7.3 (Александр 01.12): VPN и чужие «запреты» выгружаются перед нашей помощью, но сначала окно говорит, что именно
  // (src-tauri/src/conflicts.rs). Один запуск за раз: «Играть» и старт лаунчера ждут один и тот же.
  // 0.7.5 (Александр 01.12: «окошко … перед запуском что ваш дискорд будет работать … чтобы человек не пытался свою
  // запретку запустить … чтобы каждый раз напоминало»): окно перед каждым включением помощи, и когда выгружать нечего:
  // FiveM и Discord работают через помощь COLDZ, пока открыт лаунчер, свои программы не нужны. «Больше не спрашивать» убрано.
  // «Не сейчас» — до следующего запуска лаунчера не спрашиваем (снова — галочкой в «Настройках»).
  let netfixRunning = null;
  let netfixDeclined = false;
  function startNetfix() {
    if (!netfixRunning) netfixRunning = runNetfix().finally(() => { netfixRunning = null; });
    return netfixRunning;
  }
  async function runNetfix() {
    try {
      if (netfixDeclined) throw "declined";
      const found = (await invoke("netfix_conflicts").catch(() => [])) || [];
      if (!(await askConflicts(found))) {
        netfixDeclined = true;
        throw "declined";
      }
      netfix = (await invoke("netfix_start", { stopOthers: found.length > 0 })) || netfix;
      return null;
    } catch (e) {
      return NETFIX_ERRORS[String(e || "")] || "netfix_failed";
    } finally {
      onNetfixStep(null);
      renderSettings();
    }
  }
  function askConflicts(found) {
    return new Promise((resolve) => {
      const list = $("conflicts-list");
      list.textContent = "";
      for (const f of found) {
        const li = document.createElement("li");
        li.textContent = f.name + " (" + t(f.kind === "vpn" ? "conflict_vpn" : "conflict_other") + ")";
        list.appendChild(li);
      }
      const some = found.length > 0;
      list.hidden = !some;
      $("conflicts-text").textContent = t(some ? "conflicts_text" : "conflicts_none");
      $("conflicts-note").hidden = !some;
      $("btn-conflicts-go").textContent = t(some ? "conflicts_go" : "conflicts_go_plain");
      $("conflicts").hidden = false;
      $("btn-conflicts-go").focus();
      const done = (yes) => {
        $("conflicts").hidden = true;
        $("btn-conflicts-go").onclick = null;
        $("btn-conflicts-later").onclick = null;
        resolve(yes);
      };
      $("btn-conflicts-go").onclick = () => done(true);
      $("btn-conflicts-later").onclick = () => done(false);
    });
  }
  // 0.7.3: «при запуске лаунчера … загружал наш запрет»: помощь включена в «Настройках» (или включилась сама и помогла) —
  // она поднимается сразу при старте, не дожидаясь «Играть»
  async function netfixAtStart() {
    if (!netfix.enabled || netfix.active || busy) return;
    const err = await startNetfix();
    if (err && err !== "netfix_declined") showFivemMessage(err, 20000);
  }

  // ------------------------------------------------------------ 0.6.0: удалить FiveM начисто (src-tauri/src/reset.rs)
  let resetBusy = false;
  function openReset(fromSettings) {
    backToSettings = fromSettings === true;
    $("settings").hidden = true;
    $("reset").hidden = false;
    $("reset-license").checked = false;
    $("reset-result").hidden = true;
    $("btn-reset-do").disabled = false;
    $("btn-reset-do").textContent = t("reset_do");
    $("btn-reset-close").focus();
  }
  async function doReset() {
    if (resetBusy) return;
    resetBusy = true;
    const btn = $("btn-reset-do");
    btn.disabled = true;
    btn.textContent = t("reset_busy");
    let out = null;
    try { out = await invoke("fivem_reset", { entitlements: $("reset-license").checked }); } catch (e) { console.warn("reset:", e); }
    resetBusy = false;
    btn.textContent = t("reset_do");
    let key = "reset_done";
    if (!out) key = "reset_partly";
    else if (out.stillRunning > 0) key = "reset_running";
    else if (out.failed && out.failed.length) key = "reset_partly";
    else if (!out.removed || !out.removed.length) key = "reset_nothing";
    btn.disabled = key === "reset_done" || key === "reset_nothing";
    $("reset-result").hidden = false;
    $("reset-result").textContent = t(key, { n: out && out.failed ? out.failed.length : 0 });
    refreshFivem();
  }
  // 0.5.0: «Сворачивать в трей»; the tray menu speaks the window's language
  // 0.9.9: signinAuto, signinReason — whether «Играть» turns the sign-in through the COLDZ server on, and why
  // (src-tauri/src/signinauto.rs: "chosen" | "needed" | "region" | "off")
  let prefs = { tray: false, texBudget: true, texBudgetMode: "auto", texBudgetLevel: 0, gfxPreset: "", signinAlways: false, signinAuto: false, signinReason: "off" };
  async function setTray(on) {
    try { prefs = (await invoke("set_tray", { on, open: t("tray_open"), quit: t("tray_quit") })) || prefs; } catch (e) { console.warn("tray:", e); }
    renderSettings();
  }

  // ------------------------------------------------------------ 0.8.0: «Графика и FPS» (README 7р)
  // The preset and the budget mode are saved at once (settings.json) and used by the next «Играть»: the launcher writes
  // the game's gta5_settings.xml and FiveM's fivem.cfg right before FiveM starts, never while FiveM runs
  // (src-tauri/src/gfx.rs, texbudget.rs). From here only «Вернуть мои настройки» writes (FiveM closed).
  // 0.8.0 design (вариант 10): the same preset is on the main screen next to «Играть» (name="preset") and in «Настройки»
  // (name="gfx-preset"); the budget mode and level are a group of «Настройки» (the first build had a card #gfx for them).
  const PRESET_KEY = { "": "gfx_keep", potato: "gfx_potato", medium: "gfx_medium", good: "gfx_good" };
  const BUDGET_KEY = { auto: "budget_auto", manual: "budget_manual", off: "budget_off" };
  let gfxInfo = null;     // gfx_info: { prefs, state: { file, orig, card }, running, vram, card, safeLevel, budgetNow }
  let gfxStatus = null;   // the last answer of «Вернуть»: { key, state }
  let gfxBusy = false;
  function presetName(p) { return t(PRESET_KEY[p || ""] || "gfx_keep"); }
  function budgetMode() { return BUDGET_KEY[prefs.texBudgetMode] ? prefs.texBudgetMode : prefs.texBudget === false ? "off" : "auto"; }
  // the cards «Проверка компьютера» and «Починить текстуры» go back to «Настройки» when opened from there
  let backToSettings = false;
  function closeCard(id) {
    $(id).hidden = true;
    if (backToSettings) {
      backToSettings = false;
      openSettings();
    }
  }
  async function refreshGfx() {
    try {
      gfxInfo = (await invoke("gfx_info")) || gfxInfo;
      if (gfxInfo && gfxInfo.prefs) prefs = gfxInfo.prefs;
    } catch (e) { console.warn("gfx:", e); }
    renderGfx();
    renderSettings();
    renderTiles();
  }
  // the budget level FiveM gets in «Авто» (texbudget.rs: up to the safe level of the card, never down), for the slider
  function autoLevel() {
    if (!gfxInfo || !(gfxInfo.vram > 0)) return null;
    return Math.max(gfxInfo.safeLevel || 0, gfxInfo.budgetNow != null ? Math.min(20, gfxInfo.budgetNow) : 0);
  }
  function renderGfx() {
    const info = gfxInfo;
    const preset = prefs.gfxPreset || "";
    // the main screen: the same choice, its hint under it, «советуем» by the PC check
    document.querySelectorAll('input[name="preset"], input[name="gfx-preset"]').forEach((r) => { r.checked = r.value === preset; });
    $("preset-text").textContent = t((PRESET_KEY[preset] || "gfx_keep") + "_hint");
    const rec = pcReport && pcReport.recommend;
    document.querySelectorAll("[data-rec]").forEach((e) => { e.hidden = !rec || e.dataset.rec !== rec; });
    if ($("settings").hidden) return;
    $("gfx-preset-hint").textContent = t((PRESET_KEY[preset] || "gfx_keep") + "_hint");
    $("gfx-restore-row").hidden = !(info && info.state && info.state.orig);
    $("btn-gfx-restore").disabled = gfxBusy;
    // the texture budget: «Авто», «Вручную» with the level (5 % a step, as FiveM's slider), «Не трогать»
    const mode = budgetMode();
    document.querySelectorAll('input[name="gfx-budget"]').forEach((r) => { r.checked = r.value === mode; });
    const range = $("gfx-budget-level");
    const level = mode === "manual" ? Math.min(20, prefs.texBudgetLevel || 0) : autoLevel();
    $("gfx-budget-box").hidden = mode === "off" || level == null;
    if (level != null && document.activeElement !== range) range.value = String(level);
    range.disabled = mode !== "manual";
    range.setAttribute("aria-label", t("budget_manual"));
    renderBudgetValue();
    const vram = info && info.vram > 0 ? info.vram : 0;
    const safe = info && vram ? info.safeLevel : 20;
    let hint = t("pref_texbudget_hint");
    if (mode === "off") hint = t("budget_off_hint");
    else if (mode === "manual") hint = t(prefs.texBudgetLevel > safe ? "budget_manual_high" : "budget_manual_hint", { s: safe * 5 });
    $("gfx-budget-hint").textContent = hint;
    $("gfx-budget-hint").dataset.state = mode === "manual" && prefs.texBudgetLevel > safe ? "bad" : "";
    let mem = vram ? t("gfx_vram", { g: boxGb(vram), c: info.card || "?" }) : t("gfx_vram_unknown");
    if (info && info.budgetNow != null) mem += " " + t("budget_now", { p: Math.min(20, info.budgetNow) * 5 });
    $("gfx-vram").textContent = mem;
    // one line: what «Вернуть» answered; else FiveM is open, or the game has no settings file yet
    let st = gfxStatus;
    if (!st && info && info.running && preset) st = { key: "gfx_running" };
    if (!st && info && info.state && !info.state.file && preset) st = { key: "gfx_no_file" };
    $("gfx-status").hidden = !st;
    if (st) {
      $("gfx-status").textContent = t(st.key);
      $("gfx-status").dataset.state = st.state || "";
    }
  }
  // the slider: the number next to it and the filled part (also while it is dragged, before it is saved)
  function renderBudgetValue() {
    const range = $("gfx-budget-level");
    const p = Number(range.value) * 5;
    $("gfx-budget-value").textContent = t("budget_level", { p });
    range.style.setProperty("--p", p + "%");
  }
  async function setGfxPreset(preset) {
    try { prefs = (await invoke("set_gfx_preset", { preset })) || prefs; } catch (e) { console.warn("gfx preset:", e); }
    gfxStatus = null;
    renderGfx();
    renderPc();
    renderSettings();
    renderTiles();
  }
  async function setBudgetMode(mode, level) {
    // «Вручную» for the first time: from where FiveM's slider is now (else the safe level for the card)
    if (mode === "manual" && level == null && prefs.texBudgetMode !== "manual" && gfxInfo) {
      level = gfxInfo.budgetNow != null ? Math.min(20, gfxInfo.budgetNow) : gfxInfo.vram > 0 ? gfxInfo.safeLevel : undefined;
    }
    try { prefs = (await invoke("set_tex_budget_mode", { mode, level })) || prefs; } catch (e) { console.warn("texture budget:", e); }
    renderGfx();
    renderSettings();
  }
  async function restoreGfx() {
    if (gfxBusy) return;
    gfxBusy = true;
    renderGfx();
    try {
      const r = await invoke("gfx_restore");
      if (r && r.prefs) prefs = r.prefs;
      gfxStatus = { key: "gfx_restored", state: "ok" };
    } catch (e) {
      gfxStatus = e === "no_backup" ? null : { key: e === "running" ? "gfx_restore_running" : "gfx_restore_failed", state: "bad" };
    }
    gfxBusy = false;
    await refreshGfx();
  }

  // «Проверка компьютера» (src-tauri/src/pccheck.rs): only reads; «Выбрать …» sets the recommended preset
  let pcReport = null;
  let pcChosen = false;
  async function openPc(fromSettings) {
    backToSettings = fromSettings === true;
    $("settings").hidden = true;
    $("pc").hidden = false;
    pcReport = null;
    pcChosen = false;
    renderPc();
    $("btn-pc-close").focus();
    await checkPc(false);
  }
  // 0.8.0: also once, quietly, a few seconds after the start: the «Компьютер» tile and «советуем» at the preset need it
  // (it only reads: DXGI, memory, the registry; no card, no numbers shown when it fails)
  async function checkPc(quiet) {
    let r = null;
    try { r = await invoke("pc_check"); } catch (e) { console.warn("pc check:", e); }
    if (r) pcReport = r;
    else if (!quiet && !pcReport) pcReport = { adapters: [], vram: 0, ram: 0, cpu: "", threads: 0, disk: null, diskLow: false, recommend: "medium", weakerCard: false };
    renderPc();
    renderGfx();
    renderTiles();
  }
  function renderPc() {
    if ($("pc").hidden) return;
    const list = $("pc-list");
    list.replaceChildren();
    const r = pcReport;
    const row = (text, note, state) => {
      const li = el("li");
      li.dataset.state = state || "ok";
      li.append(el("span", null, text), el("span", "netlist__state", note || ""));
      list.append(li);
    };
    if (!r) {
      row(t("pc_loading"), "", "wait");
    } else {
      for (const a of r.adapters || []) row(t("pc_card") + ": " + a.name + (a.vram > 0 ? ", " + boxGb(a.vram) + " " + t("unit_gb") : ""), a.game ? t("pc_game") : "", a.vram > 0 ? "ok" : "none");
      if (!(r.adapters || []).length) row(t("pc_card") + ": " + t("pc_unknown"), "", "none");
      row(t("pc_ram") + ": " + (r.ram > 0 ? Math.round(r.ram / 1073741824) + " " + t("unit_gb") : t("pc_unknown")), "", r.ram > 0 ? "ok" : "none");
      row(t("pc_cpu") + ": " + (r.cpu || t("pc_unknown")), r.threads > 0 ? t("pc_threads", { n: r.threads }) : "", r.cpu ? "ok" : "none");
      if (r.disk) row(t("pc_disk") + " (" + r.disk.root.replace(/\\$/, "") + "): " + formatSize(r.disk.free), r.diskLow ? t("pc_disk_low") : "", r.diskLow ? "fail" : "ok");
    }
    const rec = r ? r.recommend : null;
    $("pc-rec").textContent = rec ? t("pc_rec", { p: presetName(rec) }) : "";
    $("pc-weaker").hidden = !(r && r.weakerCard);
    const use = $("btn-pc-use");
    use.textContent = t("pc_use", { p: presetName(rec || "medium") });
    use.disabled = !rec || prefs.gfxPreset === rec;
    $("pc-result").hidden = !(pcChosen && rec);
    if (pcChosen && rec) $("pc-result").textContent = t("pc_chosen", { p: presetName(rec) });
  }
  async function usePcPreset() {
    if (!pcReport) return;
    pcChosen = true;
    await setGfxPreset(pcReport.recommend);
  }

  // «Починить текстуры» (src-tauri/src/texfix.rs): the size first, the button with it is the confirmation; FiveM closed
  let texfixState = { scan: null, busy: false, result: null };
  let cacheBytes = null;     // 0.8.0: the size of FiveM's server cache from the last scan (the tile, the «Помощь» chip)
  async function openTexfix(fromSettings) {
    backToSettings = fromSettings === true;
    $("settings").hidden = true;
    $("texfix").hidden = false;
    texfixState = { scan: null, busy: false, result: null };
    renderTexfix();
    $("btn-texfix-close").focus();
    await scanTexfix();
  }
  async function scanTexfix() {
    try { texfixState.scan = await invoke("texfix_scan"); } catch (e) { console.warn("texfix:", e); }
    if (!texfixState.scan) texfixState.scan = { found: { dirs: [], bytes: 0, files: 0, links: [] }, running: false };
    const f = texfixState.scan.found;
    cacheBytes = f && f.dirs.length ? f.bytes : null;
    renderTexfix();
    renderTiles();
  }
  // once, quietly, after the start (only reads the sizes): the number on the tile
  async function scanCacheQuietly() {
    try {
      const s = await invoke("texfix_scan");
      const f = s && s.found;
      cacheBytes = f && f.dirs.length ? f.bytes : null;
    } catch { cacheBytes = null; }
    renderTiles();
  }
  function renderTexfix() {
    if ($("texfix").hidden) return;
    const s = texfixState.scan;
    const f = s && s.found;
    let line = t("texfix_counting");
    if (s && s.running) line = t("texfix_running");
    else if (f && !f.dirs.length) line = t("texfix_none");
    else if (f && !f.files) line = t("texfix_empty");
    else if (f) line = t("texfix_size", { s: formatSize(f.bytes) });
    $("texfix-size").textContent = line;
    const btn = $("btn-texfix-do");
    const some = !!(f && f.files > 0);
    btn.disabled = !some || !!(s && s.running) || texfixState.busy;
    btn.textContent = texfixState.busy ? t("texfix_busy") : some ? t("texfix_do", { s: formatSize(f.bytes) }) : t("texfix_do_plain");
    const r = texfixState.result;
    $("texfix-result").hidden = !r;
    if (r) {
      $("texfix-result").textContent = t(r.key, { s: formatSize(r.bytes || 0) });
      $("texfix-result").dataset.state = r.ok ? "ok" : "bad";
    }
  }
  async function doTexfix() {
    const f = texfixState.scan && texfixState.scan.found;
    if (texfixState.busy || !f || !f.files) return;
    texfixState.busy = true;
    renderTexfix();
    try {
      const done = await invoke("texfix_clean");
      texfixState.result = done && !done.failed ? { ok: true, key: "texfix_done", bytes: done.bytes } : { ok: false, key: "texfix_partly" };
    } catch (e) {
      texfixState.result = { ok: false, key: e === "running" ? "texfix_running" : "texfix_partly" };
    }
    texfixState.busy = false;
    texfixState.scan = null;
    renderTexfix();
    await scanTexfix();
  }
  function minimizeWindow() {
    invoke("minimize_window").catch(() => appWindow.minimize().catch(() => {}));
  }

  async function refreshFivem() {
    try {
      const info = await invoke("detect_fivem");
      fivemInstalled = !!info.installed;
    } catch {
      fivemInstalled = false;
    }
    renderFivem();
  }

  // ------------------------------------------------------------ first-run wizard (0.9.0, README 7ш)
  // Three screens: GTA 5 found or not; FiveM found or «Скачать FiveM» (fivem.net) / «Указать FiveM.exe»; the connection
  // checked (the usual check_network) → «Играть». By itself once, for a launcher that never pressed «Играть»
  // (src-tauri/src/lib.rs wizard_info.first); again from «Настройки». Closed or gone through: settings.json wizardDone.
  const wiz = { step: 1, info: null, net: null, checking: false, gtaError: null };
  async function openWizard() {
    wiz.step = 1;
    wiz.net = null;
    wiz.gtaError = null;
    $("wizard").hidden = false;
    try { wiz.info = await invoke("wizard_info"); } catch { wiz.info = null; }
    renderWizard();
    $("btn-wizard-next").focus();
  }
  function closeWizard() {
    $("wizard").hidden = true;
    invoke("wizard_done").catch(() => {});
  }
  const WIZ_NET = { offline: "net_offline", server: "net_server_down", cfx: "net_cfx", noroute: "via_no_route", via_bad: "via_bad", proxy: "net_proxy", via: "net_via" };
  function renderWizard() {
    if ($("wizard").hidden) return;
    const i = wiz.info || {};
    const fv = i.fivem || {};
    document.querySelectorAll("#wizard-steps i").forEach((d) => d.classList.toggle("is-on", Number(d.dataset.step) <= wiz.step));
    const text = $("wizard-text");
    const path = $("wizard-path");
    const next = $("btn-wizard-next");
    const x1 = $("btn-wizard-extra");
    const x2 = $("btn-wizard-extra2");
    x1.hidden = x2.hidden = true;
    path.hidden = true;
    text.dataset.state = "";
    if (wiz.step === 1) {
      $("wizard-title").textContent = t("wizard_gta_title");
      text.textContent = wiz.gtaError ? t(wiz.gtaError) : t(i.gta ? "wizard_gta_ok" : "wizard_gta_no");
      text.dataset.state = wiz.gtaError ? "bad" : i.gta ? "ok" : "";
      if (i.gta) { path.hidden = false; path.textContent = i.gta; }
      // 0.9.1: two copies of GTA 5: which one FiveM starts (only when FiveM is found: the folder is FiveM's setting)
      if (fv.installed) { x1.hidden = false; x1.textContent = t("wizard_gta_change"); }
      next.textContent = t("wizard_next");
    } else if (wiz.step === 2) {
      $("wizard-title").textContent = t("wizard_fivem_title");
      text.textContent = t(fv.installed ? "wizard_fivem_ok" : "wizard_fivem_no");
      text.dataset.state = fv.installed ? "ok" : "bad";
      if (fv.installed && fv.path) { path.hidden = false; path.textContent = fv.path; }
      if (!fv.installed) {
        x1.hidden = false; x1.textContent = t("wizard_fivem_get");
        x2.hidden = false; x2.textContent = t("wizard_fivem_pick");
      }
      next.textContent = t(fv.installed ? "wizard_next" : "wizard_fivem_again");
    } else {
      $("wizard-title").textContent = t("wizard_net_title");
      const r = wiz.net;
      if (wiz.checking) { text.textContent = t("net_checking"); }
      else if (!r) { text.textContent = t("net_failed"); text.dataset.state = "bad"; }
      else if (WIZ_NET[r.plan]) { text.textContent = t(updateOnly(r) ? "net_via_update" : WIZ_NET[r.plan]); text.dataset.state = r.plan === "via" ? "ok" : "bad"; }
      else { text.textContent = t(route === "reserve" ? "net_ok_reserve" : "net_ok"); text.dataset.state = "ok"; }
      // 0.9.9: «Играть» will turn the sign-in through the COLDZ server on by itself (src-tauri/src/signinauto.rs): say so,
      // nothing to tick
      if (!wiz.checking && r && r.plan === "go" && prefs.signinAuto && !(r.signin && r.signin.active)) {
        text.textContent += " " + t("wizard_net_auto");
      }
      next.textContent = t("play");
      next.disabled = wiz.checking;
      if (!wiz.checking) { x1.hidden = false; x1.textContent = t("wizard_net_again"); }
    }
    if (wiz.step !== 3) next.disabled = false;
  }
  async function wizardCheck() {
    wiz.checking = true;
    renderWizard();
    wiz.net = await runNetCheck();
    wiz.checking = false;
    renderWizard();
  }
  async function wizardNext() {
    const fv = (wiz.info && wiz.info.fivem) || {};
    if (wiz.step === 2 && !fv.installed) {
      // «Проверить снова»: FiveM was installed meanwhile
      try { wiz.info = await invoke("wizard_info"); } catch { /* as it was */ }
      if (wiz.info && wiz.info.fivem && wiz.info.fivem.installed) { fivemInstalled = true; renderFivem(); }
      renderWizard();
      return;
    }
    if (wiz.step < 3) {
      wiz.step += 1;
      wiz.gtaError = null;
      renderWizard();
      if (wiz.step === 3) wizardCheck();
      return;
    }
    closeWizard();
    play();
  }
  async function wizardExtra(which) {
    if (wiz.step === 1 && which === 1) {
      const res = await changeGta(null);
      wiz.gtaError = res ? null : gtaStatus && gtaStatus.bad ? gtaStatus.key : null;
      if (res && res.path) wiz.info = Object.assign({}, wiz.info, { gta: res.path });
      renderWizard();
      return;
    }
    if (wiz.step === 2 && which === 1) return openExternal((cfg && cfg.fivemDownloadUrl) || "https://fivem.net/");
    if (wiz.step === 2 && which === 2) {
      try {
        const info = await invoke("pick_fivem", { title: t("pick_fivem_title") });
        if (info && info.installed) { wiz.info = Object.assign({}, wiz.info, { fivem: info }); fivemInstalled = true; renderFivem(); }
      } catch (err) {
        if (err === "not_fivem") { $("wizard-text").textContent = t("pick_fivem_wrong"); return; }
      }
      renderWizard();
      return;
    }
    if (wiz.step === 3 && which === 1) wizardCheck();
  }

  // «Choose FiveM.exe manually» (0.3.2): the Windows file dialog in Rust (src-tauri/src/fivem.rs). null — closed without
  // a choice; "not_fivem" — the file is not FiveM.exe (nothing saved); otherwise saved, FiveM found
  async function pickFivem() {
    const btn = $("btn-pick-fivem");
    btn.disabled = true;
    try {
      const info = await invoke("pick_fivem", { title: t("pick_fivem_title") });
      if (info && info.installed) {
        fivemInstalled = true;
        showFivemMessage("fivem_picked", 6000);
      }
    } catch (err) {
      if (err === "not_fivem") showFivemMessage("pick_fivem_wrong", 12000);
      else console.warn("pick FiveM:", err);
    } finally {
      btn.disabled = false;
    }
  }

  // stuck — with the «Close FiveM» button (FiveM processes without a game window, src-tauri/src/running.rs)
  // also — one more line after it (a text key)
  function showFivemMessage(key, ms, stuck, also, extra) {
    fivemMessage = { key, until: Date.now() + ms, stuck: !!stuck, also: also || null, extra: extra || null };
    renderFivem();
    setTimeout(renderFivem, ms + 50);
  }

  // 10.12.2026: FiveM died with «Early-exit trap» while loading (a race inside FiveM itself, not COLDZ; the same player
  // gets in on the 2nd or 3rd try). The launcher has closed it already (src-tauri/src/trapretry.rs): press «Играть» again,
  // at most maxAuto times in a row; then, or when FiveM could not be closed, one line and the window comes up.
  function onFivemTrap(p) {
    const max = (p && p.maxAuto) || 3;
    const bringUp = () => { appWindow.unminimize().catch(() => {}); appWindow.setFocus().catch(() => {}); };
    if (!p || p.failed > 0) {
      showFivemMessage("trap_close_failed", 120000, true);
      bringUp();
      return;
    }
    if (trapAuto >= max) {
      showFivemMessage("trap_gave_up", 120000);
      bringUp();
      return;
    }
    trapAuto += 1;
    showFivemMessage("trap_retry", 30000, false, null, t("trap_try", { n: trapAuto + 1, m: max + 1 }));
    const go = (left) => {
      if (!busy) play({ auto: true });
      else if (left > 0) setTimeout(() => go(left - 1), 1000);
    };
    setTimeout(() => go(20), 3000);
  }

  // 0.9.8 (15.12.2026, players in Russia: «зашёл раза с пятого»): FiveM showed «Error updating FiveM» (its update storage is cut at
  // the provider, now and then). The launcher has closed it (src-tauri/src/lib.rs `watch_trap`): «Играть» again by itself, the
  // check then sends the update through the COLDZ server (one Windows prompt, the line under «Играть» says so first).
  function onFivemUpdateFail(p) {
    const max = (p && p.maxAuto) || 3;
    const bringUp = () => { appWindow.unminimize().catch(() => {}); appWindow.setFocus().catch(() => {}); };
    net.report = null;   // the last check said «go»: it has to be made again
    bringUp();
    if (!p || p.failed > 0) {
      showFivemMessage("fivem_close_failed", 120000, true);
      return;
    }
    if (trapAuto >= max) {
      showFivemMessage("update_gave_up", 120000);
      return;
    }
    trapAuto += 1;
    showFivemMessage("update_retry", 30000, false, null, t("trap_try", { n: trapAuto + 1, m: max + 1 }));
    const go = (left) => {
      if (!busy) play({ auto: true });
      else if (left > 0) setTimeout(() => go(left - 1), 1000);
    };
    setTimeout(() => go(20), 3000);
  }

  // 0.9.5 (11.12.2026, a player from Moscow: «через лаунчер не заходит и интерфейс не грузит»): FiveM's menu has been up a
  // minute after «Играть» and the join has not started (src-tauri/src/trapretry.rs `Idle`). His empty server list is the
  // list cut by the provider, the join does not need it: one line with F8 + connect, and the window comes up.
  // 0.9.9: the first time (p.n 1) the launcher sends the link into the open FiveM once more by itself, the way «Играть» does
  // when FiveM is open (src-tauri/src/lib.rs `resend_link`: no check, no new start), and only says so; a minute later still
  // nothing (p.n 2), or FiveM is not open with its window — F8 + connect as before.
  async function onFivemIdle(p) {
    const n = (p && p.n) || 1;
    const shown = fivemMessage && Date.now() < fivemMessage.until && fivemMessage.key !== "idle_resend" && !fivemMessage.key.startsWith("launched");
    if (busy || shown) return;
    if (n === 1) {
      try {
        await invoke("resend_link");
        showFivemMessage("idle_resend", 55000);
        return;
      } catch (e) {
        console.warn("link once more:", e);
      }
    }
    showFivemMessage("idle_join", 180000);
    appWindow.unminimize().catch(() => {});
    appWindow.setFocus().catch(() => {});
  }

  // «Close FiveM»: ends every FiveM process; [closed, failed] — failed: FiveM runs as administrator
  async function closeFivem() {
    const btn = $("btn-close-fivem");
    btn.disabled = true;
    let res = null;
    try { res = await invoke("close_fivem"); } catch (e) { console.warn("close FiveM:", e); }
    btn.disabled = false;
    const failed = Array.isArray(res) ? Number(res[1]) || 0 : 1;
    if (failed > 0) showFivemMessage("fivem_close_failed", 120000, true);
    else showFivemMessage("fivem_closed", 15000);
  }

  // 0.9.5 (a player 11.12): the check said the sign-in answers, «Играть» left the sign-in through the COLDZ server off, and
  // FiveM showed «Failed to connect to authentication services» (src-tauri/src/signinfail.rs). The window comes up with one
  // card. Off: «Включить и запустить снова» ticks «Всегда входить через сервер COLDZ» (the same box as in «Настройки»),
  // closes FiveM and presses «Играть»: the Windows prompt follows the player's click, never comes by itself. On already: it
  // did not help this time, try again in a minute, the report for support.
  // 0.9.9 (Александр 18.12: «всё… должно происходить само»; players did not know the box): no question any more, unless the
  // player turned the sign-in through the COLDZ server off himself (p.refused: the card of 0.9.5). Otherwise the launcher
  // closes FiveM and presses «Играть» again by itself: it was off — Rust has remembered it is needed here, «Играть» turns it
  // on (one Windows prompt, the line says so first); it was on — FiveM waits for the sign-in 5 s only (a player 13.12: 16
  // starts of 19 got in), so again after a pause, through the next relay that answers (src-tauri/src/lib.rs `signin_retry`).
  // At most maxAuto times, one count with the trap and the update (trapAuto); then the card «did not help» with the report.
  let authFailMode = "ask";   // "ask" (he turned it off himself) | "via" (gave up, it was on) | "gaveup" (gave up, it was off)
                              // | "uac" (he said «Нет» to Windows, the rule does not ask again by itself)
  let authFailBusy = false;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  function onFivemSigninFail(p) {
    if (signinFailSeen) return;
    signinFailSeen = true;
    const via = !!(p && p.via);
    const max = (p && p.maxAuto != null) ? p.maxAuto : 3;
    net.report = null;   // the last check said «go»: it has to be made again
    appWindow.unminimize().catch(() => {});
    appWindow.setFocus().catch(() => {});
    if (p && p.refused) {
      authFailMode = "ask";
      openAuthFail();
      return;
    }
    // 0.9.9: he said «Нет» to Windows: an automatic «Играть» would fail the same way without asking; the card says what to do,
    // and his next «Играть» may ask Windows once more
    if (!via && uacDeclined) {
      authFailMode = "uac";
      uacOnce = true;
      openAuthFail();
      return;
    }
    if (trapAuto >= max) {
      authFailMode = via ? "via" : "gaveup";
      openAuthFail();
      return;
    }
    trapAuto += 1;
    retrySignin(via, max);
  }
  async function retrySignin(via, max) {
    const attempt = trapAuto;
    showFivemMessage(via ? "authfail_retry_via" : "authfail_retry", 60000, false, null, t("trap_try", { n: attempt + 1, m: max + 1 }));
    const closedAt = Date.now();
    let res = null;
    try { res = await invoke("close_fivem"); } catch (e) { console.warn("close FiveM:", e); }
    const failed = Array.isArray(res) ? Number(res[1]) || 0 : 1;
    if (failed > 0) {
      showFivemMessage("fivem_close_failed", 120000, true);
      return;
    }
    // FiveM's processes take a moment to go; «Играть» would see it still starting: up to 15 s
    for (let i = 0; i < 30; i++) {
      if ((await invoke("fivem_state").catch(() => "launch")) === "launch") break;
      await sleep(500);
    }
    // the attempt in net-check.log; the route on: the next relay that answers takes over
    await invoke("signin_retry", { attempt, max }).catch(() => null);
    // it was on: a pause before FiveM asks again (5–10 s in all); off: «Играть» turns it on, the prompt is pause enough
    await sleep(Math.max(0, (via ? 8000 : 2000) - (Date.now() - closedAt)));
    const go = (left) => {
      if (!busy) play({ auto: true });
      else if (left > 0) setTimeout(() => go(left - 1), 1000);
    };
    go(20);
  }
  function openAuthFail() {
    const ask = authFailMode === "ask" || authFailMode === "uac";   // both: «Включить и запустить снова» / «Не сейчас»
    $("authfail-text").textContent = t({ ask: "authfail_text", via: "authfail_via", uac: "authfail_uac" }[authFailMode] || "authfail_gave_up");
    $("btn-authfail-go").textContent = t(authFailBusy ? "authfail_closing" : ask ? "authfail_go" : "report_open");
    $("btn-authfail-go").disabled = authFailBusy;
    $("btn-authfail-later").textContent = t(ask ? "authfail_later" : "close");
    $("btn-authfail-later").disabled = authFailBusy;
    $("authfail").hidden = false;
    $("btn-authfail-go").focus();
  }
  function closeAuthFail() {
    if (!authFailBusy) $("authfail").hidden = true;
  }
  async function authFailGo() {
    if (authFailBusy) return;
    if (authFailMode !== "ask" && authFailMode !== "uac") {
      $("authfail").hidden = true;
      openReport();
      return;
    }
    authFailBusy = true;
    openAuthFail();
    // uac: the box stays as it was (the launcher's rule), uacOnce lets the «Играть» below ask Windows once more
    if (authFailMode === "ask") await setSigninAlways(true, true);
    else uacOnce = true;
    let res = null;
    try { res = await invoke("close_fivem"); } catch (e) { console.warn("close FiveM:", e); }
    const failed = Array.isArray(res) ? Number(res[1]) || 0 : 1;
    // FiveM's processes take a moment to go; «Играть» would see it still starting: up to 15 s
    for (let i = 0; failed === 0 && i < 30; i++) {
      if ((await invoke("fivem_state").catch(() => "launch")) === "launch") break;
      await new Promise((r) => setTimeout(r, 500));
    }
    authFailBusy = false;
    $("authfail").hidden = true;
    if (failed > 0) {
      showFivemMessage("fivem_close_failed", 120000, true);
      return;
    }
    const go = (left) => {
      if (!busy) play();
      else if (left > 0) setTimeout(() => go(left - 1), 1000);
    };
    go(20);
  }

  // ------------------------------------------------------------ connection check (15.11)
  // Before «Играть», on «Проверить связь» and (0.3.4) once at launcher start: the Cfx.re services FiveM needs, the
  // COLDZ server separately (src-tauri/src/netcheck.rs). A provider that cuts Cfx.re makes FiveM hang or fail at start,
  // and players blame COLDZ: the window says whose problem it is. Advice: only another network, the internet, the
  // router, later. Never anything else (README 7б). 0.5.7 (Alexander 23.11): no questions, «Играть» decides by itself; a
  // card only when it cannot, with one text and one button.
  const NET_SERVICES = ["update", "auth", "policy", "services", "list"];
  const NET_FRESH_MS = 60000;   // «Играть» does not repeat a check this fresh that lets it go on
  // report: the last finished check (kept while a new one runs), null — none yet or the check itself failed
  // fromPlay: the card came up on «Играть»; error: what went wrong there (a text key); more: «Подробнее» is open
  const net = { report: null, at: 0, running: null, fromPlay: false, error: null, more: false };

  // 0.5.7: the check itself says what «Играть» does (src-tauri/src/netcheck.rs `plan`): "go" and "via" (the sign-in through
  // the COLDZ server) need no questions, the rest is one card: offline, server, noroute, via_bad, cfx, proxy.
  const NET_GOES = ["go", "via"];
  function netStops(r) {
    return !!r && !NET_GOES.includes(r.plan);
  }
  // where «Играть» is with the sign-in through the COLDZ server: null | "connect" | "prompt" | "cleanup"
  // (src-tauri/src/lib.rs `signin-step`)
  let viaStep = null;
  const VIA_ERRORS = { cancelled: "via_cancelled", port_busy: "via_port_busy", no_route: "via_no_route", no_setup: "via_no_route" };
  function onSigninStep(step) {
    // 0.9.9: prompt_once — this prompt also gives the permission for good (src-tauri/src/helper.rs): «спросит один раз»
    viaStep = ["connect", "prompt", "prompt_once", "cleanup"].includes(step) ? step : null;
    renderFivem();
    renderSettings();
  }
  function signinActive() {
    return !!(net.report && net.report.signin && net.report.signin.active);
  }

  // 0.9.2 (Александр 7.12, игрок за сетью, где открыты только некоторые адреса: вход проходит, через пару минут игра
  // закрывается): «Всегда входить через сервер COLDZ» в «Настройках». Галочка сразу включает вход через сервер (одно
  // окно Windows, как на «Играть»), снятая сразу выключает; пока стоит, «Играть» включает его и когда вход отвечает
  // напрямую. Ошибка не мешает «Играть»: строка под галочкой и под «Играть» говорит, что случилось.
  let signinNote = null;   // the text key of the last failed try from «Настройки», null — none
  // 0.9.9: «Нет» to the Windows prompt while the launcher's rule turned the sign-in on (play): not asked by itself again until
  // the launcher closes; uacOnce — one manual «Играть» after FiveM's failed sign-in may ask once more. ?uac=no in the preview
  let uacDeclined = !window.__TAURI__ && new URLSearchParams(location.search).get("uac") === "no";
  let uacOnce = false;
  // 0.9.5: later — only the box (the card of FiveM's failed sign-in: «Играть» right after turns it on, one Windows prompt)
  async function setSigninAlways(on, later) {
    signinNote = null;
    uacDeclined = false;   // his own click: his choice from now on
    try { prefs = (await invoke("set_signin_always", { on })) || prefs; } catch (e) { console.warn("signin always:", e); }
    renderSettings();
    if (later) return;
    const now = await invoke("signin_status").catch(() => null);
    const active = !!(now && now.active);
    if (net.report && net.report.signin) net.report.signin.active = active;
    if (on && !active) {
      signinNote = await connectVia();
    } else if (!on && active) {
      // not turnViaOff: that one waits for a check that is running; the box is the player's word, now
      viaStopping = now.quietOff ? "via_stopping" : "via_stopping_ask";
      renderSettings();
      try {
        await invoke("signin_disable");
        if (net.report && net.report.signin) net.report.signin.active = false;
      } catch {
        signinNote = "via_off_failed";
      }
      viaStopping = null;
      runNetCheck();
    }
    renderSettings();
    renderFivem();
  }

  // The line under «Играть» (0.3.4): only what stops FiveM itself, or (0.5.7) what «Играть» is going to do. The COLDZ server
  // being down is already in the status above and comes up in the card on «Играть».
  const NET_ADVICE = { offline: "net_offline", cfx: "net_cfx", via: "net_via_short", noroute: "net_noroute_short", via_bad: "via_bad", proxy: "net_proxy_short" };
  function netAdvice(r) {
    return updateOnly(r) ? "net_via_update" : (r && NET_ADVICE[r.plan]) || null;
  }
  // 0.9.8: "via" because of FiveM's update storage alone (netcheck.rs `SigninReport::rescue`): the sign-in itself answers
  function updateOnly(r) {
    return !!(r && r.plan === "via" && r.signin && !r.signin.blocked && (r.signin.rescue || []).length);
  }

  // 0.5.7: the sign-in through the COLDZ server (src-tauri/src/signin.rs), by itself on «Играть»: what is going on under the
  // button, the Windows prompt comes up once. null: it is on; otherwise the key of the text that says what went wrong.
  async function connectVia() {
    onSigninStep("connect");
    try {
      await invoke("signin_enable");
      if (net.report && net.report.signin) {
        net.report.signin.active = true;
        net.report.signin.blocked = false;
        net.report.signin.rescue = [];
        net.report.plan = "go";
      }
      return null;
    } catch (e) {
      return VIA_ERRORS[String(e || "")] || "via_failed";
    } finally {
      onSigninStep(null);
    }
  }

  // «Выключить вход через сервер COLDZ» under «Подробнее»: usually without a Windows prompt (the elevated copy does it); when
  // there will be one, the line says so
  let viaStopping = null;
  async function turnViaOff() {
    if (viaStopping || net.running) return;
    viaStopping = "via_stopping";
    net.error = null;
    renderNet();
    const now = await invoke("signin_status").catch(() => null);
    if (now && now.active && !now.quietOff) {
      viaStopping = "via_stopping_ask";
      renderNet();
      await new Promise((r) => setTimeout(r, 1800));
    }
    try { await invoke("signin_disable"); } catch { net.error = "via_off_failed"; }
    viaStopping = null;
    renderNet();
    runNetCheck();
  }

  function runNetCheck() {
    if (net.running) return net.running;
    net.running = invoke("check_network")
      .catch((e) => { console.warn("net check:", e); return null; })
      .then((r) => { net.report = r || null; net.at = Date.now(); return net.report; })
      // 0.3.5: the check also chose the route (main server or reserve route): status, address and the route line
      .finally(() => { net.running = null; renderNet(); renderFivem(); renderSettings(); refreshStatus(); });
    renderNet();
    renderFivem();
    return net.running;
  }

  function openNet(fromPlay, error) {
    net.fromPlay = !!fromPlay;
    net.error = error || null;
    net.more = false;
    $("net").hidden = false;
    renderNet();
    (net.fromPlay ? $("btn-net-main") : $("btn-net-close")).focus();
  }

  function closeNet() {
    $("net").hidden = true;
    net.error = null;
  }

  function renderNet() {
    const box = $("net");
    if (box.hidden) return;
    const r = net.report;
    const running = !!net.running;
    const list = $("net-list");
    list.replaceChildren();
    const line = (name, state, word, cls) => {
      const li = el("li", cls);
      li.dataset.state = state;
      li.append(el("span", null, name), el("span", "netlist__state", word));
      list.append(li);
    };
    const byId = {};
    for (const s of (r && r.services) || []) byId[s.id] = s;
    for (const id of NET_SERVICES) {
      const s = byId[id];
      if (running || !s) line(t("svc_" + id), "wait", "");
      else line(t("svc_" + id), s.ok && !s.flaky ? "ok" : "fail", t(s.ok ? (s.flaky ? "net_st_flaky" : "net_st_ok") : s.problem === "slow" ? "net_st_slow" : "net_st_fail"));
    }
    // 0.5.0: the ping to the main server and to every reserve route
    const pings = (r && Array.isArray(r.pings)) ? r.pings : [];
    const ms = (p) => (p && p.ms != null ? " · " + t("net_ms", { n: p.ms }) : "");
    const mainPing = pings.find((p) => p.kind === "main");
    if (running || !r) line(t("svc_server"), "wait", "", "netlist__server");
    else {
      const sv = r.server === true ? "ok" : r.server === false ? "fail" : "none";
      line(t("svc_server"), sv, t({ ok: "net_server_ok", fail: "net_server_fail", none: "net_server_none" }[sv]) + (sv === "ok" ? ms(mainPing) : ""), "netlist__server");
    }
    // 0.3.5: the reserve routes to COLDZ (src-tauri/src/route.rs); no line when there are none. 0.5.0: one line per
    // route with its ping when the check measured them
    const reservePings = pings.filter((p) => p.kind === "reserve");
    if (r && r.reserve != null && reservePings.length && !running) {
      for (const p of reservePings) {
        line(t("svc_reserve_n", { n: p.index }), p.ms != null ? "ok" : "fail", p.ms != null ? t("net_ms", { n: p.ms }) : t("net_reserve_fail"));
      }
    } else if (r && r.reserve != null) {
      if (running) line(t("svc_reserve"), "wait", "");
      else line(t("svc_reserve"), r.reserve ? "ok" : "fail", t(r.reserve ? "net_reserve_ok" : "net_reserve_fail"));
    }
    // 0.4.0: the FiveM sign-in and the way to it through the COLDZ server (src-tauri/src/signin.rs); no lines when
    // news.json has no sign-in setup
    const si = r && r.signin;
    if (si) {
      const names = signinNames(si.groups);
      si.groups.forEach((g, i) => {
        const name = names[i];
        if (running) line(name, "wait", "", i === 0 ? "netlist__server" : null);
        else line(name, g.ok ? "ok" : "fail", t(g.ok ? (si.active ? "net_route_on" : "net_st_ok") : "net_st_fail"), i === 0 ? "netlist__server" : null);
      });
      if (si.tunnel) {
        if (running) line(t("svc_via"), "wait", "");
        else if (si.active) line(t("svc_via"), "ok", t("net_route_on"));
        // 0.9.5 (a player 11.12 read the green «готов» as «on»): answers but off, grey; the box in «Настройки» is ticked:
        // it turns on with «Играть»
        else if (si.tunnel.ok) line(t("svc_via"), "none", t(prefs.signinAuto ? "net_route_waits" : "net_route_ready_off"));
        else line(t("svc_via"), "fail", t("net_route_fail"));
      }
    }

    // one text: what went wrong on «Играть», or what the check found
    const TEXT = { offline: "net_offline", server: "net_server_down", cfx: "net_cfx", noroute: "via_no_route", via_bad: "via_bad", proxy: "net_proxy", via: "net_via" };
    let text;
    let hint = "";
    let state = "bad";
    if (running) {
      text = t("net_checking");
      state = "checking";
    } else if (net.error) {
      text = t(net.error);
    } else if (!r) {
      text = t("net_failed");
    } else if (TEXT[r.plan]) {
      text = t(updateOnly(r) ? "net_via_update" : TEXT[r.plan]);
      if (r.plan === "offline") hint = t("net_advice");
      if (r.plan === "via") state = "ok";
    } else {
      // "go"
      state = "ok";
      if (r.signin && r.signin.active) text = t("net_via_on");
      else if (r.verdict === "ok") text = t(r.server === true ? "net_ok" : r.reserve === true ? "net_ok_reserve" : "net_ok_fivem");
      else text = t("net_partial");      // only the server list or Cfx.re services: FiveM starts and joins COLDZ
      if (r.proxy) hint = t("net_proxy");
    }
    box.dataset.state = state;
    $("net-text").textContent = text;
    $("net-hint").textContent = hint;
    $("net-hint").hidden = !hint;

    // 0.5.7: one main button. «Проверить связь»: «Проверить ещё раз». On «Играть»: «Играть» once it can go on (or the player
    // has switched the VPN off), «Попробовать ещё раз» where the launcher itself failed, else «Проверить ещё раз».
    const main = $("btn-net-main");
    const step = netMainStep(r);
    main.disabled = running || !!viaStopping;
    main.textContent = t({ play: "play", again: "try_again", check: "net_recheck" }[step]);
    const without = $("btn-net-without");
    without.hidden = !(net.fromPlay && !running && (net.error || !r || netStops(r)));
    $("btn-net-more").textContent = t(net.more ? "net_details_hide" : "net_details");
    $("btn-net-more").setAttribute("aria-expanded", String(net.more));
    $("net-more").hidden = !net.more;
    $("net-via-note").hidden = !(r && r.signin && r.signin.tunnel);
    $("net-via-off").hidden = !(r && r.signin && r.signin.active && !running);
    $("btn-via-off").disabled = !!viaStopping;
    $("btn-via-off").textContent = t(viaStopping || "via_off");
  }

  // 0.9.5: the names of the sign-in groups of news.json (src-tauri/src/signin.rs). Before, every group but "cfx" read
  // «Вход в FiveM», and "rockstar" and "cnl" made two equal lines (a player's video 11.12). A group the window does not know
  // (a later news.json) reads «Вход в FiveM» too, and a name that is there already gets a number: «Вход в FiveM 2».
  const SIGNIN_NAMES = { rockstar: "svc_signin", cnl: "svc_signin_cnl", cfx: "svc_signin_cfx" };
  function signinNames(groups) {
    const seen = {};
    return (groups || []).map((g) => {
      const id = g && typeof g.id === "string" ? g.id : "";
      const name = t(Object.prototype.hasOwnProperty.call(SIGNIN_NAMES, id) ? SIGNIN_NAMES[id] : "svc_signin");
      seen[name] = (seen[name] || 0) + 1;
      return seen[name] > 1 ? name + " " + seen[name] : name;
    });
  }

  // what the main button of the card does: "play" | "again" | "check"
  function netMainStep(r) {
    if (!net.fromPlay) return "check";
    if (net.error) return "again";
    if (!r) return "check";
    if (r.plan === "proxy" || !netStops(r)) return "play";
    return r.plan === "noroute" || r.plan === "via_bad" ? "again" : "check";
  }
  function netMain() {
    if (net.running) return;
    if (netMainStep(net.report) === "check") {
      runNetCheck();
      return;
    }
    closeNet();
    play();
  }

  async function play(opts) {
    if (busy) return;
    if (!(opts && opts.auto)) trapAuto = 0;
    signinFailSeen = false;
    // «Играть без этого» in the connection card: FiveM at once, nothing is checked; the nick already went to the server with
    // the first «Играть»
    const without = !!(opts && opts.without);
    const checked = nickCheck($("nick").value);
    if (checked.error) return renderNick();
    // 0.5.0: the server restarts within 2 minutes: say so first («Играть сейчас» / «Закрыть»)
    const left = restartLeft();
    if (!(opts && opts.fromRestart) && !without && left != null && left <= RESTART_WARN_S) {
      openRestart();
      return;
    }
    busy = true;
    storageUi = null;
    const btn = $("play");
    const label = btn.querySelector(".play__text");
    const release = (ms) => setTimeout(() => {
      busy = false;
      btn.classList.remove("is-busy");
      label.textContent = t("play");
      renderFivem();
    }, ms);
    btn.disabled = true;
    btn.classList.add("is-busy");
    // 0.9.0 (src-tauri/src/launchapi.rs, README 7ф): one record per «Играть» for the server's statistics: ok, or the key of
    // why not. No nick, no PC name; a test run sends nothing
    const sendLaunch = (fail) => { invoke("launch_report", { lang, fail: fail || null }).catch(() => {}); };
    // 0.6.0) The help with the connection, when it is on in «Настройки» and not running yet: before the check, so the check
    // already goes through it. Whatever happens, «Играть» goes on.
    let netfixError = null;
    let netfixNow = false;
    if (!without && netfix.enabled && !netfix.active) {
      label.textContent = t("netfix_button");
      netfixError = await startNetfix();
      netfixNow = !netfixError;
    }
    // 0.9.2) The player's own program of that kind runs (a player 7.12: his own, for Discord, the whole time, and the FiveM
    // sign-in broke), ours does not: the same card as before ours starts, it names them; «Выключить» turns them off and ours
    // on (Discord and Telegram go through ours, the FiveM sign-in is left alone); «Не сейчас» leaves them, «Играть» goes on.
    if (!without && !netfix.active && !netfix.enabled && !netfixDeclined) {
      const others = (await invoke("netfix_conflicts").catch(() => [])) || [];
      if (others.some((f) => f.kind === "dpi")) {
        label.textContent = t("netfix_button");
        netfixError = await startNetfix();
        netfixNow = !netfixError;
      }
    }
    // 0) Connection to Cfx.re and COLDZ, in parallel with the nick (not repeated when a check that lets «Играть» go on is
    // less than a minute old).
    const fresh = !netfixNow && net.report && !net.running && !netStops(net.report) && Date.now() - net.at < NET_FRESH_MS;
    const netCheck = without ? Promise.resolve(null) : fresh ? Promise.resolve(net.report) : runNetCheck();
    label.textContent = t(without || fresh ? "launching" : "net_checking_short");
    // 0.3.5) The route: the main server answers within ~3 s, or the first reserve route that answers
    // (src-tauri/src/route.rs). The nick and FiveM then go the same way.
    const chosen = await invoke("choose_route").catch(() => null);
    if (chosen && chosen.address) {
      address = chosen.address;
      route = chosen.kind;
      renderAddress();
    }
    // 1) The nick to our server. It said no — show why under the field and do not start FiveM.
    // 0.5.4: at the same time the game build the server needs (/info.json vars, src-tauri/src/gamebuild.rs); «play»
    // then sets it in FiveM's CitizenFX.ini before FiveM starts (only while FiveM is not running).
    $("nick").value = checked.nick;
    const buildAsk = invoke("game_build").catch(() => null);
    let [nickOk, netRes, build] = await Promise.all([without ? true : sendNick(checked.nick), netCheck, buildAsk]);
    renderNick();
    if (!nickOk) {
      sendLaunch("nick");
      release(0);
      $("nick").focus();
      return;
    }
    // FiveM would hang or fail, and the launcher cannot help it: say whose problem it is (one button, «Играть без этого»).
    if (netStops(netRes)) {
      sendLaunch("net");
      release(0);
      openNet(true);
      return;
    }
    const helped = netfix.active && !netfix.external;
    // 0.5.7: the sign-in does not answer at the provider, the COLDZ server can carry it: no questions, only Windows asks once.
    // Not for a FiveM that is open already (it has signed in).
    if (netRes && netRes.plan === "via" && (await invoke("fivem_state").catch(() => "launch")) === "launch") {
      label.textContent = t("via_button");
      const error = await connectVia();
      if (error) {
        sendLaunch("net");
        release(0);
        openNet(true, error);
        return;
      }
    }
    // 0.9.2: «Всегда входить через сервер COLDZ»: also when the sign-in answers straight. A failure does not stop «Играть»
    // (the sign-in answers straight): the line under it says what happened.
    // 0.9.9 (Александр 18.12: «всё… должно происходить само», src-tauri/src/signinauto.rs): the box is not needed for that any
    // more. Until the player clicks it himself, the launcher's rule says: the PC is in Russia, or it was needed here once (the
    // check said via, FiveM could not sign in or update; Rust remembers it). Asked fresh: the check or FiveM's watcher may
    // have just changed it. Only for a FiveM about to start: an open one has signed in already.
    prefs = (await invoke("get_prefs").catch(() => null)) || prefs;
    // 0.9.9 (Александр 18.12): the player said «Нет» to Windows while the rule turned it on: until the launcher closes the
    // prompt does not come by itself any more, neither on «Играть» nor on an automatic one; the line says so. One manual
    // «Играть» after FiveM's failed sign-in may ask once more (uacOnce). The plan via above asks as before.
    const byRule = prefs.signinReason === "region" || prefs.signinReason === "needed";
    const manual = !(opts && opts.auto);
    if (prefs.signinAuto && !signinActive() && !without && (await invoke("fivem_state").catch(() => "launch")) === "launch") {
      if (byRule && uacDeclined && !(manual && uacOnce)) {
        netfixError = netfixError || "uac_declined";   // the line after the launch line, below «Играть»
      } else {
        if (manual) uacOnce = false;
        label.textContent = t("via_button");
        const error = await connectVia();
        if (error === "via_cancelled" && byRule) {
          uacDeclined = true;
          netfixError = netfixError || "uac_declined";
        } else if (error) {
          showFivemMessage(error, 20000);
        } else {
          uacDeclined = false;
        }
      }
    }
    // 0.9.7 (15.12): the route is on with the names of an older news.json (the list changed while the launcher stayed open;
    // 15.12 cnl.cfx-services.net was taken out of it): off and on again with the names in use now, Windows asks once.
    // Not under a FiveM that is open: its connections go through the names it started with.
    if (!without && signinActive() && (await invoke("signin_stale").catch(() => false))
        && (await invoke("fivem_state").catch(() => "launch")) === "launch") {
      label.textContent = t("via_button");
      const error = await connectVia();
      if (error) {
        // the old names may be out already and the new ones not in: the window shows what is true now
        const now = await invoke("signin_status").catch(() => null);
        if (net.report && net.report.signin) net.report.signin.active = !!(now && now.active);
        showFivemMessage(error, 20000);
      }
    }
    const via = !!(net.report && net.report.signin && net.report.signin.active);
    // whether the sign-in really answers through it: for net-check.log, nobody waits for it
    if (via && netRes && netRes.plan !== "via_bad") setTimeout(runNetCheck, 3000);
    // 0.5.4: a game file FiveM would otherwise download inside the game: first here, with progress and «Отменить»
    // (src-tauri/src/storage.rs). Stopped or failed: «Играть» continues it, «Играть без докачки» leaves it to FiveM.
    if (build && build.storage && !(opts && opts.skipStorage)) {
      label.textContent = t("storage_button");
      if (!(await downloadStorage(build.storage))) {
        sendLaunch("cancelled");
        release(0);
        return;
      }
    }
    label.textContent = t("launching");
    // 2) FiveM: started, or the link went into an open FiveM, or it is still starting from the last «Play»
    // (not started twice: that is the «LinkProtocolIPC» error), or it is stuck — offer to close it.
    let holdMs = 4000;  // after a real start: guard against double clicks while FiveM is starting
    try {
      const res = await invoke("play");
      sendLaunch(null);
      const action = (res && res.action) || "launched";
      // 0.7.6: the launcher has just raised FiveM's texture budget for the graphics card: one more sentence, a little longer
      const budget = res && res.budget ? t("launched_budget", { p: res.budget.percent, g: res.budget.vramGb }) : null;
      // 0.8.0: the graphics preset the player picked was written just now (src-tauri/src/gfx.rs)
      const gfxLine = res && res.gfx ? t("launched_gfx", { p: presetName(res.gfx.preset) }) : null;
      const extra = [budget, gfxLine].filter(Boolean).join(" ") || null;
      // 0.9.0 (src-tauri/src/anticheat.rs): the server requires the launcher while playing: it has to stay open
      const keep = !!(res && res.keepOpen);
      if (action === "starting") {
        holdMs = 1500;
        showFivemMessage("fivem_starting", 15000);
      } else if (action === "launched" && res && res.build) {
        // 0.5.4: the game build was just set: FiveM may download the game data first («Continue»). A little longer
        // before the window goes away, so the line can be read.
        showFivemMessage("launched_build", 60000, false, via ? "launched_via" : helped ? "launched_netfix" : keep ? "launched_keep" : netfixError, extra);
        setTimeout(minimizeWindow, via || helped || keep || extra ? 10000 : 8000);
      } else {
        // 0.5.7: through the COLDZ server the launcher has to stay open while FiveM runs
        // 0.6.0: the help with the connection too (it stops with the launcher)
        const key = action === "passed" ? (keep ? "launched_keep" : "launched_passed") : via ? "launched_via" : helped ? "launched_netfix" : keep ? "launched_keep" : "launched";
        showFivemMessage(key, via || helped || keep || netfixError || extra ? 60000 : 10000, false, netfixError, extra);
        setTimeout(minimizeWindow, via || helped || keep ? 6000 : netfixError || extra ? 9000 : 2500);
      }
    } catch (err) {
      sendLaunch(typeof err === "string" ? err : "other");
      if (err === "fivem_missing") {
        fivemInstalled = false;
        renderFivem();
      } else if (err === "no_address") {
        address = "";
        showFivemMessage("no_address", 10000);
      } else if (err === "fivem_stuck") {
        holdMs = 0;
        showFivemMessage("fivem_stuck", 120000, true);
      } else if (err === "link_blocked") {
        // 25.11.2026: ссылку fivem:// открыть нечем (её забрал чужой лаунчер). FiveM.exe с параметром мы больше не
        // запускаем: игра так не стартует и держит сессию Cfx. Игроку — запустить FiveM самому и войти по адресу
        showFivemMessage("link_blocked", 120000, true);
      } else {
        showFivemMessage("launch_failed", 20000);
      }
    } finally {
      release(holdMs);
    }
  }

  // ------------------------------------------------------------ news + rules
  function pick(field) {
    if (field == null) return "";
    if (typeof field === "string") return field;
    return field[lang] || field.ru || field.en || Object.values(field)[0] || "";
  }

  function formatDate(iso) {
    if (!iso) return "";
    const d = new Date(iso + (iso.length === 10 ? "T12:00:00" : ""));
    if (isNaN(d)) return iso;
    try { return new Intl.DateTimeFormat(lang, { day: "numeric", month: "long", year: "numeric" }).format(d); }
    catch { return iso; }
  }

  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }

  function renderNews() {
    const list = $("news-list");
    const note = $("news-note");
    note.hidden = tab !== "news" || newsSource === "remote" || !newsData;
    note.textContent = t("news_offline");
    list.replaceChildren();
    if (!newsData) return;

    const items = (Array.isArray(newsData.items) ? newsData.items : [])
      .filter((it) => pick(it.title) || pick(it.body))
      .sort((a, b) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0) || String(b.date || "").localeCompare(String(a.date || "")));

    if (!items.length) {
      list.append(el("div", "panel__empty", t("news_empty")));
      return;
    }
    items.forEach((it, i) => {
      const card = el("article", "item");
      const meta = el("div", "item__meta");
      if (it.pinned) meta.append(el("span", "item__pin", t("pinned")));
      if (it.date) meta.append(el("span", null, formatDate(it.date)));
      card.append(meta, el("h3", null, pick(it.title)));
      const body = pick(it.body);
      if (body) card.append(el("p", null, body));
      // 0.8.1: every card has a picture: its own (https), or ours by "img" (a name in ui/img), or one of ours in turn
      const img = el("img");
      img.alt = "";
      img.loading = "lazy";
      img.onerror = () => { img.onerror = () => img.remove(); img.src = "img/" + NEWS_PICS[0] + ".webp"; };
      img.src = newsPic(it, i);
      card.append(img);
      const url = pick(it.url);
      if (url) {
        const more = el("button", "item__more", t("read_more") + " →");
        more.onclick = () => openExternal(url);
        card.append(more);
      } else if (body && body.length > 160) {
        // 0.8.1: no link: «Подробнее» opens the whole text in place
        const more = el("button", "item__more", t("read_more") + " →");
        more.onclick = () => {
          const open = card.classList.toggle("is-open");
          more.textContent = open ? t("net_details_hide") : t("read_more") + " →";
        };
        card.append(more);
      }
      list.append(card);
    });
  }

  // Rules from news.json "rules": [{ title: {ru, en, ...}, text: {ru, en, ...} }]
  function renderRules() {
    const box = $("rules-list");
    box.replaceChildren();
    const rules = (newsData && Array.isArray(newsData.rules) ? newsData.rules : [])
      .filter((r) => pick(r.title) || pick(r.text));
    if (!rules.length) {
      box.append(el("div", "panel__empty", t("rules_empty")));
      return;
    }
    const ol = el("ol", "rules");
    for (const r of rules) {
      const li = el("li");
      const body = el("div");
      const pen = pick(r.pen);
      if (pen) {
        // 0.8.1: the punishment as a label next to the name ("pen", "sev": ban | mute | other)
        const head = el("p", "rules__head");
        const tag = el("em", "rules__pen", pen);
        tag.dataset.sev = typeof r.sev === "string" ? r.sev : "";
        head.append(el("b", null, pick(r.title)), tag);
        body.append(head, el("span", null, pick(r.text)));
      } else body.append(el("b", null, pick(r.title)), el("span", null, pick(r.text)));
      li.append(body);
      ol.append(li);
    }
    box.append(ol);
  }

  // 0.8.0 (вариант 10): the tabs of the title bar. «Играть» is the main screen; the others open in its place (body[data-tab])
  const TABS = ["home", "news", "rules", "help", "support"];
  const TAB_KEY = { news: "news", rules: "rules", help: "tab_help", support: "tab_support" };
  const TAB_LINE = { news: "sec_news_line", rules: "sec_rules_line", help: "sec_help_line", support: "sec_support_line" };
  function showTab(name) {
    if (!TABS.includes(name)) return;
    const changed = tab !== name;
    tab = name;
    renderTabs();
    renderNews();
    if (changed) document.querySelectorAll(".sec .panel__body").forEach((b) => { b.scrollTop = 0; });
    if (name === "home") rotateNews(false);
    // «Помощь»: the numbers of its chips (sizes, the PC) are asked when it opens, if not known yet
    if (name === "help" && cacheBytes == null) scanCacheQuietly();
  }
  function renderTabs() {
    document.body.dataset.tab = tab;
    document.querySelectorAll(".tab").forEach((b) => b.setAttribute("aria-selected", String(b.dataset.tab === tab)));
    $("news-list").hidden = tab !== "news";
    $("rules-list").hidden = tab !== "rules";
    $("help-list").hidden = tab !== "help";
    $("support-list").hidden = tab !== "support";
    const key = TAB_KEY[tab];
    if (!key) return;
    $("sec-kick").textContent = "0" + (TABS.indexOf(tab) + 1) + " · " + t(key);
    $("sec-title").textContent = t(key);
    $("sec-line").textContent = t(TAB_LINE[tab]);
  }

  // 0.8.0: the main news on the right, in turn: the first five of news.json (pinned first, then the newest), its picture or
  // one of ours; a click opens «Новости». The dashes under it pick one.
  const NEWS_PICS = ["c_gate", "n_village", "n_shore", "n_tents", "c_storm"];
  // the picture of a news item: its own https one, ours by "img" (a plain name of ui/img/*.webp), or ours in turn
  function newsPic(it, i) {
    if (typeof it.image === "string" && it.image.startsWith("https://")) return it.image;
    if (typeof it.img === "string" && /^[a-z0-9_]{1,40}$/.test(it.img)) return "img/" + it.img + ".webp";
    return "img/" + NEWS_PICS[i % NEWS_PICS.length] + ".webp";
  }
  const NEWS_ROTATE_MS = 7000;
  let featured = 0;
  let rotateTimer = null;
  function newsItems() {
    return (newsData && Array.isArray(newsData.items) ? newsData.items : [])
      .filter((it) => pick(it.title) || pick(it.body))
      .sort((a, b) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0) || String(b.date || "").localeCompare(String(a.date || "")));
  }
  function renderFeatured() {
    const items = newsItems().slice(0, 5);
    const card = $("ncard");
    card.hidden = !items.length;
    if (!items.length) return;
    if (featured >= items.length) featured = 0;
    const it = items[featured];
    const img = $("ncard-img");
    const own = newsPic(it, featured);
    if (img.getAttribute("src") !== own) {
      img.onerror = () => { img.onerror = null; img.src = "img/" + NEWS_PICS[0] + ".webp"; };
      img.src = own;
    }
    $("ncard-title").textContent = pick(it.title);
    $("ncard-kick").textContent = t("news") + (it.date ? " · " + formatDate(it.date) : "");
    $("ncard-pin").hidden = !it.pinned;
    const dashes = $("ncard-dashes");
    if (dashes.children.length !== items.length) {
      dashes.replaceChildren();
      items.forEach((_, i) => {
        const b = el("b");
        b.setAttribute("role", "button");
        b.setAttribute("aria-label", String(i + 1));
        b.onclick = (e) => { e.stopPropagation(); featured = i; rotateNews(true); };
        dashes.append(b);
      });
    }
    [...dashes.children].forEach((b, i) => {
      b.classList.remove("on");
      if (i === featured) { void b.offsetWidth; b.classList.add("on"); }
    });
  }
  function rotateNews(now) {
    clearTimeout(rotateTimer);
    if (now) renderFeatured();
    if (document.documentElement.classList.contains("still")) return;
    rotateTimer = setTimeout(() => {
      // in the tray or on another tab: no turning (the dash animation stands too, body.idle)
      if (tab === "home" && !document.body.classList.contains("idle")) featured += 1;
      rotateNews(true);
    }, NEWS_ROTATE_MS);
  }

  // 0.8.0: the tiles and chips of the main screen and «Помощь»: only real numbers (the PC check, the cache scan, news.json,
  // the status); unknown — no line
  function renderTiles() {
    const vram = pcReport && pcReport.vram > 0 ? pcReport.vram : gfxInfo && gfxInfo.vram > 0 ? gfxInfo.vram : 0;
    const rec = pcReport && pcReport.recommend;
    $("tile-pc").textContent = vram ? t(rec ? "card_pc_d" : "card_pc_vram", { g: boxGb(vram), p: presetName(rec) }) : t("card_pc_check");
    const rules = (newsData && Array.isArray(newsData.rules) ? newsData.rules : []).filter((r) => pick(r.title) || pick(r.text)).length;
    $("tile-rules").textContent = rules ? t("card_rules_d", { n: rules }) : "";
    $("tile-cache").textContent = cacheBytes != null ? t("cache_tile", { s: formatSize(cacheBytes) }) : "";
    $("tile-gfx").textContent = t("gfx_now", { p: presetName(prefs.gfxPreset) });
    const chip = (id, text) => { $(id).textContent = text || ""; $(id).hidden = !text; };
    chip("chip-ping", pingMs != null ? t("ping_chip", { n: pingMs }) : "");
    chip("chip-vram", vram ? t("vram_chip", { g: boxGb(vram) }) : "");
    chip("chip-cache", cacheBytes != null ? t("texfix_size", { s: formatSize(cacheBytes) }) : "");
    chip("chip-gfx", t("gfx_now", { p: presetName(prefs.gfxPreset) }));
  }

  // 0.8.0: «05 Поддержка», like «Поддержать» in the F2 menu (support.js): the sections as tiles, no prices; every click
  // opens the support page of our site (the site link of launcher.config.json), payment only there
  const SUPPORT_ICONS = {
    guns: '<path d="M3 10h13l2-2h3v3l-3 1v2h-4l-1 3H9l1-3H3z"/>',
    redux: '<circle cx="12" cy="12" r="8"/><path d="M12 4v16M4 12h16"/>',
    tag: '<circle cx="12" cy="8" r="4"/><path d="M4 21c1.5-4 4.5-6 8-6s6.5 2 8 6"/>',
    title: '<path d="M8 4h8v5a4 4 0 0 1-8 0zM12 13v4M8 20h8M8 6H5v1a3 3 0 0 0 3 3M16 6h3v1a3 3 0 0 1-3 3"/>',
    queue: '<circle cx="9" cy="8" r="3"/><circle cx="17" cy="9" r="2.5"/><path d="M3 20c.8-3.5 3.2-5 6-5s5.2 1.5 6 5M15 15.5c2.6-.3 4.6 1 5.5 4"/>',
    open: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
    shield: '<path d="M12 3l7 3v5c0 4.5-3 8.2-7 10-4-1.8-7-5.5-7-10V6z"/><path d="M9 12l2 2 4-4"/>'
  };
  function svgIcon(name, width) {
    const s = document.createElementNS(SVG_NS, "svg");
    s.setAttribute("viewBox", "0 0 24 24");
    s.setAttribute("fill", "none");
    s.setAttribute("stroke", "currentColor");
    s.setAttribute("stroke-width", String(width || 1.8));
    s.setAttribute("stroke-linecap", "round");
    s.setAttribute("stroke-linejoin", "round");
    s.setAttribute("aria-hidden", "true");
    s.innerHTML = SUPPORT_ICONS[name] || "";
    return s;
  }
  function siteUrl() {
    const site = ((cfg && cfg.links) || []).find((l) => l.icon === "site" && /^https:\/\//.test(l.url || ""));
    return (site ? site.url : "https://coldz.vip").replace(/\/+$/, "");
  }
  function renderSupport() {
    const box = $("support-list");
    const D = window.SUPPORT;
    if (!D) return;
    const C = D.counts;
    const T = D.text[lang] || D.text.ru;
    const num = (n) => Number(n).toLocaleString(lang).replace(/\s/g, " ");
    const plural = (s, n) => {
      const f = String(s || "").split("|");
      let c = "other";
      try { c = new Intl.PluralRules(lang).select(n); } catch { /* other */ }
      const i = f.length >= 3 ? (c === "one" ? 0 : c === "few" ? 1 : 2) : (c === "one" ? 0 : 1);
      return (f[Math.min(i, f.length - 1)] || "").replace("{n}", num(n)).trim();
    };
    const go = (hash) => () => openExternal(siteUrl() + "/support.html" + hash);
    const tile = (cls, img, hash) => {
      const b = el("button", "s4 s4--" + cls);
      b.type = "button";
      const p = el("img");
      p.src = "img/f2_" + img + ".webp";
      p.alt = "";
      p.draggable = false;
      b.append(p);
      b.onclick = go(hash);
      return b;
    };
    const tx = (b) => { const s = el("span", "s4__tx"); b.append(s); return s; };
    const see = (b, s) => b.append(el("span", "s4__go", s || T.seeSite));
    box.replaceChildren();
    const shop = el("div", "shop4");
    const guns = tile("guns", "tile_guns_a", "#skins");
    const brk = el("span", "s4__brk");
    for (const [k, how, n] of D.groups) {
      const i = el("i", "", T["n2DnG_" + k]);
      i.append(el("em", "", (how === "upTo" ? T.n2DnUpTo : T.n2DnEach).replace("%s", num(n))));
      brk.append(i);
    }
    tx(guns).append(el("span", "s4__cnt", num(C.guns)), el("b", "", plural(T.n2DnGunsN, C.guns)), brk);
    const base = tile("base", "tile_base", "#bases");
    tx(base).append(el("b", "", T.n2DnBase), el("span", "", T.n2DnBaseT));
    see(base, T.n2DnBaseGo);
    const gates = tile("gates", "tile_gates2", "#gates");
    tx(gates).append(el("span", "s4__cnt", num(C.gates)), el("b", "", T.showGates), el("span", "", T.n2DnGatesT));
    see(gates);
    const redux = tile("redux", "tile_redux", "#redux");
    tx(redux).append(el("span", "s4__cnt", num(C.redux)), el("b", "", T.showRedux), el("span", "", plural(T.n2DnReduxN, C.redux)));
    see(redux);
    const tents = tile("tents", "tile_tents_mix", "#tents");
    const tc = el("span", "s4__cnt", num(C.tents));
    tc.append(el("span", "s4__new", T.n2DnNew));
    tx(tents).append(tc, el("b", "", T.showTents), el("span", "", T.n2DnTentsT));
    see(tents);
    const gps = tile("gps", "tile_gps3", "#gps");
    tx(gps).append(el("span", "s4__cnt", num(C.gps)), el("b", "", T.showGps), el("span", "", plural(T.n2DnGpsN, C.gps)));
    see(gps);
    shop.append(guns, base, gates, redux, tents, gps);
    // what the support gives and the button to the site (no prices)
    const offer = el("div", "offer3");
    const left = el("div", "offer3__l");
    left.append(el("b", "offer3__h", T.head), el("span", "offer3__lead", T.lead));
    const gift = el("button", "offer3__gift", T.n2DnGift);
    gift.type = "button";
    gift.onclick = go("#donate");
    left.append(gift);
    const right = el("div", "offer3__r");
    const chips = el("div", "ochips");
    const chip = (ic, s) => { const c = el("span"); c.append(svgIcon(ic), document.createTextNode(s)); return c; };
    chips.append(chip("guns", T.n2DnPGuns), chip("redux", plural(T.n2DnPReduxN, C.reduxSub)), chip("tag", T.n2DnPTag),
      chip("title", T.n2DnPTitle), chip("queue", T.n2DnPQueue));
    const row = el("div", "offer3__row");
    const buy = el("button", "btn offer3__buy");
    buy.type = "button";
    buy.append(svgIcon("open", 2), document.createTextNode(T.n2DnBuy));
    buy.onclick = go("#subscribe");
    row.append(buy, el("span", "offer3__auto", T.n2DnAuto));
    right.append(chips, row);
    offer.append(left, right);
    const trust = el("p", "sup__trust");
    trust.append(svgIcon("shield"), el("b", "", T.n2DnTrustB), document.createTextNode(" " + T.n2DnTrust));
    box.append(shop, offer, trust);
  }

  let newsAt = 0;
  let updateAt = 0;
  async function loadNews() {
    newsAt = Date.now();
    try {
      const res = await invoke("fetch_news");
      newsData = res.data;
      newsSource = res.source;
    } catch {
      newsData = newsData || { items: [] };
    }
    renderNews();
    renderRules();
    renderFeatured();
    renderTiles();
  }

  // ------------------------------------------------------------ updates
  async function checkUpdate() {
    updateAt = Date.now();
    try {
      const upd = await invoke("check_update");
      if (!upd) return;
      updateVersion = upd.version;
      renderUpdate();
      $("update").hidden = false;
    } catch (e) {
      // No internet or no release yet — the launcher works without updates.
      console.info("update check:", e);
    }
  }

  // 0.5.0: downloaded in the background: «installs itself when you close the launcher», the button still works
  let updateVersion = null;
  let updateReady = false;
  let portable = false;      // 0.5.0: the portable zip: a new version is downloaded by hand
  function renderUpdate() {
    if (!updateVersion || $("btn-update").disabled) return;
    $("update-text").textContent = t(portable ? "update_portable" : updateReady ? "update_ready" : "update_available", { v: updateVersion });
    $("btn-update").textContent = t(portable ? "update_download" : "update_install");
  }

  // 0.5.8: again every NEWS_EVERY_MS and UPDATE_EVERY_MS; `fresh` — the window was just opened: sooner
  function refreshFeed(fresh) {
    const now = Date.now();
    if (now - newsAt >= (fresh ? NEWS_ON_FOCUS_MS : NEWS_EVERY_MS)) loadNews().then(() => { refreshStatus(); refreshInfo(); });
    if (!updateVersion && now - updateAt >= (fresh ? NEWS_EVERY_MS : UPDATE_EVERY_MS)) checkUpdate();
  }

  async function installUpdate() {
    if (portable) {
      if (cfg && cfg.portableDownloadUrl) openExternal(cfg.portableDownloadUrl);
      return;
    }
    const btn = $("btn-update");
    btn.disabled = true;
    $("update-text").textContent = t("updating", { p: 0 });
    const unlisten = await T.event.listen("update-progress", (e) => {
      $("update-text").textContent = t("updating", { p: e.payload });
    });
    try {
      await invoke("install_update");
    } catch (e) {
      unlisten();
      btn.disabled = false;
      $("update-text").textContent = t("update_failed");
    }
  }

  // ------------------------------------------------------------ links
  const SVG_NS = "http://www.w3.org/2000/svg";

  // Social buttons from launcher.config.json "links"; empty url = not shown.
  // "langs" (20.11, Instagram): only in those window languages; none = every language
  function renderLinks() {
    const nav = $("socials");
    nav.replaceChildren();
    for (const link of (cfg && cfg.links) || []) {
      if (!link.url) continue;
      if (Array.isArray(link.langs) && link.langs.length && !link.langs.includes(lang)) continue;
      // 0.8.0 (вариант 10): the icon and the name, like on the site; a narrow window keeps only the icons (style.css)
      const btn = el("button", "social social--b");
      btn.dataset.icon = link.icon || "";
      btn.title = link.url.replace(/^https?:\/\/(www\.)?/, "");
      btn.setAttribute("aria-label", link.label);
      const path = window.ICONS && ICONS[link.icon];
      if (path) {
        const svg = document.createElementNS(SVG_NS, "svg");
        svg.setAttribute("class", "b");
        svg.setAttribute("viewBox", "0 0 24 24");
        svg.setAttribute("aria-hidden", "true");
        const p = document.createElementNS(SVG_NS, "path");
        p.setAttribute("d", path);
        svg.append(p);
        btn.append(svg);
      }
      // the name: VK in the window language; «Facebook (English)» is «Facebook» with the badge
      const name = link.icon === "vk" ? t("soc_vk") : link.badge ? link.label.replace(/\s*\(.*\)$/, "") : link.label;
      btn.append(el("span", null, name));
      if (link.badge) btn.append(el("span", "social__badge", link.badge));
      btn.onclick = () => openExternal(link.url);
      nav.append(btn);
    }
  }

  function openExternal(url) {
    invoke("open_external", { url }).catch((e) => console.warn("open link:", e));
  }

  // ------------------------------------------------------------ start
  async function init() {
    lang = detectLang();
    applyLang();

    $("lang").onchange = (e) => { lang = e.target.value; storageSet("lang", lang); applyLang(); if (prefs.tray) setTray(true); };
    $("btn-min").onclick = minimizeWindow;
    $("pref-tray").onchange = (e) => setTray(e.target.checked);
    $("pref-signin").onchange = (e) => setSigninAlways(e.target.checked);
    $("btn-helper-remove").onclick = removeHelper;
    // 0.8.0: the graphics preset (main screen and «Настройки»), the texture budget, the two cards of «Компьютер и помощь»
    document.querySelectorAll('input[name="preset"], input[name="gfx-preset"]').forEach((r) => { r.onchange = () => { if (r.checked) setGfxPreset(r.value); }; });
    document.querySelectorAll('input[name="gfx-budget"]').forEach((r) => { r.onchange = () => { if (r.checked) setBudgetMode(r.value); }; });
    $("gfx-budget-level").oninput = renderBudgetValue;
    $("gfx-budget-level").onchange = (e) => setBudgetMode("manual", Number(e.target.value));
    $("btn-gfx-restore").onclick = restoreGfx;
    $("btn-pc-open").onclick = () => openPc(true);
    $("btn-pc-use").onclick = usePcPreset;
    $("btn-pc-close").onclick = () => closeCard("pc");
    $("btn-texfix-open").onclick = () => openTexfix(true);
    $("btn-texfix-do").onclick = doTexfix;
    $("btn-texfix-close").onclick = () => { if (!texfixState.busy) closeCard("texfix"); };
    $("pref-netfix").onchange = (e) => setNetfix(e.target.checked);
    $("btn-reset-open").onclick = () => openReset(true);
    $("btn-reset-do").onclick = doReset;
    $("btn-reset-close").onclick = () => { if (!resetBusy) closeCard("reset"); };
    $("btn-max").onclick = () => appWindow.toggleMaximize();
    $("btn-close").onclick = () => appWindow.close();
    $("play").onclick = play;
    $("nick").oninput = onNickInput;
    $("nick").onkeydown = (e) => { if (e.key === "Enter" && !$("play").disabled) play(); };
    $("btn-copy").onclick = copyAddress;
    $("btn-recheck").onclick = refreshFivem;
    $("btn-pick-fivem").onclick = pickFivem;
    // 0.9.1: the GTA folder FiveM uses
    $("btn-gta-change").onclick = () => changeGta(null);
    // 0.9.0: the first-run wizard
    $("btn-wizard-next").onclick = wizardNext;
    $("btn-wizard-extra").onclick = () => wizardExtra(1);
    $("btn-wizard-extra2").onclick = () => wizardExtra(2);
    $("btn-wizard-close").onclick = closeWizard;
    $("btn-wizard-open").onclick = () => { $("settings").hidden = true; openWizard(); };
    $("btn-close-fivem").onclick = closeFivem;
    $("btn-storage-cancel").onclick = () => { invoke("storage_cancel").catch(() => {}); };
    $("btn-storage-skip").onclick = () => { storageUi = null; play({ skipStorage: true }); };
    $("btn-update").onclick = installUpdate;
    $("btn-net").onclick = () => { openNet(false); runNetCheck(); };
    $("btn-net-main").onclick = netMain;
    $("btn-net-more").onclick = () => { net.more = !net.more; renderNet(); };
    $("btn-net-without").onclick = () => { closeNet(); play({ without: true }); };
    $("btn-via-off").onclick = turnViaOff;
    $("btn-net-retry").onclick = () => { runNetCheck(); };
    $("btn-net-details").onclick = () => { openNet(false); };
    $("btn-net-close").onclick = closeNet;
    $("btn-restart-play").onclick = () => { $("restart").hidden = true; play({ fromRestart: true }); };
    $("btn-restart-close").onclick = () => { $("restart").hidden = true; };
    $("btn-authfail-go").onclick = authFailGo;
    $("btn-authfail-later").onclick = closeAuthFail;
    $("btn-hint-report").onclick = () => openReport();
    $("btn-hint-hide").onclick = hideHint;
    $("btn-settings").onclick = openSettings;
    $("btn-settings-close").onclick = () => { $("settings").hidden = true; };
    $("btn-report-open").onclick = () => openReport(true);
    $("btn-report-make").onclick = makeReport;
    $("btn-report-close").onclick = () => closeCard("report");
    document.addEventListener("keydown", (e) => {
      // the news card is a button for the keyboard too
      if ((e.key === "Enter" || e.key === " ") && e.target.matches && e.target.matches("[role=button][data-go]")) {
        e.preventDefault();
        e.target.click();
        return;
      }
      if (e.key !== "Escape") return;
      if (!$("restart").hidden) $("restart").hidden = true;
      else if (!$("authfail").hidden) closeAuthFail();
      else if (!$("wizard").hidden) closeWizard();
      else if (!$("reset").hidden) { if (!resetBusy) closeCard("reset"); }
      else if (!$("conflicts").hidden) $("btn-conflicts-later").click();
      else if (!$("pc").hidden) closeCard("pc");
      else if (!$("texfix").hidden) { if (!texfixState.busy) closeCard("texfix"); }
      else if (!$("report").hidden) closeCard("report");
      else if (!$("settings").hidden) $("settings").hidden = true;
      else if (!$("net").hidden) closeNet();
      else if (tab !== "home") showTab("home");
    });
    document.querySelectorAll(".tab").forEach((b) => { b.onclick = () => showTab(b.dataset.tab); });
    // 0.8.0: the tiles and cards: data-go — a tab, data-open — a card (the same as the buttons of «Настройки»)
    const OPEN = {
      net: () => { openNet(false); runNetCheck(); },
      pc: () => openPc(),
      texfix: () => openTexfix(),
      report: () => openReport(),
      reset: () => openReset(),
      settings: openSettings
    };
    document.addEventListener("click", (e) => {
      const target = e.target.closest && e.target.closest("[data-open], [data-go]");
      if (!target || target.closest(".dialog")) return;
      if (target.dataset.open) {
        if (OPEN[target.dataset.open]) OPEN[target.dataset.open]();
      } else showTab(target.dataset.go);
    });
    document.addEventListener("contextmenu", (e) => e.preventDefault());

    cfg = await invoke("get_config");
    $("version").textContent = "v" + cfg.version;
    try { portable = !!(await invoke("is_portable")); } catch { portable = false; }
    try { prefs = (await invoke("get_prefs")) || prefs; } catch { /* first start */ }
    try { netfix = (await invoke("netfix_status")) || netfix; } catch { /* older backend */ }
    // the tray icon comes back with the launcher (labels in the current language)
    if (prefs.tray) setTray(true);
    $("max-players").textContent = cfg.maxPlayers;
    $("email").textContent = cfg.ownerEmail;
    $("email").onclick = (e) => { e.preventDefault(); openExternal("mailto:" + cfg.ownerEmail); };
    $("btn-download").onclick = () => openExternal(cfg.fivemDownloadUrl);
    renderLinks();
    // the nick saved last time ("" = FiveM name)
    try { $("nick").value = (await invoke("get_nick")) || ""; } catch { /* first start */ }
    renderNick();

    await refreshFivem();
    loadHint();
    refreshStatus();
    // 0.9.0: the first-run wizard, by itself only on the very first run (src-tauri/src/lib.rs wizard_info.first)
    invoke("wizard_info").then((w) => { if (w && w.first) openWizard(); }).catch(() => {});
    // news.json may bring a new server address: check the status again right after it. Then (0.3.4) the connection
    // check once, quietly: about a second and ~70 KB; only a problem shows up (the line under «Играть»), and «Играть»
    // within a minute of a good result does not wait for a new one.
    loadNews().then(() => { refreshStatus(); runNetCheck(); refreshInfo(); });
    setTimeout(checkUpdate, 1500);
    T.event.listen("update-ready", () => { updateReady = true; renderUpdate(); }).catch(() => {});
    T.event.listen("storage-progress", (e) => onStorageProgress(e.payload)).catch(() => {});
    T.event.listen("signin-step", (e) => onSigninStep(e.payload)).catch(() => {});
    T.event.listen("helper-changed", () => refreshHelper()).catch(() => {});
    T.event.listen("netfix-step", (e) => onNetfixStep(e.payload)).catch(() => {});
    T.event.listen("fivem-trap", (e) => onFivemTrap(e.payload)).catch(() => {});
    T.event.listen("fivem-update-fail", (e) => onFivemUpdateFail(e.payload)).catch(() => {});
    T.event.listen("fivem-signin-fail", (e) => onFivemSigninFail(e.payload)).catch(() => {});
    T.event.listen("fivem-idle", (e) => onFivemIdle(e.payload)).catch(() => {});
    setTimeout(netfixAtStart, 2500);
    // 0.8.0: the numbers of the tiles: the preset and the video memory at once, the PC check and the cache size a little later
    // (only reads; after the connection check, so the start is not slower)
    refreshGfx();
    setTimeout(() => checkPc(true), 3000);
    setTimeout(scanCacheQuietly, 6000);
    rotateNews(false);

    setInterval(refreshStatus, STATUS_EVERY_MS);
    setInterval(refreshInfo, INFO_EVERY_MS);
    setInterval(() => { renderRestart(); renderWorld(); }, 15000);
    setInterval(() => refreshFeed(false), 60000);
    setInterval(() => { if (!fivemInstalled && document.hasFocus()) refreshFivem(); }, FIVEM_POLL_MS);

    // Endless animations pause while the window is not active (e.g. during the game).
    const setIdle = (idle) => document.body.classList.toggle("idle", idle);
    setIdle(!document.hasFocus());
    window.addEventListener("focus", () => { setIdle(false); refreshFivem(); refreshStatus(); refreshFeed(true); });
    window.addEventListener("blur", () => setIdle(true));
  }

  init().catch((e) => console.error(e));

  // ------------------------------------------------------------ browser preview
  // Only used when the page is opened without Tauri (e.g. ui/index.html in a browser).
  // ?fivem=0 — FiveM "not installed", ?address=0 — address not published yet, ?nick=down — the server does not
  // answer about the nick. A nick with "admin"/"админ" is rejected like the server does, "often" — too often.
  // ?run=open — FiveM is open (the link goes into it), ?run=starting — still starting, ?run=stuck — stuck in the
  // background («Close FiveM» button; ?run=stuck&close=fail — could not close everything).
  // ?fivem=0&pick=ok — «Choose FiveM.exe manually» finds it, &pick=wrong — the chosen file is not FiveM.exe.
  // Connection check (15.11): ?net=blocked — Cfx.re cut, COLDZ answers (the card on «Играть»), ?net=list — only the
  // server list is cut (no card on «Играть»), ?net=offline — nothing answers, ?net=server — the COLDZ server is down,
  // ?net=listserver — the server list and the COLDZ server (0.3.4: «server_down» first).
  // 0.3.4: the check also runs at start (blocked/offline: the line under «Играть»). ?netseq=blocked,ok — one mode per
  // check in turn (start, «Играть» / «Проверить ещё раз», ...), the last one repeats: another network.
  // &card=play — press «Играть» by itself after start, &card=check — «Проверить связь» (screenshots without clicks).
  // 0.3.5: ?route=reserve — the main server does not answer, a reserve route does («Подключение: запасной сервер»);
  // ?route=none — nothing answers (with ?net=server: the «server_down» card).
  // 0.4.0: ?net=signin — the FiveM sign-in is cut, the COLDZ server answers: «Играть» connects through it by itself (0.5.7);
  // &tunnel=0 — the COLDZ server does not answer either; &route=on — the sign-in through it is already on.
  // 0.9.8: ?net=update — only FiveM's update storage is cut: «Играть» connects through the COLDZ server too.
  // 0.5.7: &signin=cancel|port|noroute|fail — what goes wrong on «Играть» (the Windows prompt is declined, port 443 is taken,
  // ...); &hold=connect|prompt — stays on that step (screenshots); ?net=proxy — a VPN or proxy on the PC, &net=proxyok — the
  // same, but everything works; &more=1 — «Подробнее» open; ?step=cleanup — the line before Windows asks at start.
  function previewTauri() {
    const q = new URLSearchParams(location.search);
    // 01.12: ?lang=ru|en|es|pt-BR — window language; ?still=1 — animations at their end (screenshots of the look)
    if (q.get("lang")) storageSet("lang", q.get("lang"));
    if (q.get("still") === "1") document.documentElement.classList.add("still");
    let netCalls = 0;
    let signinOn = q.get("route") === "on";
    const helperMode = q.get("helper") || "no";
    const helperMock = { granted: helperMode === "on", can: helperMode !== "no", off: helperMode === "off" };
    // 0.9.7: ?stale=1 — the route is on with the names of an older news.json (until it is turned on again)
    let signinStale = q.get("stale") === "1";
    let gtaMock = null;   // 0.9.1: the folder chosen in this preview
    const card = q.get("card");
    if (card === "play" || card === "check") {
      setTimeout(() => document.getElementById(card === "play" ? "play" : "btn-net").click(), 1500);
    }
    if (q.get("more") === "1") setTimeout(() => document.getElementById("btn-net-more").click(), 4500);
    if (q.get("step")) setTimeout(() => { if (listeners["signin-step"]) listeners["signin-step"]({ payload: q.get("step") }); }, 1500);
    if (card === "report" || card === "settings" || card === "reset") {
      setTimeout(() => document.getElementById(card === "report" ? "btn-report-open" : "btn-settings").click(), 1500);
    }
    if (card === "reset") setTimeout(() => document.getElementById("btn-reset-open").click(), 2000);
    // 0.8.0: &card=gfx | pc | texfix — «Графика и FPS» and its cards. ?preset=potato|medium|good, &budget=manual&level=20
    // (above the safe 50 % of the 8 GB card: the warning), &budget=off; &orig=1 — «Вернуть мои настройки» is there;
    // &fivem=open — FiveM is running; &nofile=1 — the game has no settings file yet; &vram=8 — the game on the 8 GB
    // card (the weaker one: the hint); &cache=0 — the server cache is empty; &restore=fail; &disk=low — little free space
    // (0.8.0 design: «Графика» is a group of «Настройки», &card=gfx opens «Настройки»)
    if (["gfx", "pc", "texfix"].includes(card)) {
      setTimeout(() => document.getElementById("btn-settings").click(), 1500);
      if (card !== "gfx") setTimeout(() => document.getElementById(card === "pc" ? "btn-pc-open" : "btn-texfix-open").click(), 2300);
    }
    // 0.8.0: ?tab=news|rules|help|support — that tab after the start; ?world=0 — an older server without the weather vars,
    // ?world=day — day, clear, no event; else night, blizzard, -24°, a helicopter crash in 12 minutes
    if (["news", "rules", "help", "support"].includes(q.get("tab"))) {
      setTimeout(() => document.getElementById("tab-" + q.get("tab")).click(), 1200);
    }
    const gfxRunning = q.get("fivem") === "open";
    const gfxOn8 = q.get("vram") === "8";
    let gfxOrig = q.get("orig") === "1";
    let gfxPrefs = {
      tray: q.get("tray") === "1",
      texBudget: q.get("budget") !== "off" && q.get("texbudget") !== "0",
      texBudgetMode: q.get("budget") === "manual" ? "manual" : q.get("budget") === "off" || q.get("texbudget") === "0" ? "off" : "auto",
      texBudgetLevel: Number(q.get("level") || 0),
      gfxPreset: ["potato", "medium", "good"].includes(q.get("preset")) ? q.get("preset") : "",
      // 0.9.2: ?always=1 — «Всегда входить через сервер COLDZ» стоит
      // 0.9.9: ?always=1|0 — игрок сам поставил или снял галочку; ?auto=region|needed — включится по правилу лаунчера (ПК в
      // России, уже было нужно на этом ПК); без них — не включится (signinReason "off")
      // 0.9.9: ?auto=region&signin=cancel&card=play — «Нет» в окне Windows: строка под «Играть», второе «Играть» окна не
      // показывает; ?uac=no — «Нет» уже было (с &authfail=1: карточка сразу, без автоповтора; её кнопка спрашивает ещё раз)
      signinAlways: q.get("always") === "1"
    };
    const autoRule = ["region", "needed"].includes(q.get("auto")) ? q.get("auto") : null;
    gfxPrefs.signinAuto = q.get("always") === "1" || (!q.get("always") && !!autoRule);
    gfxPrefs.signinReason = q.get("always") ? "chosen" : autoRule || "off";
    let cacheBytes = q.get("cache") === "0" ? 0 : 46176812441;
    // 0.6.0: ?netfix=on (включена в настройках) | run (уже работает) | external | cancel | driver | network; &hold=download|prompt
    // ?reset=ok|partly|running|nothing — ответ «Удалить FiveM начисто»
    let netfixOn = ["on", "cancel", "driver", "network"].includes(q.get("netfix")) || q.get("netfix") === "run";
    let netfixActive = q.get("netfix") === "run";
    const data = {
      get_config: {
        serverName: "COLDZ", maxPlayers: 48, ownerEmail: "owner@example.com", version: "preview",
        fivemDownloadUrl: "https://fivem.net/", portableDownloadUrl: "https://github.com/Poopseeque/coldz-launcher/releases/latest",
        links: [
          { icon: "discord", label: "Discord", url: "https://discord.gg/coldzvip" },
          { icon: "telegram", label: "Telegram", url: "https://t.me/coldz_gta5" },
          { icon: "vk", label: "ВКонтакте", url: "https://vk.ru/coldz_server" },
          { icon: "youtube", label: "YouTube", url: "https://youtube.com/@coldzgta5" },
          { icon: "tiktok", label: "TikTok", langs: ["ru", "es"], url: "https://www.tiktok.com/@coldz_gta5" },
          { icon: "tiktok", label: "TikTok", langs: ["en"], url: "https://www.tiktok.com/@coldz_gta5_en" },
          { icon: "tiktok", label: "TikTok", langs: ["pt-BR"], url: "https://www.tiktok.com/@coldz_gta5_br" },
          { icon: "instagram", label: "Instagram", langs: ["ru", "es"], url: "https://www.instagram.com/coldz_gta5_dayz/" },
          { icon: "instagram", label: "Instagram", langs: ["en"], url: "https://www.instagram.com/coldz_gta5_dayz_en/" },
          { icon: "instagram", label: "Instagram", langs: ["pt-BR"], url: "https://www.instagram.com/coldz_gta5_dayz_br/" },
          { icon: "facebook", label: "Facebook (English)", badge: "EN", url: "https://www.facebook.com/profile.php?id=61595536000990" },
          { icon: "facebook", label: "Facebook (Português)", badge: "PT", url: "https://www.facebook.com/profile.php?id=61595611447942" },
          { icon: "site", label: "coldz.vip", url: "https://coldz.vip" }
        ]
      },
      detect_fivem: { installed: q.get("fivem") !== "0" },
      // 0.5.0: &portable=1 — the portable zip (with ?update=1: «download the new version»)
      is_portable: q.get("portable") === "1",
      get_prefs: gfxPrefs,
      server_status: q.get("address") === "0"
        ? { online: false, players: 0, maxPlayers: 48, pingMs: null, address: "" }
        : { online: true, players: 12, maxPlayers: 48, pingMs: 34, address: "203.0.113.10:30120", route: null },
      // 0.5.0: ?update=1 — a new version (downloaded in the background: «installs itself on close»)
      check_update: q.get("update") ? { version: "0.5.0", notes: null } : null
    };
    let previewNick = "";
    let previewStorageCancel = false;
    const listeners = {};
    // the route a check chose: a reserve address with ?route=reserve
    const previewRoute = () => {
      if (q.get("address") === "0") return;
      const mode = q.get("route");
      data.server_status.route = mode === "reserve" ? "reserve" : mode === "none" ? "none" : "main";
      data.server_status.address = mode === "reserve" ? "198.51.100.20:30120" : "203.0.113.10:30120";
    };
    const call = async (cmd, args) => {
      if (cmd === "fetch_news") {
        const r = await fetch("../news/news.json");
        return { source: "remote", data: await r.json() };
      }
      if (cmd === "get_nick") return previewNick;
      if (cmd === "send_nick") {
        const nick = (args && args.nick) || "";
        previewNick = nick;
        await new Promise((r) => setTimeout(r, 300));
        if (q.get("nick") === "down") return { status: "unreachable", nick };
        if (/admin|админ/i.test(nick)) return { status: "rejected", nick, reason: "reserved" };
        if (/often/i.test(nick)) return { status: "rejected", nick, reason: "often" };
        return { status: "ok", nick };
      }
      if (cmd === "play") {
        const run = q.get("run");
        if (run === "stuck") throw "fivem_stuck";
        // 0.5.4: &build=1 — the launcher has just set the game build (the «Continue» line)
        const action = run === "open" ? "passed" : run === "starting" ? "starting" : "launched";
        // 0.7.6: &budget=max|mid — the launcher has just raised FiveM's texture budget (12 GB card: 100 %, 8 GB: 50 %)
        const b = action === "launched" ? q.get("budget") : null;
        const budget = b === "max" ? { percent: 100, vramGb: 12 } : b === "mid" ? { percent: 50, vramGb: 8 } : undefined;
        // 0.8.0: ?preset=potato|medium|good — the preset was just written (one more sentence)
        const gfx = action === "launched" && gfxPrefs.gfxPreset ? { preset: gfxPrefs.gfxPreset, changed: 15 } : undefined;
        // 0.9.0: &ac=1 — the server requires the launcher («Не закрывайте лаунчер»)
        return { action, build: action === "launched" && q.get("build") === "1", budget, gfx, keepOpen: q.get("ac") === "1" };
      }
      // 0.5.4: ?storage=1 — a game file to download first (progress, «Отменить»); ?storage=fail — the download breaks;
      // ?storage=space — not enough space
      if (cmd === "game_build") {
        const st = q.get("storage");
        return { ok: true, storage: st ? { total: 1423288320, have: 300000000 } : null };
      }
      if (cmd === "storage_cancel") { previewStorageCancel = true; return null; }
      if (cmd === "storage_download") {
        previewStorageCancel = false;
        const st = q.get("storage");
        if (st === "space") throw "space";
        for (let i = 1; i <= 12; i++) {
          await new Promise((r) => setTimeout(r, 400));
          if (previewStorageCancel) throw "cancelled";
          if (st === "fail" && i === 4) throw "network";
          const fn = listeners["storage-progress"];
          if (fn) fn({ payload: i <= 10 ? { done: 300000000 + i * 112328832, total: 1423288320, phase: "download" } : { done: (i - 10) * 711644160, total: 1423288320, phase: "check" } });
        }
        return null;
      }
      if (cmd === "close_fivem") return q.get("close") === "fail" ? [2, 1] : [3, 0];
      if (cmd === "choose_route") {
        await new Promise((r) => setTimeout(r, 300));
        previewRoute();
        return { kind: data.server_status.route, address: data.server_status.address };
      }
      if (cmd === "check_network") {
        await new Promise((r) => setTimeout(r, 900));
        const seq = (q.get("netseq") || q.get("net") || "ok").split(",");
        const mode = seq[Math.min(netCalls++, seq.length - 1)];
        const svc = (id, ok, problem, critical) => ({ id, host: id + ".example", ok, problem: ok ? null : problem, status: ok ? 200 : null, bytes: 0, ms: 120, critical });
        const cut = mode === "blocked" || mode === "offline";
        const services = [
          svc("update", !cut && (mode !== "update" || (signinOn && q.get("tunnel") !== "0")), mode === "offline" ? "dns" : mode === "update" ? "tls" : "slow", true),
          svc("auth", !cut, "tls", true),
          svc("policy", !cut, "timeout", true),
          svc("services", mode !== "offline", "tls", false),
          svc("list", !cut && mode !== "list" && mode !== "listserver", "tls", false)
        ];
        const routeMode = ["reserve", "none"].includes(q.get("route")) ? q.get("route") : null;   // "on" is the sign-in
        const server = !["offline", "server", "listserver"].includes(mode) && !routeMode;
        // without ?route the reserve route answers like the main server (the 0.3.4 previews stay as they were)
        const reserve = routeMode === "reserve" ? mode !== "offline" : routeMode === "none" ? false : server;
        let verdict = { blocked: "cfx_blocked", list: "cfx_blocked", offline: "offline", server: "server_down", listserver: "server_down", update: services[0].ok ? "ok" : "cfx_blocked" }[mode] || "ok";
        if (reserve && (mode === "server" || mode === "listserver")) verdict = mode === "server" ? "ok" : "cfx_blocked";
        if (!server && !reserve && verdict === "ok") verdict = "server_down";
        previewRoute();
        // 0.4.0: the sign-in hosts and the backup route for them (always present in the preview, like news.json)
        const proxy = mode === "proxy" || mode === "proxyok";
        const signinCut = (mode === "signin" || mode === "proxy") && !signinOn;
        const tunnelOk = q.get("tunnel") !== "0";
        const signin = {
          groups: [
            { id: "rockstar", host: "scui.rockstargames.com", ok: !signinCut && (!signinOn || tunnelOk), problem: signinCut ? "connect" : null, status: signinCut ? null : 403, ms: 300 },
            { id: "cfx", host: "lambda.fivem.net", ok: true, problem: null, status: 200, ms: 140 }
          ],
          tunnel: { address: "198.51.100.20:8443", ok: tunnelOk, status: tunnelOk ? 403 : null, bytes: tunnelOk ? 99000 : 0, problem: tunnelOk ? null : "relay", ms: 420 },
          active: signinOn,
          blocked: signinCut,
          rescue: mode === "update" && !signinOn ? ["cfx-content.akamaized.net"] : []
        };
        const pings = [
          { kind: "main", index: 0, address: "203.0.113.10:30120", ms: server ? (proxy ? 1 : 34) : null },
          { kind: "reserve", index: 1, address: "198.51.100.20:30120", ms: reserve ? (proxy ? 1 : 52) : null },
          { kind: "reserve", index: 2, address: "198.51.100.30:30120", ms: reserve ? (proxy ? 1 : 88) : null }
        ];
        // the same order as netcheck.rs `plan`
        const down = server === false && reserve !== true;
        let plan = "go";
        if (verdict === "offline") plan = "offline";
        else if (down && (signin.blocked ? tunnelOk : !cut)) plan = "server";
        else if (signin.blocked) plan = tunnelOk ? "via" : "noroute";
        else if (signin.active && signin.groups.some((g) => !g.ok)) plan = "via_bad";
        else if (cut || !services[0].ok) plan = signin.rescue.length && tunnelOk ? "via" : "cfx";
        if (proxy && plan !== "go") plan = "proxy";
        return { verdict, blocking: cut || !services[0].ok, services, server, reserve, route: data.server_status.route, signin, pings, proxy, plan, ms: 900 };
      }
      if (cmd === "fivem_state") return { open: "passed", starting: "starting", stuck: "stuck" }[q.get("run")] || "launch";
      if (cmd === "signin_enable") {
        const step = async (name, ms) => {
          if (listeners["signin-step"]) listeners["signin-step"]({ payload: name });
          await new Promise((r) => { if (q.get("hold") !== name) setTimeout(r, ms); });
        };
        await step("connect", 1200);
        const bad = { port: "port_busy", noroute: "no_route", cancel: "cancelled", fail: "failed" }[q.get("signin")];
        if (bad === "port_busy" || bad === "no_route") throw bad;
        // 0.9.9: ?helper=on — the permission is given: no prompt; ?helper=new — this prompt gives it (the line says «один раз»)
        if (helperMock.granted && !bad) {
          signinOn = true;
          signinStale = false;
          return { active: true, ip: "127.0.0.1", hosts: 12, tunnel: "198.51.100.20:8443", quietOff: true };
        }
        await step(helperMock.can && !helperMock.off ? "prompt_once" : "prompt", 1800);
        if (bad) throw bad;
        if (helperMock.can && !helperMock.off) helperMock.granted = true;
        signinOn = true;
        signinStale = false;
        return { active: true, ip: "127.0.0.1", hosts: 12, tunnel: "198.51.100.20:8443", quietOff: true };
      }
      // 0.9.9: ?helper=on|new|off|no — given | not yet | taken back | not for this launcher (portable, standard user);
      // &helperremove=cancel|fail — what «Убрать» meets
      if (cmd === "helper_info") return { ...helperMock };
      if (cmd === "helper_allow") { helperMock.off = false; return { ...helperMock }; }
      if (cmd === "helper_remove") {
        await new Promise((r) => setTimeout(r, 1500));
        const bad = { cancel: "cancelled", fail: "failed" }[q.get("helperremove")];
        if (bad) throw bad;
        signinOn = false;
        Object.assign(helperMock, { granted: false, off: true });
        return { ...helperMock };
      }
      if (cmd === "signin_disable") {
        await new Promise((r) => setTimeout(r, 600));
        if (q.get("signin") === "cancel") throw "cancelled";
        signinOn = false;
        return { active: false, ip: null, hosts: 0, tunnel: null, quietOff: false };
      }
      if (cmd === "signin_stale") return signinOn && signinStale;
      if (cmd === "signin_status") return { active: signinOn, ip: null, hosts: 0, tunnel: null, quietOff: q.get("quiet") !== "0" };
      if (cmd === "pick_fivem") {
        await new Promise((r) => setTimeout(r, 300));
        if (q.get("pick") === "wrong") throw "not_fivem";
        if (q.get("pick") === "ok") return { installed: true, path: "D:\\Games\\FiveM\\FiveM.exe", foundBy: "manual" };
        return null;
      }
      // 0.9.1: ?gta=none|missing|nofivem — the GTA folder in «Настройки»; &gtaerr=<code> — the change fails with it
      if (cmd === "gta_folder" || cmd === "set_gta_folder") {
        const g = q.get("gta");
        const all = ["E:\\SteamLibrary\\steamapps\\common\\Grand Theft Auto V", "D:\\Rockstar Games\\Grand Theft Auto V"];
        if (cmd === "set_gta_folder") {
          await new Promise((r) => setTimeout(r, 300));
          if (q.get("gtaerr")) throw q.get("gtaerr");
          gtaMock = (args && args.dir) || "C:\\Games\\GTA V";
        }
        const path = g === "none" && !gtaMock ? null : gtaMock || all[0];
        return { fivem: g !== "nofivem", path, ok: g !== "missing" || !!gtaMock, others: all.filter((d) => d !== path) };
      }
      // 0.5.0: ?hint=fixup|low_disk|two_gta|onedrive|slow_disk|crash — the line after a FiveM crash; &card=report —
      // the support report card, &card=settings — the settings card
      // 0.5.0: ?restart=<minutes> — a restart announced (1 = the card on «Играть»)
      if (cmd === "set_tray") { gfxPrefs = { ...gfxPrefs, tray: !!(args && args.on) }; return gfxPrefs; }
      if (cmd === "set_signin_always") { gfxPrefs = { ...gfxPrefs, signinAlways: !!(args && args.on), signinAuto: !!(args && args.on), signinReason: "chosen" }; return gfxPrefs; }
      if (cmd === "get_prefs") return gfxPrefs;
      // 0.9.9: the automatic «Играть» after FiveM's failed sign-in: the relay in use after the switch (null: the route is off)
      // (Rust has remembered by then that it is needed on this PC, unless the player chose himself)
      if (cmd === "signin_retry") {
        await new Promise((r) => setTimeout(r, 400));
        if (!signinOn && gfxPrefs.signinReason !== "chosen") gfxPrefs = { ...gfxPrefs, signinAuto: true, signinReason: "needed" };
        return signinOn ? "198.51.100.30:8443" : null;
      }
      // 0.9.9: ?resend=fail — the link could not go into FiveM once more (FiveM is not open with its window)
      if (cmd === "resend_link") { await new Promise((r) => setTimeout(r, 300)); if (q.get("resend") === "fail") throw "not_open"; return null; }
      // 0.8.0: «Графика и FPS» (src-tauri/src/lib.rs gfx_info, set_gfx_preset, set_tex_budget_mode, gfx_restore, pc_check,
      // texfix_scan, texfix_clean)
      if (cmd === "set_gfx_preset") { gfxPrefs = { ...gfxPrefs, gfxPreset: (args && args.preset) || "" }; return gfxPrefs; }
      if (cmd === "set_tex_budget_mode") {
        const mode = ["auto", "manual", "off"].includes(args && args.mode) ? args.mode : "auto";
        const level = args && args.level != null ? Math.max(0, Math.min(20, args.level)) : gfxPrefs.texBudgetLevel;
        gfxPrefs = { ...gfxPrefs, texBudgetMode: mode, texBudget: mode !== "off", texBudgetLevel: mode === "manual" ? level : gfxPrefs.texBudgetLevel };
        return gfxPrefs;
      }
      if (cmd === "gfx_info") {
        await new Promise((r) => setTimeout(r, 200));
        const card = gfxOn8 ? "NVIDIA GeForce RTX 2080" : "NVIDIA GeForce RTX 5090";
        return {
          prefs: gfxPrefs, running: gfxRunning, vram: (gfxOn8 ? 7982 : 32186) * 1048576, card, safeLevel: gfxOn8 ? 10 : 20, budgetNow: 20,
          state: { file: q.get("nofile") !== "1", orig: gfxOrig, card }
        };
      }
      if (cmd === "gfx_restore") {
        await new Promise((r) => setTimeout(r, 400));
        if (gfxRunning) throw "running";
        if (q.get("restore") === "fail") throw "failed";
        if (!gfxOrig) throw "no_backup";
        gfxOrig = false;
        gfxPrefs = { ...gfxPrefs, gfxPreset: "" };
        return { changed: 16, prefs: gfxPrefs };
      }
      if (cmd === "pc_check") {
        await new Promise((r) => setTimeout(r, 500));
        return {
          adapters: [
            { name: "NVIDIA GeForce RTX 5090", vram: 32186 * 1048576, game: !gfxOn8 },
            { name: "NVIDIA GeForce RTX 2080", vram: 7982 * 1048576, game: gfxOn8 }
          ],
          vram: (gfxOn8 ? 7982 : 32186) * 1048576, safeLevel: gfxOn8 ? 10 : 20, ram: 68719476736,
          cpu: "AMD Ryzen 9 7950X3D 16-Core Processor", threads: 32,
          disk: { root: "C:\\", free: 513793060864, total: 999253078016, kind: "ssd" }, diskLow: q.get("disk") === "low",
          recommend: gfxOn8 ? "medium" : "good", weakerCard: gfxOn8
        };
      }
      if (cmd === "texfix_scan") {
        await new Promise((r) => setTimeout(r, 600));
        const dirs = ["C:\\Users\\x\\AppData\\Local\\FiveM\\FiveM.app\\data\\server-cache", "C:\\Users\\x\\AppData\\Local\\FiveM\\FiveM.app\\data\\server-cache-priv"];
        return { found: { dirs, bytes: cacheBytes, files: cacheBytes ? 77833 : 0, links: [] }, running: gfxRunning };
      }
      if (cmd === "texfix_clean") {
        await new Promise((r) => setTimeout(r, 1200));
        if (gfxRunning) throw "running";
        const freed = cacheBytes;
        cacheBytes = 0;
        return { bytes: freed, files: 77833, failed: 0 };
      }
      if (cmd === "netfix_status") return { enabled: netfixOn, active: netfixActive, external: q.get("netfix") === "external", ready: false };
      if (cmd === "netfix_set") { netfixOn = !!(args && args.on); if (!netfixOn) netfixActive = false; return { enabled: netfixOn, active: netfixActive, external: false, ready: false }; }
      if (cmd === "netfix_stop") { netfixActive = false; return { enabled: netfixOn, active: false, external: false, ready: true }; }
      if (cmd === "netfix_conflicts") {
        // 0.7.3: ?others=1 — на ПК работают VPN и свой «запрет»
        return q.get("others") ? [
          { name: "AmneziaVPN", kind: "vpn", processes: ["AmneziaVPN.exe"], services: ["AmneziaVPN-service"], restore: true },
          { name: "zapret", kind: "dpi", processes: ["winws.exe"], services: ["zapret"], restore: true }
        ] : [];
      }
      if (cmd === "netfix_start") {
        const step = async (name, ms) => {
          if (listeners["netfix-step"]) listeners["netfix-step"]({ payload: name });
          await new Promise((r) => { if (q.get("hold") !== name) setTimeout(r, ms); });
        };
        await step("download", 1500);
        if (q.get("netfix") === "network") throw "network";
        await step("prompt", 1800);
        const bad = { cancel: "cancelled", driver: "driver" }[q.get("netfix")];
        if (bad) throw bad;
        netfixActive = true;
        return { enabled: true, active: true, external: false, ready: true };
      }
      if (cmd === "fivem_reset") {
        await new Promise((r) => setTimeout(r, 900));
        const r = q.get("reset") || "ok";
        if (r === "running") return { removed: [], failed: [], stillRunning: 2 };
        if (r === "nothing") return { removed: [], failed: [], stillRunning: 0 };
        if (r === "partly") return { removed: ["C:\\Users\\x\\AppData\\Roaming\\CitizenFX"], failed: ["C:\\Users\\x\\AppData\\Local\\FiveM"], stillRunning: 0 };
        return { removed: ["C:\\Users\\x\\AppData\\Local\\FiveM", "C:\\Users\\x\\AppData\\Roaming\\CitizenFX"], failed: [], stillRunning: 0 };
      }
      if (cmd === "minimize_window") return null;
      if (cmd === "server_info") {
        const m = q.get("restart");
        const restartIn = m != null ? Number(m) * 60 - 20 : null;
        // 0.9.0: ?notice=<text> — the server's line under the status (znotice, F10)
        const n = q.get("notice");
        const notice = n ? { notice: n, noticeLeft: 3600 } : {};
        const w = q.get("world");
        if (w === "0") return { restartIn, ...notice };
        if (w === "day") return { restartIn, temp: -7, hour: 13, night: false, weather: "CLEAR", ...notice };
        return { restartIn, temp: -24, hour: 23, night: true, weather: "BLIZZARD", event: "crash", eventIn: 12 * 60 - 5, ...notice };
      }
      // 0.9.0: ?queue=8,4 (place, minutes) | sub | full — the server is full; ?clan=Лёд,Иней — the clan online
      if (cmd === "play_lines") {
        const out = {};
        const qq = q.get("queue");
        if (qq === "sub") out.queue = { position: 2, minutes: 1, priority: true, full: true };
        else if (qq === "full") out.queue = { priority: false, full: true };
        else if (qq) { const [n, mm] = qq.split(",").map(Number); out.queue = { position: n || 8, minutes: mm || null, priority: false, full: true }; }
        const cl = q.get("clan");
        if (cl) out.clan = { name: "Север", online: cl.split(",") };
        return out;
      }
      if (cmd === "launch_report") return null;
      // 0.9.0: ?wizard=1 — the first-run wizard opens by itself; &gta=0 — GTA 5 not found; &fivem=0 — FiveM not found
      if (cmd === "wizard_info") {
        const noFivem = q.get("fivem") === "0";
        return { first: q.get("wizard") === "1", gta: q.get("gta") === "0" ? null : "D:\\Games\\Grand Theft Auto V",
          fivem: noFivem ? { installed: false, path: null, foundBy: null } : { installed: true, path: "C:\\Users\\x\\AppData\\Local\\FiveM\\FiveM.exe", foundBy: "folder" } };
      }
      if (cmd === "wizard_done") return null;
      if (cmd === "crash_hint") {
        const key = q.get("hint");
        if (!key) return null;
        const detail = { fixup: "prop_tree_01.ydr", low_disk: "C:", two_gta: "D:\\Games\\Grand Theft Auto V" }[key] || "";
        return { key, detail, gb: key === "low_disk" ? 3 : 0, at: 1794950000 };
      }
      if (cmd === "support_preview") {
        await new Promise((r) => setTimeout(r, 400));
        return {
          files: [
            { name: "net-check.log", size: 48213, at: 1794950000 },
            { name: "fivem-search.log", size: 9120, at: 1794950000 },
            { name: "CitizenFX_log_2026-11-18T134401.log", size: 812004, at: 1794950000 },
            { name: "85f04185-913c-47f4-a763-f425b702f3d7.dmp.gamelog", size: 116010, at: 1794950000 },
            { name: "system.txt", size: 0, at: 1794950000 }
          ],
          dump: { name: "85f04185-913c-47f4-a763-f425b702f3d7.dmp", size: 18071304, at: 1794950000 },
          dumpsToday: 2
        };
      }
      if (cmd === "support_create") {
        await new Promise((r) => setTimeout(r, 600));
        return { path: "C:\\Users\\<user>\\Desktop\\COLDZ-support-20261118-223005.zip", name: "COLDZ-support-20261118-223005.zip", size: 1000 };
      }
      if (cmd === "open_external") { console.log("[preview]", cmd); return "ok"; }
      return data[cmd];
    };
    const win = { minimize: async () => {}, toggleMaximize: async () => {}, close: async () => {}, unminimize: async () => {}, setFocus: async () => {} };
    const listen = async (name, fn) => {
      listeners[name] = fn;
      if (name === "update-ready" && q.get("update")) setTimeout(() => fn({ payload: "0.5.0" }), 2500);
      // 0.9.5: ?authfail=1 — FiveM could not sign in (the card after «Играть»); ?authfail=via — the same with the sign-in
      // through the COLDZ server on
      // 0.9.9: ?authfail=1 — the launcher closes FiveM and starts again by itself (the line under «Играть»); ?authfail=via — the
      // same with the sign-in through the COLDZ server on (a pause, the next relay); ?authfail=ask — the player turned it off
      // himself: the card with «Включить и запустить снова»; ?authfail=gaveup | gaveupvia — 3 tries did not help: the card
      // with the report (off | on)
      const af = q.get("authfail");
      if (name === "fivem-signin-fail" && af) {
        const via = af === "via" || af === "gaveupvia";
        setTimeout(() => fn({ payload: { via, refused: af === "ask", maxAuto: af.startsWith("gaveup") ? 0 : 3 } }), 2500);
      }
      // 0.9.9: ?idle=1 — FiveM's menu is up, the join has not started: the link once more (the line); ?idle=2 — and a minute
      // later still nothing: F8 + connect (here after 8 s)
      if (name === "fivem-idle" && ["1", "2"].includes(q.get("idle"))) {
        setTimeout(() => fn({ payload: { n: 1 } }), 2500);
        if (q.get("idle") === "2") setTimeout(() => fn({ payload: { n: 2 } }), 8000);
      }
      return () => {};
    };
    return { core: { invoke: call }, window: { getCurrentWindow: () => win }, event: { listen } };
  }
})();
