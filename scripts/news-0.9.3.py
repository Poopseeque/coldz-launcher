# Новость о лаунчере 0.9.3 в news/news.json (вставляет после закреплённых, повторно не вставляет).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.3 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "launcher-0.9.3",
    "date": "2026-12-10",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.3: сам заходит снова после «Early-exit trap»",
        "en": "Launcher 0.9.3: joins again by itself after \"Early-exit trap\"",
        "es": "Lanzador 0.9.3: vuelve a entrar solo tras «Early-exit trap»",
        "pt-BR": "Launcher 0.9.3: entra de novo sozinho depois do «Early-exit trap»",
    },
    "body": {
        "ru": "Лаунчер 0.9.3. Если FiveM вылетает при загрузке с ошибкой «Early-exit trap», лаунчер сам закрывает окно ошибки и заходит снова, до 3 раз подряд. Это сбой самого FiveM, не сервера: со второй-третьей попытки обычно пускает. Не закрывайте лаунчер, пока игра загружается. Лаунчер обновится сам.",
        "en": "Launcher 0.9.3. If FiveM crashes while loading with \"Early-exit trap\", the launcher closes the error window and joins again by itself, up to 3 times in a row. It is a FiveM glitch, not the server: it usually gets in on the 2nd or 3rd try. Keep the launcher open while the game loads. The launcher updates itself.",
        "es": "Lanzador 0.9.3. Si FiveM se cierra al cargar con «Early-exit trap», el lanzador cierra la ventana de error y vuelve a entrar solo, hasta 3 veces seguidas. Es un fallo de FiveM, no del servidor: suele entrar al 2.º o 3.er intento. No cierres el lanzador mientras carga el juego. El lanzador se actualiza solo.",
        "pt-BR": "Launcher 0.9.3. Se o FiveM cair ao carregar com «Early-exit trap», o launcher fecha a janela de erro e entra de novo sozinho, até 3 vezes seguidas. É uma falha do FiveM, não do servidor: costuma entrar na 2ª ou 3ª tentativa. Não feche o launcher enquanto o jogo carrega. O launcher se atualiza sozinho.",
    },
}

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
P.write_text(json.dumps(d, indent=2, ensure_ascii=False) + '\n', encoding='utf-8', newline='\n')
