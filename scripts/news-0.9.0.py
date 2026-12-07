# Новость о лаунчере 0.9.0 в news/news.json (вставляет после закреплённых, повторно не вставляет).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.0 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "launcher-0.9.0",
    "date": "2026-12-07",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.0: больше не закрывается сам",
        "en": "Launcher 0.9.0: no longer closes by itself",
        "es": "Lanzador 0.9.0: ya no se cierra solo",
        "pt-BR": "Launcher 0.9.0: não fecha mais sozinho",
    },
    "body": {
        "ru": "Лаунчер 0.9.0. Если лаунчер закрывался сам сразу после открытия, теперь этого нет. Новичков встречает мастер первого запуска: проверит GTA 5, FiveM и связь и приведёт к «Играть». Когда сервер полон, под «Играть» видно место в очереди, а ещё кто из твоего клана сейчас в игре. Лаунчер обновится сам.",
        "en": "Launcher 0.9.0. If the launcher closed by itself right after opening, that is fixed. Newcomers get a first-run setup: it checks GTA 5, FiveM and the connection and takes you to «Play». When the server is full, «Play» shows your place in the queue, and you also see who of your clan is playing now. The launcher updates itself.",
        "es": "Lanzador 0.9.0. Si el lanzador se cerraba solo justo después de abrirse, ya está arreglado. Los nuevos tienen un asistente de primer inicio: revisa GTA 5, FiveM y la conexión y te lleva a «Jugar». Cuando el servidor está lleno, bajo «Jugar» ves tu lugar en la cola y quién de tu clan está jugando ahora. El lanzador se actualiza solo.",
        "pt-BR": "Launcher 0.9.0. Se o launcher fechava sozinho logo depois de abrir, isso foi corrigido. Novatos têm um assistente do primeiro início: verifica GTA 5, FiveM e a conexão e leva a «Jogar». Quando o servidor está cheio, abaixo de «Jogar» aparece seu lugar na fila e quem do seu clã está jogando agora. O launcher se atualiza sozinho.",
    },
}

d = json.loads(P.read_text(encoding='utf-8'))
items = d['items']
if any(i.get('id') == ITEM['id'] for i in items):
    print('уже есть')
else:
    at = 0
    while at < len(items) and items[at].get('pinned'):
        at += 1
    items.insert(at, ITEM)
    P.write_text(json.dumps(d, indent=2, ensure_ascii=False) + '\n', encoding='utf-8', newline='\n')
    print('вставлено на место', at)
