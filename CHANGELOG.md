# История версий лаунчера COLDZ

Новые версии сверху. Первая строка записи: текст для `npm run release -- -Notes "…"` (он попадает в `latest.json`
и в описание выпуска на GitHub), ниже подробности. Порядок выпуска: README, раздел 5, и `docs/ПРАВИЛА.md`.

## 0.9.9 (не выпущено)

- Вход в FiveM стал проще: если нужно, лаунчер сам проводит его через сервер COLDZ, ничего включать не надо. Windows спросит разрешение один раз, дальше без окна. Если FiveM не смог войти или вход на сервер не начался, лаунчер сам попробует ещё раз.
- EN: Signing in to FiveM is simpler: when needed, the launcher takes it through the COLDZ server by itself, nothing to turn on. Windows asks for permission once, after that no window. If FiveM could not sign in or joining the server did not start, the launcher tries again by itself.
- ES: Entrar en FiveM es más fácil: si hace falta, el lanzador lleva el inicio de sesión por el servidor COLDZ solo, no hay que activar nada. Windows pide permiso una sola vez, después sin ventana. Si FiveM no pudo iniciar sesión o la entrada al servidor no empezó, el lanzador lo intenta otra vez solo.
- PT-BR: Entrar no FiveM ficou mais fácil: quando precisa, o launcher leva o login pelo servidor COLDZ sozinho, não é preciso ligar nada. O Windows pede permissão uma vez só, depois sem janela. Se o FiveM não conseguiu fazer login ou a entrada no servidor não começou, o launcher tenta de novo sozinho.
- Александр 18.12: «всё, что сейчас кнопки и галочки, должно происходить само»; игроки пишут «как войти, ничего не понимаю»,
  про галочку «Всегда входить через сервер COLDZ» (0.9.2) не знают. README 8.
- `signinauto.rs`: пока игрок сам не нажимал галочку, «Играть» включает вход через сервер COLDZ, если ПК в России (регион
  Windows `RU` по `GetUserDefaultGeoName` или один из 21 российского часового пояса Windows) или если на этом ПК он уже был
  нужен (`settings.json signinNeeded`: план `via`, отказ входа FiveM, «Error updating FiveM»). Клик по галочке —
  выбор игрока (`signinChosen`), снятая галочка — явное «выключено». Старые `settings.json`: `signinAlways: true` — выбран,
  `false` — не выбран (было значением по умолчанию). Окно получает `signinAuto` и `signinReason` в `Prefs`.
- Отказ входа FiveM (0.9.5): карточка с кнопкой осталась только тому, кто сам выключил вход. Остальным лаунчер закрывает
  FiveM и нажимает «Играть» сам: выключен — включится (окно Windows после строки под «Играть»); уже включён — через 8 с и
  через следующий отвечающий релей (`signin_retry`). Общий предел с ловушкой и обновлением: 3 автоповтора за заход, потом
  карточка «не помог» с отчётом для поддержки. Каждая попытка в `net-check.log` и `fivem-search.log`.
- FiveM открылся, а вход за минуту не начался (0.9.5): сначала лаунчер сам отправляет ссылку в открытый FiveM ещё раз
  (`resend_link`, без проверки связи и без запуска), подсказка F8 только если и через минуту ничего (`trapretry.rs Idle`, до
  двух событий за запуск).
- «Нет» в окне Windows, когда вход включало правило лаунчера (причина `region`/`needed`, не план `via`): до закрытия
  лаунчера окно само больше не появляется ни на «Играть», ни при автоповторе; под «Играть» строка `uac_declined`. Отказ входа
  FiveM после такого «Нет»: сразу карточка `authfail_uac` без автоповторов, её кнопка закрывает FiveM и один раз снова
  спрашивает Windows (галочка в «Настройках» не меняется). План `via` спрашивает как раньше; клик по галочке снимает запрет.
- Одно разрешение Windows навсегда (Александр 18.12: «Да, убирай окно», README 9, `helper.rs`): первое окно Windows при
  включении входа через сервер COLDZ заодно ставит помощника в `C:\Program Files\COLDZ\helper` (папка и exe только для
  администраторов, права проверяются после установки) и задание планировщика без триггеров «с наивысшими правами» для этого
  пользователя; дальше «Играть» запускает задание через COM, окна нет. Помощник берёт имена только из вшитого или подписанного
  `news.json`, адрес только у слушателя лаунчера, от вызывающего строгие шесть слов; живёт, пока жив лаунчер. Любая ошибка:
  окно, как раньше. Портативная версия и пользователь без прав администратора: окно, как раньше. Снятие: «Настройки» →
  «Связь» → «Убрать» (одно окно) и удаление лаунчера (хук NSIS, не при обновлении). Установщик остаётся `currentUser`.
- Не проверено вживую (одно разрешение): установка, задание и снятие с настоящими правами (тесты `helper::tests::admin_*`,
  README 9), антивирусы, удаление с хуком.
- Не проверено вживую: настоящий отказ входа и регион России на этом ПК (не РФ) не вызвать; проверены правила, сторож на
  файле, тексты и окно в предпросмотре.

## 0.9.8 (15.12.2026)

- Если у вас не открывается FiveM с ошибкой «Error updating FiveM», лаунчер сам проведёт обновление FiveM через сервер COLDZ: просто нажмите «Играть».
- EN: If FiveM does not open and shows "Error updating FiveM", the launcher now gets the FiveM update through the COLDZ server by itself: just press "Play".
- ES: Si FiveM no se abre y muestra «Error updating FiveM», el lanzador ahora recibe la actualización de FiveM por el servidor COLDZ: solo pulsa «Jugar».
- PT-BR: Se o FiveM não abre e mostra «Error updating FiveM», o launcher agora recebe a atualização do FiveM pelo servidor COLDZ: é só clicar em «Jogar».
- Игрок 15.12 (видео и два скрина): вход через сервер COLDZ включился, но `cfx-content.akamaized.net` идёт напрямую с 8.12
  (группа `cfx` выключена), а его соединение сбрасывается: «An error (35, OpenSSL SSL_connect: Connection was reset …) occurred
  while checking the game version». Релеи у него живы: «готов» в проверке связи значит, что 32 КБ и больше с этого же адреса
  через релей дошли.
- `signin.rs rescue` (`launcher.config.json`, в `news.json` ключ `signin.rescue`): имена, которые релей несёт только тому, у кого
  они не отвечают напрямую. Сейчас одно: `cfx-content.akamaized.net`. `netcheck::plan` даёт `via` и тогда, когда режут только
  его. Блокировка мигает («зашёл раза с пятого»): после удачного ответа ещё 4 соединения (`Probe::flaky`), а если FiveM всё же
  показал «Error updating FiveM», лаунчер закрывает его и сам запускает снова через сервер COLDZ (`Seen::UpdateFail`,
  `onFivemUpdateFail`, до 3 раз). Группы `cnl` и `cfx` не тронуты: `cnl` через релей давал «Early-exit trap» (0.9.7). README 7я.

## 0.9.7 (15.12.2026)

- Меньше вылетов с ошибкой «Early-exit trap» при входе через сервер COLDZ: через него теперь идёт только вход Rockstar, а новый список адресов лаунчер применяет сам при следующем «Играть».
- EN: Fewer "Early-exit trap" crashes when signing in through the COLDZ server: only the Rockstar sign-in goes through it now, and the launcher applies a new address list by itself on the next "Play".
- ES: Menos cierres con «Early-exit trap» al iniciar sesión por el servidor COLDZ: por él pasa solo el inicio de sesión de Rockstar, y el lanzador aplica la nueva lista de direcciones al pulsar «Jugar».
- PT-BR: Menos quedas com «Early-exit trap» ao entrar pelo servidor COLDZ: só o login da Rockstar passa por ele, e o launcher aplica a nova lista de endereços no próximo «Jogar».
- Журнал релея против журнала выходов, 8–14.12: 172 из 183 ловушек у игроков, чьё `cnl.cfx-services.net` шло через релей
  (42 % их выходов, у остальных 1,4 %). Группа `cnl` выключена в `news.json` 15.12, `cfx` — с 8.12; во вшитом
  `launcher.config.json` группа `cfx` тоже выключена (`"check": []`).
- `signin_stale`: маршрут включён со старым списком имён (лаунчер открыт, `news.json` сменился) — «Играть» снимает блок hosts
  и ставит новый, одно окно Windows; под открытым FiveM не трогает. `signin_resume` не подхватывает блок с другим списком.
- 0.9.6 (самый быстрый запасной маршрут) в эту версию не вошла: отдельная невыпущенная ветка.

## 0.9.5 (11.12.2026)

- Если FiveM пишет «Failed to connect to authentication services», лаунчер предложит одной кнопкой включить вход через сервер COLDZ и сам перезапустит FiveM. Если FiveM открылся, а вход за минуту не начался, лаунчер подскажет: нажать F8 и ввести connect с адресом. В проверке связи понятнее: видно, включён ли вход через сервер COLDZ.
- EN: If FiveM says "Failed to connect to authentication services", the launcher offers one button to turn on sign-in through the COLDZ server and restarts FiveM by itself. The connection check is clearer: it shows whether sign-in through the COLDZ server is on.
- ES: Si FiveM muestra «Failed to connect to authentication services», el lanzador ofrece un botón para activar el inicio de sesión por el servidor COLDZ y reinicia FiveM solo. La comprobación de conexión es más clara: muestra si el inicio de sesión por el servidor COLDZ está activo.
- PT-BR: Se o FiveM mostrar «Failed to connect to authentication services», o launcher oferece um botão para ligar o login pelo servidor COLDZ e reinicia o FiveM sozinho. A verificação de conexão ficou mais clara: mostra se o login pelo servidor COLDZ está ligado.
- Игрок 11.12 (видео): проверка связи вся зелёная, план `go`, вход через сервер COLDZ не включился, FiveM: «Failed to
  connect to authentication services in a reasonable timespan». Про галочку «Всегда входить через сервер COLDZ» он не знал.
- `signinfail.rs`: строка FiveM `OnConnectionError: Failed to connect to authentication services…` (лог игрока 7.12,
  `E:/COLDZ-work/краши_0712`); строка ожидания `OnConnectionProgress: Connecting to authentication services` не считается.
  Сторож запуска `trapretry.rs watch` видит её раньше ловушки (`Seen::SigninFail`), без автоповтора; запись в
  `fivem-search.log` и `net-check.log`, событие `fivem-signin-fail { via }`.
- Окно: карточка `#authfail` (README 7ю). Выключен: «Включить и запустить снова» = галочка (`set_signin_always`), закрыть
  FiveM, «Играть» (окно Windows по клику игрока). Включён и не помог: «через минуту ещё раз» и «Собрать отчёт для поддержки».
- «Подробнее»: группа `cnl` — «Сеть входа FiveM (Cfx.re)» (было два ряда «Вход в FiveM»), незнакомый `id` — с номером;
  «Вход через сервер COLDZ»: «готов, выключен» серым, «включится по «Играть»» при галочке.
- Не проверено вживую: настоящий отказ входа на этом ПК не вызвать; проверены разбор строк, сторож на файле, тексты.
- Если FiveM открылся, а вход на сервер за минуту так и не начался, лаунчер подскажет: в FiveM нажать F8 и ввести connect с адресом. Пустой список серверов в FiveM для входа не нужен.
- EN: If FiveM opened but joining the server has not started within a minute, the launcher tells you: press F8 in FiveM and type connect with the address. An empty server list in FiveM is not needed to join.
- ES: Si FiveM se abrió pero la entrada al servidor no empezó en un minuto, el launcher te lo dice: pulsa F8 en FiveM y escribe connect con la dirección. La lista de servidores vacía no hace falta para entrar.
- PT-BR: Se o FiveM abriu mas a entrada no servidor não começou em um minuto, o launcher avisa: aperte F8 no FiveM e digite connect com o endereço. A lista de servidores vazia não é necessária para entrar.
- Александр 11.12 (ЗАДАЧИ_b40 №35, скрин 09): «через лаунчер не заходит и интерфейс не грузит, входит из москвы с
  обходом». На скрине меню FiveM есть, пуст только список серверов: это список на 21 МБ через Cloudflare, его режут
  после 16 КБ (README 7б), для `fivem://connect/<адрес>` он не нужен. Но если вход не начался (ссылка потерялась,
  FiveM открыт руками, мешает своя программа игрока), игрок видит только «пустой» FiveM.
- `trapretry.rs`: тот же наблюдатель за журналом FiveM после «Играть» (0.9.3) видит меню (`CrBrowserMain/ Loaded
  nickname`) и начало входа (`OnConnectionProgress` / `OnConnectionError`). Меню есть 60 с (`IDLE_AFTER`), входа нет —
  один раз событие `fivem-idle`: строка `idle_join` в окне (×4 языка), окно поднимается, запись в журнал лаунчера.
  У нас вход начинается через 3–5 с после меню. Тесты `menu_and_join_lines`, `idle_menu_is_told_once_after_the_wait`,
  `a_join_keeps_it_quiet_even_after_its_lines_leave_the_tail`.
- Не проверено вживую: окно с подсказкой (нужен FiveM, который не начал вход).

## 0.9.4 (10.12.2026)

- Помощь со связью обходит больше: свежий список сетей (на 9 тыс. больше) и те же сайты, что в zapret у игроков: YouTube, Google, Twitch-расширения и другие.
- EN: Connection help now covers more: a fresh list of networks (9 thousand more) and the same sites players use in zapret: YouTube, Google, Twitch extensions and more.
- ES: La ayuda de conexión ahora cubre más: una lista nueva de redes (9 mil más) y los mismos sitios que usan los jugadores en zapret: YouTube, Google, extensiones de Twitch y otros.
- PT-BR: A ajuda de conexão agora cobre mais: uma lista nova de redes (9 mil a mais) e os mesmos sites que os jogadores usam no zapret: YouTube, Google, extensões da Twitch e outros.
- Александр 10.12: «сайты те же самые, что у Фокса, пусть у нас больше запретов было». Foxs (помогал с рецептом
  zapret 30.11) советует игрокам откат на 1.9.8b: Flowseal 2.0.0 (3.12) у них не работает. Лаунчер и так на 1.9.8b:
  бинарники его архива совпали с `BINS` байт в байт; отличались только списки.
- Сайты: 57 имён его `list-general`/`list-google` (кроме Cfx/FiveM, `FIVEM_EXCLUDE`, и вшитых `HOSTS`) — в
  `news.json` → `netfix.hosts` (10.12, без выпуска, `scripts/news-netfix-hosts-1012.py`).
- Сети: `src-tauri/lists/ipset-extra.txt` (9 459 сетей, из них 3 003 IPv6) — Flowseal main `.service/ipset-service.txt`
  на 10.12 и `ipset-all.txt` Foxs (29.07), без того, что уже есть в `ipset-all.txt.backup` 1.9.8b. `zapret::write_lists`
  дописывает их к `ipset-all.txt` при каждом включении помощи, без повторов (архив раскладывается один раз, поэтому
  не в `unpack`). Было 30 995 сетей, стало 40 454. Тесты `ipset_extra_is_clean_and_big`, `prepare_takes_only_a_matching_archive`.
- Не проверено вживую: обход YouTube/Google через нашу помощь на ПК из РФ.

## 0.9.3 (10.12.2026)

- Если FiveM вылетает при загрузке с ошибкой «Early-exit trap», лаунчер сам закрывает окно ошибки и заходит снова (до 3 раз подряд). Это сбой самого FiveM: со второй-третьей попытки обычно пускает.
- EN: If FiveM crashes while loading with "Early-exit trap", the launcher closes the error window and joins again by itself (up to 3 times in a row). It is a FiveM glitch: it usually gets in on the 2nd or 3rd try.
- ES: Si FiveM se cierra al cargar con «Early-exit trap», el lanzador cierra la ventana de error y vuelve a entrar solo (hasta 3 veces seguidas). Es un fallo de FiveM: suele entrar al 2.º o 3.er intento.
- PT-BR: Se o FiveM cair ao carregar com «Early-exit trap», o launcher fecha a janela de erro e entra de novo sozinho (até 3 vezes seguidas). É uma falha do FiveM: costuma entrar na 2ª ou 3ª tentativa.
- Боевой сервер 10.12: «Early-exit trap» с 5.12 растёт (5, 12, 15, 24, 15, 21 в день, ~22 игрока за неделю, журнал
  z_chat_leaves). Дампы трёх игроков и наш (локальный сервер, чистый Steam): главный поток игры прыгает на заглушку
  `0x1400010xx` в обычной инициализации (CVehicleMetadataMgr, CExtraContentWrapper), защита FiveM закрывает игру; тот
  же заход через минуту проходит. Гонка внутри FiveM, отчёт Cfx: E:/COLDZ-work/cfx_report_1012.
- `trapretry.rs`: после «Играть», запустившего FiveM (не при передаче ссылки в открытый), поток 15 мин читает хвост лога
  этого запуска (`FiveM.app\logs\CitizenFX_log_*.log`, новее запуска). «Early-exit trap» или `c0000005 at 0x140001000…
  0x140001fff` (обычные вылеты с другими адресами не трогаем) → ждём «Process crash captured» (до 10 с), закрываем все
  процессы FiveM, событие `fivem-trap`. Новый «Играть» останавливает прежнего сторожа. FiveM закрыт, игрок не ждал ловушки,
  60 с без процессов — сторож уходит.
- `ui/app.js onFivemTrap`: «Играть» снова через 3 с (`play({auto:true})`), до `MAX_AUTO` = 3 подряд с последнего
  нажатия игрока; потом, или если FiveM не закрылся (запущен от администратора), строка и окно лаунчера наверх.
  Тексты `trap_retry`, `trap_try`, `trap_gave_up`, `trap_close_failed` на 4 языках.
- Не проверено вживую: настоящую ловушку вызвать нельзя, у нас она редкая. Проверены разбор строк, выбор лога и
  сторож на файле (6 тестов), всё остальное — 211 тестов.

## 0.9.2 (8.12.2026)

- Если игра закрывается через пару минут после входа: в «Настройках» галочка «Всегда входить через сервер COLDZ». Помощь со связью теперь только для Discord и Telegram и больше не мешает входу FiveM.
- EN: If the game closes a couple of minutes after you sign in: tick «Always sign in through the COLDZ server» in «Settings». Connection help is now only for Discord and Telegram and no longer gets in the way of the FiveM sign-in.
- ES: Si el juego se cierra un par de minutos después de iniciar sesión: en «Ajustes» marca «Iniciar sesión siempre por el servidor COLDZ». La ayuda de conexión ahora es solo para Discord y Telegram y ya no estorba el inicio de sesión de FiveM.
- PT-BR: Se o jogo fecha alguns minutos depois do login: em «Configurações» marque «Sempre fazer login pelo servidor COLDZ». A ajuda de conexão agora é só para Discord e Telegram e não atrapalha mais o login do FiveM.
- Игрок из Москвы 7.12 (сеть пропускает только часть адресов): напрямую проверки входа проходят, а GTA без VPN закрывается
  через ~3 минуты. «Всегда входить через сервер COLDZ» (`nick.rs signin_always`, `lib.rs set_signin_always`, `ui/app.js
  setSigninAlways`): галочка сразу включает вход через сервер COLDZ (одно окно Windows), снятая сразу выключает; пока
  стоит, «Играть» включает его и при плане `go`. Ошибка «Играть» не останавливает.
- Вход через сервер COLDZ: релей 92.118.11.80:8443 (сеть игрового сервера) первым во вшитом списке и в `news.json`,
  39 имён Rockstar и Cfx.re вместо 23; запасной вход без внешнего TLS 92.118.11.80:8442 (`tunnel.rs Relay::Raw`,
  `sha256` пустой; только вшитый список: лаунчеры до 0.9.2 такую строку отбрасывают). Предел имён 64 (было 40).
- Помощь со связью (`zapret.rs FIVEM_EXCLUDE`): имена Cfx.re и Rockstar winws не трогает (`list-exclude.txt`): у игрока
  7.12 с ней вход Cfx.re ломался весь («tls, 0 байт»), без неё отвечал. «Играть» больше не включает её сам для FiveM
  (0.6.1-0.9.1 включал при планах via/noroute/cfx/via_bad); найдена своя программа того же рода (zapret, GoodbyeDPI,
  ByeDPI) — на «Играть» окно, которое называет её и предлагает выключить.

## 0.9.1 (7.12.2026)

- Кнопка «Сменить папку GTA» в «Настройках»: у кого две GTA 5, выбирает, какую запускает FiveM; бюджет текстур теперь ставится и видеокартам меньше 8 ГБ.
- EN: «Change GTA folder» button in «Settings»: with two copies of GTA 5, choose which one FiveM starts; the texture budget is now set for graphics cards under 8 GB too.
- ES: Botón «Cambiar carpeta de GTA» en «Ajustes»: con dos copias de GTA 5, eliges cuál inicia FiveM; el presupuesto de texturas ahora también se ajusta en tarjetas de menos de 8 GB.
- PT-BR: Botão «Trocar pasta do GTA» em «Configurações»: com duas cópias do GTA 5, escolha qual o FiveM inicia; o orçamento de texturas agora também é ajustado em placas com menos de 8 GB.
- Папка GTA 5 (Александр 7.12): «Настройки» → «GTA 5» показывает папку FiveM (`CitizenFX.ini` `IVPath`), меняет её по
  выбору игрока (окно Windows с `GTA5.exe` или одна из найденных копий), в мастере первого запуска тоже. Только при
  закрытом FiveM, только эта строка, прежний файл в `CitizenFX.ini.coldz-bak`; GTA 5 Enhanced не принимается. README 7ы,
  `gamebuild.rs`, `lib.rs gta_folder`, `set_gta_folder`; исключение записано в `docs/ПРАВИЛА.md`.
- Бюджет текстур «Авто» (Александр 7.12: «надо трогать меньше 8»): меньше 8 ГБ видеопамяти — уровень, который влезает в
  70 % памяти (6 ГБ → 25 %, 7 ГБ → 40 %); 4 ГБ и меньше по-прежнему не трогает. README 7п.
- Папку GTA 5 у FiveM лаунчер теперь читает и из файла UTF-16, и в кодировке Windows (отчёт для поддержки, мастер).

## 0.9.0 (7.12.2026)

- Лаунчер больше не закрывается сам сразу после открытия; мастер первого запуска для новичков; под «Играть» очередь и кто из клана в игре; строка от сервера под его состоянием.
- EN: The launcher no longer closes by itself right after opening; a first-run setup for newcomers; under «Play» the queue and who of your clan is playing; a line from the server under its status.
- ES: El lanzador ya no se cierra solo justo después de abrirse; asistente de primer inicio para los nuevos; bajo «Jugar» la cola y quién de tu clan está jugando; una línea del servidor bajo su estado.
- PT-BR: O launcher não fecha mais sozinho logo depois de abrir; assistente do primeiro início para novatos; abaixo de «Jogar» a fila e quem do seu clã está jogando; uma linha do servidor abaixo do status.
- Античит лаунчера: пока идёт игра, лаунчер раз в минуту проверяет компьютер на программы для читов по списку сервера COLDZ и сообщает серверу только найденное.
- EN: Launcher anticheat: while you play, the launcher checks the PC for cheat programs once a minute using the COLDZ server's list and tells the server only what it finds.
- ES: Anticheat del lanzador: mientras juegas, el lanzador revisa el PC una vez por minuto en busca de programas de trampas con la lista del servidor COLDZ y solo informa al servidor de lo encontrado.
- PT-BR: Anticheat do launcher: enquanto você joga, o launcher verifica o PC uma vez por minuto em busca de programas de trapaça pela lista do servidor COLDZ e informa ao servidor só o que encontrar.
- Античит (ветка `feat/launcher-anticheat` 2.12, Александр 1.12) перенесён в окно 0.8 руками: `anticheat.rs`,
  `anticheat/list.json`, `keep_open` у «Играть», сеанс после ника, `launched_keep`, `ac_note`. README 7т.
- Сервер узнаёт, что лаунчер твой, и когда ты играешь через запасной сервер.
- EN: The server can tell the launcher is yours even when you play through a backup server.
- ES: El servidor reconoce que el lanzador es tuyo incluso cuando juegas a través de un servidor de respaldo.
- PT-BR: O servidor reconhece que o launcher é seu mesmo quando você joga por um servidor reserva.
- Код сеанса для привязки не по IP: `localcode.rs` (127.0.0.1:41730-41732, `/coldz/session`), `code` в ответах
  античита. README 7у. «Требовать лаунчер» подготовлен, не включён.
- Когда сервер полон, под «Играть» видно место в очереди и примерное ожидание; у подписчиков очередь без ожидания.
- EN: When the server is full, «Play» shows your place in the queue and the rough wait; subscribers queue without waiting.
- ES: Cuando el servidor está lleno, bajo «Jugar» se ve tu lugar en la cola y la espera aproximada; los suscriptores no esperan.
- PT-BR: Quando o servidor está cheio, abaixo de «Jogar» aparece seu lugar na fila e a espera aproximada; assinantes não esperam.
- Под «Играть» видно, кто из твоего клана сейчас в игре.
- EN: Under «Play» you see who of your clan is playing now.
- ES: Bajo «Jugar» ves quién de tu clan está jugando ahora.
- PT-BR: Abaixo de «Jogar» você vê quem do seu clã está jogando agora.
- Под состоянием сервера появляется строка от сервера: техработы, перезапуск.
- EN: A line from the server under its status: maintenance, restart.
- ES: Una línea del servidor bajo su estado: mantenimiento, reinicio.
- PT-BR: Uma linha do servidor abaixo do status: manutenção, reinício.
- Лаунчер сообщает серверу статистику запусков без ника и имени компьютера (описано в «Настройках»).
- EN: The launcher sends the server launch statistics without your nick or PC name (described in Settings).
- ES: El lanzador envía al servidor estadísticas de inicio sin tu apodo ni el nombre del PC (descrito en Ajustes).
- PT-BR: O launcher envia ao servidor estatísticas de início sem seu apelido nem o nome do PC (descrito em Configurações).
- `launchapi.rs` (`launch_report`, `play_lines`), `ServerInfo.notice`; README 7ф, 7х, 7ч.
- Мастер первого запуска: проверит GTA 5, FiveM и связь и приведёт к «Играть»; открыть снова можно из «Настроек».
- EN: First-run setup: checks GTA 5, FiveM and the connection and takes you to «Play»; reopen it from Settings.
- ES: Asistente de primer inicio: revisa GTA 5, FiveM y la conexión y te lleva a «Jugar»; se puede abrir de nuevo desde Ajustes.
- PT-BR: Assistente do primeiro início: verifica GTA 5, FiveM e a conexão e leva a «Jogar»; dá para abrir de novo em Configurações.
- Мастер: `wizard_info`, `wizard_done`, `wizardDone` в settings.json; README 7ш.
- В 0.9.0 входит и 0.8.2 (не выходила): нет строки «FiveM недавно вылетал».
- Лаунчер больше не закрывается сам, когда его журнал вырастает за 256 КБ, и не падает на редких буквах в отчёте для поддержки.
- EN: The launcher no longer closes by itself when its log grows over 256 KB, and no longer crashes on rare letters in the support report.
- ES: El lanzador ya no se cierra solo cuando su registro supera 256 KB, ni falla con letras raras en el informe para soporte.
- PT-BR: O launcher não fecha mais sozinho quando o registro passa de 256 KB, nem falha com letras raras no relatório para o suporte.
- Исправления 20.11 из ветки `feat/launcher-0-5-6-crashreport` (0.5.5 и 0.5.6 не вышли, ветка не слита, в 0.5.7-0.8.1
  их нет): `fivem.rs newer_half` (обрезка журнала по границе буквы: разрез внутри русской буквы давал панику, с
  `panic = "abort"` лаунчер закрывался на каждой строке журнала), `support.rs same_layout` («ẞ», «İ»). Нашлось при
  разборе запуска 0.5.x (README 7щ).

## 0.8.2 (не выпущено, входит в 0.9.0)

- Под «Играть» больше нет строки «FiveM недавно вылетал. Если это повторится, соберите отчёт для поддержки». Отчёт для поддержки по-прежнему в настройках.
- EN: The line "FiveM crashed recently. If it happens again, make a report for support" under "Play" is gone. The support report is still in the settings.
- ES: Ya no aparece bajo «Jugar» la línea «FiveM se cerró hace poco. Si vuelve a pasar, crea un informe para soporte». El informe para soporte sigue en los ajustes.
- PT-BR: A linha «O FiveM fechou com erro há pouco. Se acontecer de novo, crie um relatório para o suporte» abaixo de «Jogar» foi removida. O relatório para o suporte continua nas configurações.
- Александр 7.12: «это мы полностью убираем». `support.rs hint`: вылет без видимой причины → `None` (ключ `crash` убран,
  `hint_crash` из `i18n.js` на 4 языках). Подсказки с причиной (`fixup`, `low_disk`, `two_gta`, `onedrive`, `slow_disk`)
  остались. README 7д.

## 0.8.1 (5.12.2026)

- У каждой новости своя картинка, как в макете; длинную новость «Подробнее» открывает целиком. Правила с меткой наказания (бан, мут) и все 8 правил сервера.
- EN: Every news item has a picture again, and "Read more" opens a long one in full. Rules show their punishment (ban, mute), all 8 server rules.
- ES: Cada noticia vuelve a tener imagen, y «Leer más» abre una larga entera. Las reglas muestran su castigo (ban, mute), las 8 reglas del servidor.
- PT-BR: Cada notícia volta a ter imagem, e «Ler mais» abre uma longa inteira. As regras mostram a punição (ban, mute), as 8 regras do servidor.
- `ui/app.js`: `newsPic()` (своя `image` https, наша по `img` из `ui/img`, иначе по кругу `NEWS_PICS`) и для карточек вкладки
  «Новости», и для главной новости; `renderRules` показывает `pen`/`sev` (`.rules__pen`). `news.json`: 8 правил с `pen`/`sev`
  (тексты экрана загрузки сервера), 0.8.0 их показывает без меток.

## 0.8.0 (5.12.2026)

- Новый вид лаунчера: вкладки «Помощь» и «Поддержка», погода и ближайшее событие сервера, главная новость справа. В настройках графика при входе («Картошка», «Средне», «Хорошо» или «Не трогать») и бюджет текстур, проверка компьютера и «Починить текстуры».
- EN: A new look for the launcher: "Help" and "Support" tabs, the server's weather and next event, the main news on the right. In the settings: graphics on join ("Potato", "Medium", "Good" or "Don't change") and the texture budget, a PC check and "Fix textures".
- ES: Un nuevo aspecto del lanzador: pestañas «Ayuda» y «Apoyo», el clima del servidor y el próximo evento, la noticia principal a la derecha. En los ajustes: gráficos al entrar («Patata», «Medio», «Bueno» o «No tocar») y el presupuesto de texturas, revisar el PC y «Arreglar texturas».
- PT-BR: Um novo visual do launcher: abas «Ajuda» e «Apoio», o clima do servidor e o próximo evento, a notícia principal à direita. Nas configurações: gráficos ao entrar («Batata», «Médio», «Bom» ou «Não mexer») e o orçamento de texturas, verificar o PC e «Consertar texturas».
- Вид «вариант 10, правка 5» (макет Александра 05.12, README 7с): вкладки 01–05, плоская «Играть», ник в одну строку,
  строка статуса с погодой, полоса FiveM с картинкой лагеря, шесть плиток, главная новость (первые 5 из `news.json`),
  соцсети с подписями. «Графика и FPS» стала группой окна «Настройки и помощь» (две колонки). Вкладка «Поддержка»
  (`ui/support.js`) без цен, каждая плитка открывает `support.html#…` на сайте из `launcher.config.json`. Плитка связи
  называется «Обход блокировок» (5.12, прямое слово Александра, docs/ПРАВИЛА.md). Шрифты и картинки макета в
  `ui/fonts`, `ui/img` (около 1,4 МБ), `ui/assets/bg.jpg` убран.
- Погода и событие сервера: `server_info()` читает `/info.json` вместе с `/z_menu/online`, `parse_info_world`
  (`coldz_temp`, `coldz_hour`, `coldz_clock`, `coldz_night`, `coldz_weather`, `coldz_event`, `coldz_event_at`); новые
  поля `ServerInfo`: `temp`, `hour`, `clock`, `night`, `weather`, `event`, `eventIn`. «Через N мин» от `now` сервера,
  прошедшее событие не показывается, старый сервер без vars: ячейки нет. Подписи по ключу на 4 языках.
- Зачем: Александр 04.12: «текстур баджет и настройки мб заранее можно будет выставлять с какими входить потейто не
  потейто». Подробно: README 7р.
- `gfx.rs`: перед запуском (FiveM не запущен) пресет пишется в `%APPDATA%\CitizenFX\gta5_settings.xml` (его FiveM даёт
  игре: `fxd:/gta5_settings.xml`): только поля качества в `<graphics>`, только текст значений, остальной файл байт в байт;
  ваши значения до первой правки в `gta5_settings.xml.coldz-orig`, «Вернуть мои настройки» возвращает только их. По
  умолчанию «Не трогать». Выключатель без выпуска `news.json → "gfx": { "preset": false }`.
- `texbudget.rs`: режимы «Авто» (как 0.7.6, видеопамять карты, на которой идёт игра), «Вручную» (ровно уровень, вверх и
  вниз, с подсказкой потолка для карты), «Не трогать»; видеопамять «как на коробке» (32 ГБ, а не 31).
- `pccheck.rs` (проверка компьютера, только читает), `texfix.rs` (кэш серверов FiveM: `server-cache`,
  `server-cache-priv`; размер до очистки, только при закрытом FiveM), `sandbox.rs` (`COLDZ_SANDBOX`: проверка без
  изменений в Windows). В отчёте для поддержки строки про графику и компьютер.
- Тесты: `gfx::tests`, `pccheck::tests`, `texfix::tests`, `sandbox::tests`, `texbudget::tests::manual_level`,
  `budget_and_safe_levels`, `gfx_switches`, `gfx_in_the_window` (графика теперь группа настроек), `every_invoke_is_registered`,
  `world_from_the_server` (166 тестов, 7 ручных).

## 0.7.6

- Перед запуском лаунчер поднимает в FiveM «Extended Texture Budget» под вашу видеокарту (12 ГБ видеопамяти и больше: до максимума, 8 ГБ: до середины), чтобы текстуры реже пропадали и мылились. Ниже он его не опускает никогда, выключается в настройках лаунчера.
- EN: Before launch, the launcher raises FiveM's "Extended Texture Budget" for your graphics card (12 GB of video memory or more: to the maximum, 8 GB: to the middle), so textures disappear and blur less often. It never lowers it, and you can turn this off in the launcher settings.
- ES: Antes de iniciar, el lanzador sube el «Extended Texture Budget» de FiveM según tu tarjeta gráfica (12 GB de memoria de vídeo o más: al máximo, 8 GB: a la mitad), para que las texturas desaparezcan y se vean borrosas menos. Nunca lo baja y puedes desactivarlo en los ajustes del lanzador.
- PT-BR: Antes de abrir, o launcher aumenta o «Extended Texture Budget» do FiveM conforme a sua placa de vídeo (12 GB de memória de vídeo ou mais: ao máximo, 8 GB: à metade), para as texturas sumirem e borrarem menos. Ele nunca diminui, e dá para desligar nas configurações do launcher.
- Зачем: Александр 05.12: «вшить текстур бюджет на максималку в лаунчер». Игроки 04.12: текстуры пропадают и мылятся
  (RTX 3060 12 ГБ). Бюджет текстур FiveM от видеокарты не зависит: 3000 МиБ × (1 + ползунок/12), у ползунка 0 это 2,93 ГиБ
  на всех картах, у 10 — 5,37 ГиБ, у 20 (максимум) — 7,81 ГиБ.
- `texbudget.rs`: видеопамять самой большой видеокарты (DXGI, программные адаптеры мимо); от 11,5 ГиБ (карта 12 ГБ) ступень
  20, от 7,5 ГиБ (8 ГБ) ступень 10, меньше — файл не трогаем. `%APPDATA%\CitizenFX\fivem.cfg`, строка
  `seta "vid_budgetScale" "N"` (так её пишет сам FiveM): только поднимаем, копия `fivem.cfg.coldz-bak` перед правкой, запись
  через `fivem.cfg.coldz-tmp` и переименование, остальные байты как были. Нет файла — не создаём; только для чтения или UTF-16 —
  не трогаем. Только когда FiveM не запущен (`Decision::Launch`), рядом с записью сборки игры (README 7м). Подробно — README 7п.
- Галочка «Бюджет текстур FiveM под видеокарту» в «Настройках» (по умолчанию включена, `settings.json → texBudgetOff`);
  выключатель без выпуска `news.json → "texBudget": { "preset": false }`. Под «Играть» строка `launched_budget`, в
  `fivem-search.log` запись ««Играть»: бюджет текстур FiveM (fivem.cfg)».
- В выпуске и короткие строки настроек (ветка `ui/prefs-short-0312`, 03.12, раньше не выходила).
- Тесты: `texbudget::tests` (ступени, чтение как у FiveM, только эта строка, нет строки, файл на диске, журнал, видеопамять
  этого ПК), `tex_budget_switches`, `tex_budget_in_the_window`; ручной `copy_of_a_real_file` (`--ignored`, только копия).

## 0.7.5

- Перед каждым включением помощи со связью лаунчер показывает окно: пока он открыт, FiveM, Discord и Telegram работают через помощь COLDZ, свои VPN и похожие программы не нужны. Если такие запущены, в окне видно, что выключится.
- EN: Before connection help turns on, the launcher now always shows a window: while it is open, FiveM, Discord and Telegram work through the COLDZ help, no need for your own VPN or similar programs. If any are running, the window shows what will be turned off.
- ES: Antes de activar la ayuda de conexión, el lanzador siempre muestra una ventana: mientras esté abierto, FiveM, Discord y Telegram funcionan con la ayuda de COLDZ, no hacen falta tu VPN ni programas parecidos. Si hay alguno abierto, la ventana muestra qué se apagará.
- PT-BR: Antes de ligar a ajuda de conexão, o launcher sempre mostra uma janela: enquanto ele estiver aberto, FiveM, Discord e Telegram funcionam pela ajuda da COLDZ, não precisa da sua VPN nem de programas parecidos. Se algum estiver rodando, a janela mostra o que vai ser desligado.
- Зачем: Александр 01.12: «окошко … перед запуском что ваш дискорд будет работать … чтобы человек не пытался свою запретку
  запустить … чтобы каждый раз напоминало»; «добавить бы телегу».
- `app.js runNetfix`: окно перед каждым включением, и когда выгружать нечего (`conflicts_none`, кнопка «Включить помощь»);
  «Больше не спрашивать» убрано; «Не сейчас» — до следующего запуска лаунчера или галочки в «Настройках».
- `zapret.rs`: домены Telegram из `list-general.txt` в `hosts.txt`, сети Telegram (`TELEGRAM_NETS`, официальный
  `core.telegram.org/resources/cidr.txt`) дописываются к `ipset-all.txt`.


- «Играть» больше не показывает окно «Выберите приложение» для ссылки fivem и не роняет FiveM с ошибкой «launched directly from the shell»: FiveM запускает сама Windows.
- EN: Play no longer shows the "Choose an app" window for the fivem link and no longer crashes FiveM with "launched directly from the shell": Windows itself starts FiveM.
- ES: Jugar ya no muestra la ventana «Elige una aplicación» para el enlace fivem ni tumba FiveM con «launched directly from the shell»: Windows inicia FiveM.
- PT-BR: Jogar não mostra mais a janela «Escolha um aplicativo» para o link fivem nem derruba o FiveM com «launched directly from the shell»: o próprio Windows inicia o FiveM.
- Зачем: игрок 01.12: на «Играть» Windows спросила «DISTRICT 9 RP или FiveM?» (установщик District 9 зарегистрировал
  свой клиент на `fivem://`), выбрал FiveM — дамп `adhesive.dll+DB64BF` «This application should be launched directly from
  the shell or a web browser»: FiveM запустило окно выбора (OpenWith.exe), а не оболочка.
- `shellrun.rs`: explorer рабочего стола сам выполняет `FiveM.exe "fivem://connect/…"` (`IShellWindows::FindWindowSW` →
  `IShellDispatch2::ShellExecute`, как обработчик ссылки). Родитель FiveM — оболочка, окна выбора нет, чужая регистрация
  ссылки не мешает; работает и у лаунчера, запущенного от имени администратора. Не вышло — как раньше, ссылка explorer.exe.
- Тест `shell_is_the_parent` (ручной, `--ignored`): на этом ПК родитель запущенного так процесса — explorer.exe.


- Помощь со связью теперь включается сразу при запуске лаунчера и работает и для Discord. Если у вас запущен VPN или похожая программа, лаунчер сначала покажет, что выключит, и вернёт их службы, когда вы его закроете.
- EN: Connection help now turns on right when the launcher starts and works for Discord too. If a VPN or a similar program is running, the launcher first shows what it will turn off and starts their services again when you close it.
- ES: La ayuda de conexión ahora se activa al abrir el lanzador y funciona también para Discord. Si tienes una VPN o un programa parecido, el lanzador primero muestra qué apagará y arranca sus servicios de nuevo al cerrarlo.
- PT-BR: A ajuda de conexão agora liga assim que o launcher abre e funciona também para o Discord. Se uma VPN ou programa parecido estiver rodando, o launcher primeiro mostra o que vai desligar e liga os serviços deles de novo quando você o fecha.
- Зачем: Александр 01.12: «при запуске лаунчера надо чтобы он выгружал все впны и выгружал другие запреты и загружал наш запрет
  и надо сделать предупреждение что будут выгружены такие то такие то штуки … дискорд».
- `conflicts.rs`: вшитый список VPN и программ обхода (процессы и службы). Окно «Включить помощь со связью» перечисляет найденное,
  «Выключить и продолжить» / «Не сейчас», галочка «Больше не спрашивать». Повышенная копия с `--stop-others` сама находит их
  заново по тому же списку, останавливает службы, закрывает процессы, после выключения помощи запускает службы обратно.
- `zapret.rs`: части «general (ALT)» для Discord (голос UDP 19294-19344, 50000-50100, медиа на 2053/2083/2087/2096/8443),
  домены Discord из `list-general.txt`, файл `quic_initial_dbankcloud_ru.bin`.
- Старт лаунчера: помощь включена в «Настройках» (или включилась сама и помогла) — включается через 2,5 с после запуска.
- Слово VPN и названия найденных программ — только в этом окне (слово Александра 01.12), тест `no_questions_in_the_window`.

## 0.7.2

- Кнопка Discord ведёт на постоянную ссылку discord.gg/coldzvip.
- EN: The Discord button opens the permanent link discord.gg/coldzvip.
- ES: El botón de Discord abre el enlace permanente discord.gg/coldzvip.
- PT-BR: O botão do Discord abre o link permanente discord.gg/coldzvip.
- Зачем: Александр 01.12 купил постоянную ссылку Discord (раньше FUMCMhdNH7 / wuR2Fpdbju). Только ссылка в
  `launcher.config.json` (вшита в программу) и превью `ui/app.js`; логика не тронута.

## 0.7.1

(0.7.0 не выпускалась: тег v0.7.0 остался без выпуска, до правки ника.)

- Новый вид лаунчера, как у афиши ALPHA 6.0: зимняя сцена у костра, чёрный и красный. Внизу кнопки Discord, Telegram, ВКонтакте и сайта coldz.vip.
- EN: A new look, like the ALPHA 6.0 poster: the winter scene by the fire, black and red. At the bottom: Discord, Telegram, VK and the coldz.vip site.
- ES: Un aspecto nuevo, como el cartel de ALPHA 6.0: la escena de invierno junto a la hoguera, negro y rojo. Abajo: Discord, Telegram, VK y la web coldz.vip.
- PT-BR: Um visual novo, como o cartaz da ALPHA 6.0: a cena de inverno junto à fogueira, preto e vermelho. Embaixo: Discord, Telegram, VK e o site coldz.vip.
- Зачем: Александр 30.11 оформил соцсети в стиле афиши 6.0 (E:/discord_profile) и хотел тот же стиль в лаунчере. Синий
  (#1a2133) он отверг («дешёвый»): чёрный дымный, как на экране загрузки, а сцена с баннера в своих цветах в противовес.
- Только вид, логика не тронута. `ui/assets/bg.jpg` — чистый кадр афиши (clean_A, 1920×1080). Логотип как в
  `banner60/scripts/title.py`: Bahnschrift 300, разрядка, красное свечение, капли с шариком с O и D; красная черта и строка
  «Базы и кланы • Зомби • Холод • Техника» (`i18n tagline`, 4 языка). Колонка «Играть» прокручивается, если всё сразу не влезает
  (раньше логотип обрезался сверху).
- Ссылки: Telegram t.me/coldz_gta5 включён, Discord и Telegram первыми, кнопка сайта такой же кружок с глобусом
  (значок `site`). На окне уже 1080 значки меньше.
- Предпросмотр в браузере: `?still=1` (анимации в конце, для кадров), `?lang=ru|en|es|pt-BR`.

## 0.6.1

- Если FiveM не входит у вашего провайдера, «Играть» сама включает помощь со связью: Windows один раз спросит разрешение. Помогло, и лаунчер это запомнит.
- EN: If FiveM does not sign in through your provider, Play turns on the connection help by itself: Windows asks for permission once. If it helps, the launcher remembers it.
- ES: Si FiveM no inicia sesión con tu proveedor, Jugar activa sola la ayuda de conexión: Windows pide permiso una vez. Si ayuda, el lanzador lo recuerda.
- PT-BR: Se o FiveM não faz login no seu provedor, Jogar liga sozinho a ajuda de conexão: o Windows pede permissão uma vez. Se ajudar, o launcher lembra.
- Зачем: Александр 01.12 после разбора District 9 («вот это сделаем»): галочку в «Настройках» находят не все.
- `app.js play`: проверка дала план `via`, `noroute`, `cfx` или `via_bad`, помощь не работает, FiveM не открыт: сначала
  `netfix_start` (один раз за запуск лаунчера), потом проверка заново. Прошла (`go`): галочка ставится сама, дальше помощь
  включается до проверки. План стал другим (Cfx.re отвечает, вход ещё нет): помощь остаётся, дальше вход через сервер COLDZ.
  Тот же план: помощь выключается, всё идёт как в 0.6.0. Отказ на запросе: строка под кнопкой, «Играть» продолжает.
- Тест `netfix_and_reset_in_the_window`: порядок «помощь, проверка заново, карточка, вход через сервер COLDZ».

## 0.6.0

- В «Настройках» две новые вещи: «Помощь со связью с FiveM», если FiveM не входит у вашего провайдера, и «Удалить FiveM», если FiveM запомнил чужую GTA или сломался.
- EN: Two new things in Settings: "FiveM connection help" if FiveM does not sign in through your provider, and "Remove FiveM" if FiveM remembers someone else's GTA or is broken.
- ES: Dos novedades en Ajustes: «Ayuda de conexión con FiveM» si FiveM no inicia sesión con tu proveedor, y «Eliminar FiveM» si FiveM recuerda el GTA de otra persona o está roto.
- PT-BR: Duas novidades em Configurações: «Ajuda de conexão com o FiveM» se o FiveM não faz login no seu provedor, e «Remover o FiveM» se o FiveM lembra o GTA de outra pessoa ou está quebrado.
- Зачем: 30.11 игроки прислали Александру рецепт, с которым FiveM входит без VPN (zapret-discord-youtube 1.9.8b, «general
  (ALT)», Game Filter TCP, домены Cfx.re), и батник полной очистки FiveM. Подробно README 7о.
- `zapret.rs`: архив качается только с официального выпуска и по вшитому SHA-256, у каждого из 8 бинарников свой хеш; в
  установщике ничего нового. winws запускает повышенная копия лаунчера (`--coldz-net`, один запрос Windows) из
  `C:\Program Files\COLDZ\net-1.9.8b`, в задании «убить вместе со мной», и снимает его, когда лаунчер закрыт. IP сервера
  COLDZ, запасных серверов и релеев — в исключениях. Свой winws у игрока — второй не запускаем.
- `reset.rs`: то же, что батник игрока: папки FiveM и CitizenFX, ключи HKCU, ярлыки; лицензия игры
  (`DigitalEntitlements`) по галочке. FiveM не закрылся — ничего не удаляется.
- Тесты: `zapret::tests`, `reset::tests`, `netfix_and_reset_in_the_window`.

## 0.5.10

- «Играть» больше не запускает FiveM так, как игра не разрешает: если ссылку fivem:// забрал лаунчер другого проекта, лаунчер скажет об этом и подскажет адрес, а не уронит игру.
- EN: Play no longer starts FiveM in a way the game refuses: if another project's launcher took over the fivem:// link, the launcher says so and shows the address instead of crashing the game.
- ES: Jugar ya no inicia FiveM de una forma que el juego rechaza: si el launcher de otro proyecto se quedó con el enlace fivem://, el launcher lo dice y muestra la dirección en vez de tumbar el juego.
- PT-BR: Jogar já não inicia o FiveM de um jeito que o jogo recusa: se o launcher de outro projeto ficou com o link fivem://, o launcher avisa e mostra o endereço em vez de derrubar o jogo.
- Зачем: крашдамп игрока 25.11 (`adhesive.dll+DC52AF`, окно «This application should be launched directly from the shell
  or a web browser»). У «Играть» был запасной путь `FiveM.exe "<ссылка>"`, когда обработчик `fivem://` чужой и починить
  его не вышло. Игра так не стартует: падает и оставляет открытой сессию Cfx, из-за чего следующий вход даёт
  «Your account is already being used». В правилах это и было записано («FiveM.exe с параметрами нельзя»), но запасной
  путь остался с ранних версий.
- `lib.rs play`: путь один — отдать ссылку `explorer.exe`. Не вышло: строка в `fivem-search.log` (свой обработчик или
  чужой) и ошибка `link_blocked` окну. Окно показывает, что делать: запустить FiveM самому и войти `connect <адрес>`
  (или «Скопировать адрес»). Тексты на 4 языках, без длинных тире.

## 0.5.9

- «Играть» теперь проверяет, что открывает настоящий FiveM: клиент другого проекта под именем FiveM.exe больше не уведёт вас на чужой сервер.
- EN: Play now checks that it opens the real FiveM: another project's client named FiveM.exe can no longer take you to someone else's server.
- ES: Jugar ahora comprueba que abre el FiveM real: el cliente de otro proyecto llamado FiveM.exe ya no puede llevarte a un servidor ajeno.
- PT-BR: Jogar agora verifica se abre o FiveM real: o cliente de outro projeto chamado FiveM.exe já não pode levá-lo a um servidor alheio.
- Зачем: 0.5.8 сверял обработчик `fivem://` с найденным FiveM.exe (`same_exe`), но поиск начинается с той же записи в реестре.
  Если клиент другого проекта тоже зовётся FiveM.exe, находка и обработчик совпадают — и проверка молчит. Имя файла ничего
  не доказывает, поэтому теперь спрашиваем сам файл.
- `fivem.rs trust_of`: у найденного FiveM.exe читаем сведения о версии (`CompanyName` = Cfx.re, `OriginalFilename` =
  CitizenMP.exe — внутреннее имя FiveM) и проверяем подпись Authenticode (настоящий клиент подписан Rockstar Games через
  DigiCert). Вместе этого достаточно: сведения о версии подделать можно, но изменённый клиент не сохранит подпись Rockstar.
  Субъект сертификата не читаем — ради этого не стоит тянуть весь CryptQueryObject.
- `fivem.rs search`: подлинный клиент выигрывает сразу, как только найден. Подлинного нет — работает прежний порядок
  источников, но похожий на FiveM предпочитается чужому клиенту, и причина идёт в `fivem-search.log`. Жёсткого отказа нет
  намеренно: на старой Windows без свежих корней подпись честного игрока может не провериться, и это не повод не пустить его
  в игру. Выбор игрока вручную главнее любой проверки.
- Подпись проверяется без сети (`WTD_REVOKE_NONE`, `WTD_CACHE_ONLY_URL_RETRIEVAL`): игрок у провайдера, который режет
  зарубежные сервисы, не должен ждать запроса к списку отзыва — ровно для таких игроков лаунчер и нужен.
- Тесты (`fivem.rs`, через `Sources`): подлинный бьёт чужого, найденного первым; без подлинного похожий бьёт чужого; один
  чужой всё равно запускается; ручной выбор не переопределяется; на машине с установленным FiveM настоящий клиент
  распознаётся как подлинный.

## 0.5.8

- Новости и новые версии лаунчер теперь проверяет сам, даже если он свёрнут в трей. «Играть» открывает именно ваш FiveM, а не клиент другого проекта.
- EN: The launcher now checks news and new versions by itself, even when it is hidden in the tray. Play opens your own FiveM, not another project's client.
- ES: El lanzador ahora comprueba las noticias y las versiones nuevas por sí solo, aunque esté en la bandeja. Jugar abre tu propio FiveM, no el cliente de otro proyecto.
- PT-BR: O launcher agora verifica as notícias e as versões novas sozinho, mesmo na bandeja. Jogar abre o seu próprio FiveM, não o cliente de outro projeto.
- Подробнее: `ui/app.js refreshFeed`: новости раз в 30 минут и при открытии окна (если старше 10 минут), обновление раз в 3 часа и при
  открытии окна (если старше 30 минут). До 0.5.8 спрашивали только при запуске, и в трее новая версия не появлялась.
- `fivem.rs ensure_link_handler`: обработчик fivem:// доверяем, только если он ведёт на найденный FiveM.exe (`same_exe`); чужой
  переписываем на наш для текущего пользователя, строка в `fivem-search.log` (24.11: игроков уводило на другой сервер).

## 0.5.7

- «Играть» теперь всё решает сама: если вход в FiveM у провайдера не отвечает, лаунчер без вопросов подключает через сервер COLDZ. Windows спросит разрешение один раз: нажмите «Да».
- EN: Play now decides everything by itself: if the FiveM sign-in does not answer at your provider, the launcher connects through the COLDZ server without any questions. Windows asks for permission once: press "Yes".
- ES: Jugar ahora lo decide todo solo: si el inicio de sesión de FiveM no responde con tu proveedor, el lanzador conecta por el servidor COLDZ sin preguntas. Windows pide permiso una vez: pulsa «Sí».
- PT-BR: Jogar agora decide tudo sozinho: se o login do FiveM não responde no seu provedor, o launcher conecta pelo servidor COLDZ sem perguntas. O Windows pede permissão uma vez: clique em «Sim».
- Подробнее: план «Играть» считает проверка связи (`netcheck.rs plan`, README 7б): вход через сервер COLDZ включается сам, ход
  по шагам под кнопкой; отказ и ошибки — карточка с одним текстом, «Попробовать ещё раз» и «Играть без этого». Карточка
  «Связь с серверами»: одна главная кнопка и «Закрыть», список под «Подробнее». Имена: «Вход через сервер COLDZ», «запасной
  сервер COLDZ», «Вход в FiveM»; слова «маршрут», «релей», Rockstar из текстов окна убраны.
- Одно разрешение Windows вместо двух: повышенная копия ждёт закрытия лаунчера и сама убирает строки из hosts, и при
  закрытии, и при сбое, и при выключении Windows (`hosts.rs guard`, README 7г). Файл hosts меняется побайтно.
- VPN или прокси на ПК: если адреса в разных странах отвечают за 3 мс и быстрее, проверке лаунчер не верит и просит
  выключить (`proxyCheck`, README 7б), пометка в `net-check.log`.
- Через сервер COLDZ идут все группы адресов (вход и службы FiveM), а не только упавшая; группа считается упавшей, если не
  прошёл любой её адрес, обрыв большого ответа на 16 КБ тоже (Александр 23.11, README 7г).
- Пересылка входа: долгие тихие соединения не теряются на роутерах, ответ после конца отправки доходит целиком, длинный
  хендшейк принимается, при молчании релея берётся следующий (`tunnel.rs`, README 7г).

## 0.5.4

- Перед «Играть» лаунчер ставит FiveM сборку игры сервера и сам докачивает файлы игры для сервера (с продолжением после обрыва): они больше не качаются внутри игры.
- EN: Before Play the launcher sets FiveM to the server's game build and downloads the game files for the server itself (resuming after a break): they are no longer downloaded inside the game.
- ES: Antes de Jugar, el lanzador pone en FiveM la versión del juego del servidor y descarga él mismo los archivos del juego para el servidor (continúa tras un corte): ya no se descargan dentro del juego.
- PT-BR: Antes de Jogar, o launcher define no FiveM a versão do jogo do servidor e baixa ele mesmo os arquivos do jogo para o servidor (continua após uma queda): eles não são mais baixados dentro do jogo.
- Подробнее: `vars` из `/info.json` выбранного маршрута (`sv_enforceGameBuild`, `sv_defaultGameBuild`, `sv_pureLevel`,
  `sv_poolSizesIncrease`) → `SavedBuildNumber`, `DefaultBuild`, `PureLevel`, `PoolSizesIncrease` в
  `FiveM.app\CitizenFX.ini`, только если FiveM не запущен и строки отличаются; остальные строки (`IVPath`) и кодировка не
  меняются; ошибки только в `fivem-search.log`. Если файл записан, под «Играть» строка: нажать «Continue» в окне
  обновления данных FiveM и дождаться загрузки (README 7м).
- Файл игры для сервера: `override+update+update.rpf_abf3a580…` (1 423 288 320 байт, `update.rpf` сборки 3258 из
  таблицы FiveM `GameCache.cpp`, адрес CDN Cfx.re) в `FiveM.app\data\game-storage`, если сборка сервера младше exe и
  файла нет; часть `.coldz-part` продолжается по `Range`, SHA-1 перед переименованием, прогресс и «Отменить» под
  «Играть», «Играть без докачки» (README 7н). Таблица: `launcher.config.json → gameStorage`, `news.json` главнее.

## 0.5.3

- Убран график онлайна; кнопки Instagram и TikTok по языку; новости ALPHA 5.2.
- EN: Online graph removed; Instagram and TikTok buttons follow the window language; ALPHA 5.2 news.
- ES: Se quitó la gráfica de jugadores en línea; botones de Instagram y TikTok según el idioma; noticias de ALPHA 5.2.
- PT-BR: Gráfico de jogadores online removido; botões de Instagram e TikTok conforme o idioma; notícias da ALPHA 5.2.
- Подробнее: линия онлайна за сутки в ячейке «Игроки» убрана (Александр 20.11), число «N / 48», пинг и «Перезапуск через
  N мин» остались (README 7ж). Ссылки `links` с полем `langs`: Instagram `coldz_gta5_dayz` (ru, es), `_en` (en), `_br`
  (pt-BR); TikTok `@coldz_gta5` (ru, es), `_en` (en), `_br` (pt-BR). Новости ALPHA 5.2 приходят из `news.json`.

## 0.5.2

- Лаунчер больше не закрывается молча при запуске: если на компьютере нет компонента Windows WebView2, появится окно со ссылкой на его установку, а при другой ошибке запуска окно с текстом ошибки, который можно прислать в группу.
- Подробнее: проверка WebView2 до создания окна (`startup.rs`), журнал `start-error.log` в папке настроек, README 7л.

## 0.5.1

- Исправлен запуск: 0.5.0 падал сразу после старта, ещё до появления окна (состояние обновления регистрировалось дважды,
  Tauri 2.12 на этом останавливает программу). Больше ничего не менялось.

## 0.5.0

Отчёт для поддержки одной кнопкой, подсказки после вылетов, запасной адрес новостей и обновлений, перезапуск сервера в окне

- «Настройки» (шестерёнка): «Собрать отчёт для поддержки»: список файлов до создания, zip на рабочем столе (журналы
  лаунчера и FiveM, сведения о Windows и папках игры), имя пользователя, адреса и почта скрыты, дамп вылета по
  галочке; ничего не отправляется (README 7д).
- После вылета FiveM одна строка с вероятной причиной: повреждён файл игры, мало места, две копии GTA 5, OneDrive,
  медленный диск (README 7д).
- `news.json` и обновления ещё и с `https://coldz.vip/launcher/`; `news.json` подписан своим ключом, без подписи не
  берётся (README 7е). Подготовка к закрытию репозитория (README 7к).
- «Перезапуск через N мин» и вопрос по «Играть» за 2 минуты; линия онлайна за сутки; пинг основного сервера и
  резервных маршрутов в карточке связи (сервер: winter-server `feat/restart-var-1811`, README 7ж).
- Журнал связи: каждый релей входа с номером, причиной остановки и байтами; работа пересылки (README 7г).
- Обновление скачивается заранее и ставится тихо при закрытии (README 5); портативная версия `.zip` (README 7и).
- Окно запоминает размер и место, помещается на ноутбуках при масштабе 125-150 %, по желанию сворачивается в трей
  (README 7й).

## 0.4.0

Вход в FiveM из России без VPN: лаунчер по кнопке ведёт вход Rockstar через резервный маршрут COLDZ

- Проверка связи теперь спрашивает и адреса входа FiveM (Rockstar: `scui.rockstargames.com`,
  `rgl-prod.ros.rockstargames.com`, `prod.ros.rockstargames.com`; и Cfx.re), и релей COLDZ через туннель. В окне
  строки «Вход в FiveM (Rockstar)» и «Резервный маршрут входа» (4 языка).
- Вход не отвечает, релей отвечает: кнопка «Включить резервный маршрут входа». По ней лаунчер слушает 127.0.0.1:443,
  пересылает соединения релею внутри шифрованного туннеля с закреплённым сертификатом и записывает адреса входа в
  файл hosts Windows между метками (один запрос Windows «от имени администратора»). Выключение и закрытие лаунчера
  убирают строки (ещё один запрос). Подробно README, раздел 7г.
- `news.json` → `signin` (группы адресов и релеи с отпечатками): меняется без нового выпуска. Релеи: `relay/tunnel/`.
- Запас на случай вылета: при запуске лаунчер подхватывает или убирает свой старый блок в hosts.
- Туннель поставлен на релеях Варшава и Алматы 18.11 (порт 8443, `relay/tunnel/`), отпечатки в `news.json`. В карточке
  входа по слову Александра назван VPN как то, что помогает на время входа (только там).

## 0.3.5

Лаунчер сам выбирает рабочий маршрут к серверу, если основной недоступен

- По «Играть» лаунчер до 3 секунд ждёт ответа основного сервера (`serverAddress` из `news.json`). Отвечает:
  подключение напрямую, как раньше. Не отвечает: лаунчер проверяет резервные маршруты по порядку (сейчас Варшава
  `177.3.198.34:30120`, затем Алматы `46.247.40.34:30120`) и подключает к первому, который ответил. Все адреса
  спрашиваются сразу, поэтому ожидание не дольше 3 секунд.
- Список резервных маршрутов: `"relays"` в `news.json` (меняется без нового выпуска); вшитый запасной список:
  `"relays"` в `launcher.config.json`. Пустой список в `news.json` = без резервных маршрутов.
- Маршрут, который сработал в прошлый раз, запоминается (`settings.json` → `lastRoute`) и среди резервных идёт первым;
  основной сервер всё равно проверяется первым каждый раз.
- Под «Сервер онлайн» маленькая строка «Подключение: основной сервер» или «Подключение: резервный маршрут» (4 языка).
  Ник, статус, пинг и адрес для F8 идут по тому же маршруту.
- «Проверить связь» показывает и строку «Резервный маршрут: работает / не отвечает». Основной сервер не отвечает, а
  резервный маршрут работает: карточки «Сервер COLDZ сейчас недоступен» нет, «Связь в порядке: серверы FiveM
  отвечают, к серверу COLDZ лаунчер подключится по резервному маршруту.»
- Проверка маршрута: `GET http://<адрес>/info.json`, ответ 200 и JSON-объект (как первый запрос FiveM при входе).
- «Играть» больше не показывает окно «explorer.exe: Приложение не найдено», если FiveM переставлен в другую папку
  (ветка fix/link-handler-1611). Перед запуском лаунчер проверяет обработчик ссылок fivem://. Нет его или он ведёт
  на FiveM.exe, которого уже нет: обработчик направляется на найденный FiveM.exe (только для текущего пользователя,
  без прав администратора), запись в `fivem-search.log`. Не получилось: FiveM.exe запускается напрямую, без explorer.

## 0.3.4

Проверка связи и при запуске лаунчера; понятный совет, если серверы FiveM недоступны у провайдера; «Всё равно играть» и «Повторить»

- Проверка связи с серверами FiveM (Cfx.re) и сервером COLDZ идёт ещё и один раз при запуске лаунчера, тихо. Если
  недоступно то, без чего FiveM не запустится, под «Играть» вместо «FiveM установлен, можно играть» строка «Серверы
  FiveM недоступны у вашего провайдера. Попробуйте другую сеть (например, мобильный интернет) или повторите позже.»
  и ссылки «Повторить», «Подробнее».
- Сервер COLDZ не отвечает: по «Играть» карточка «Сервер COLDZ сейчас недоступен: возможно, идёт перезапуск.
  Попробуйте через пару минут.»
- Карточка по «Играть»: «Всё равно играть», «Повторить», «Закрыть». «Играть» не блокируется никогда.
- Тексты на 4 языках (RU, EN, ES, PT-BR), RU согласован с Александром. Способы обхода блокировок не упоминаются.
- Ожидание короче: до 5 секунд на адрес (было 8), в худшем случае около 7 секунд. Медленная, но идущая связь (больше
  32 КБ к концу ожидания) больше не считается обрывом.
- Сервер COLDZ проверяется запросом `/info.json`: с него FiveM начинает каждый вход.
- Итог проверки по тому, что раньше остановит игрока: нет интернета, Cfx.re режется, сервер COLDZ не отвечает, режется
  только список серверов FiveM («Часть серверов FiveM недоступна у вашего провайдера, но войти на COLDZ через лаунчер
  это не мешает.»).

## 0.3.3

Перед «Играть» лаунчер проверяет связь с серверами FiveM и сервером COLDZ; кнопка «Проверить связь»

## 0.3.2

Лаунчер находит FiveM в любой папке; если не нашёл, кнопка «Указать FiveM.exe вручную»

## 0.3.1

«Играть» не запускает FiveM второй раз; кнопка «Закрыть FiveM», если он завис

## 0.3.0

Поле «Ник»: ник на сервере COLDZ

## 0.2.1

Исправлен запуск FiveM кнопкой «Играть»

## 0.2.0

Адрес сервера из новостей, вкладка «Правила», вид экрана загрузки сервера

## 0.1.0

Первая версия: запуск FiveM с адресом сервера, статус сервера, новости, ссылки на соцсети, автообновление
