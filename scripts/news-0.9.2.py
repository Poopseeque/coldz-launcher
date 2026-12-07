# Новость о лаунчере 0.9.2 в news/news.json (вставляет после закреплённых, повторно не вставляет) и сырой вход
# 92.118.11.80:8442 последним в signin.tunnels (лаунчеры до 0.9.2 строку без отпечатка отбрасывают сами).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.2 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "launcher-0.9.2",
    "date": "2026-12-08",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.2: если игра закрывается после входа",
        "en": "Launcher 0.9.2: if the game closes after you sign in",
        "es": "Lanzador 0.9.2: si el juego se cierra tras iniciar sesión",
        "pt-BR": "Launcher 0.9.2: se o jogo fecha depois do login",
    },
    "body": {
        "ru": "Лаунчер 0.9.2. Если игра закрывается через пару минут после входа, включите в «Настройках» галочку «Всегда входить через сервер COLDZ»: вход FiveM пойдёт через сервер COLDZ, пока открыт лаунчер (Windows один раз спросит разрешение). Помощь со связью теперь только для Discord и Telegram и больше не мешает входу FiveM. Лаунчер обновится сам.",
        "en": "Launcher 0.9.2. If the game closes a couple of minutes after you sign in, tick «Always sign in through the COLDZ server» in «Settings»: the FiveM sign-in goes through the COLDZ server while the launcher is open (Windows asks for permission once). Connection help is now only for Discord and Telegram and no longer gets in the way of the FiveM sign-in. The launcher updates itself.",
        "es": "Lanzador 0.9.2. Si el juego se cierra un par de minutos después de iniciar sesión, marca en «Ajustes» «Iniciar sesión siempre por el servidor COLDZ»: el inicio de sesión de FiveM irá por el servidor COLDZ mientras el lanzador esté abierto (Windows pide permiso una vez). La ayuda de conexión ahora es solo para Discord y Telegram y ya no estorba el inicio de sesión de FiveM. El lanzador se actualiza solo.",
        "pt-BR": "Launcher 0.9.2. Se o jogo fecha alguns minutos depois do login, marque em «Configurações» «Sempre fazer login pelo servidor COLDZ»: o login do FiveM passa pelo servidor COLDZ enquanto o launcher estiver aberto (o Windows pede permissão uma vez). A ajuda de conexão agora é só para Discord e Telegram e não atrapalha mais o login do FiveM. O launcher se atualiza sozinho.",
    },
}
RAW = {"address": "92.118.11.80:8442", "sha256": ""}

d = json.loads(P.read_text(encoding='utf-8'))
items = d['items']
if any(i.get('id') == ITEM['id'] for i in items):
    print('новость уже есть')
else:
    at = 0
    while at < len(items) and items[at].get('pinned'):
        at += 1
    items.insert(at, ITEM)
    print('новость вставлена на место', at)
tunnels = d['signin']['tunnels']
if not any(t.get('address') == RAW['address'] for t in tunnels):
    tunnels.append(RAW)
    print('сырой вход добавлен последним')
P.write_text(json.dumps(d, indent=2, ensure_ascii=False) + '\n', encoding='utf-8', newline='\n')
