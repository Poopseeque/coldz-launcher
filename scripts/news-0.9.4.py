# Новость о лаунчере 0.9.4 в news/news.json (вставляет после закреплённых, повторно не вставляет).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.4 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "launcher-0.9.4",
    "date": "2026-12-10",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.4: помощь со связью обходит больше",
        "en": "Launcher 0.9.4: connection help covers more",
        "es": "Lanzador 0.9.4: la ayuda de conexión cubre más",
        "pt-BR": "Launcher 0.9.4: a ajuda de conexão cobre mais",
    },
    "body": {
        "ru": "Лаунчер 0.9.4. Помощь со связью (галочка в «Настройках») теперь обходит больше: свежий список сетей, на 9 тысяч больше, и те же сайты, что игроки добавляют в свой zapret: YouTube, Google, расширения Twitch и другие. Сам zapret остаётся версии 1.9.8b, проверенной: новая 2.0.0 у многих не работает. Лаунчер обновится сам.",
        "en": "Launcher 0.9.4. Connection help (the checkbox in «Settings») now covers more: a fresh list of networks, 9 thousand more, and the same sites players add to their own zapret: YouTube, Google, Twitch extensions and more. zapret itself stays on the tested 1.9.8b: the new 2.0.0 does not work for many. The launcher updates itself.",
        "es": "Lanzador 0.9.4. La ayuda de conexión (la casilla en «Ajustes») ahora cubre más: una lista nueva de redes, 9 mil más, y los mismos sitios que los jugadores añaden a su zapret: YouTube, Google, extensiones de Twitch y otros. zapret sigue en la versión probada 1.9.8b: la nueva 2.0.0 no funciona a muchos. El lanzador se actualiza solo.",
        "pt-BR": "Launcher 0.9.4. A ajuda de conexão (a caixa em «Configurações») agora cobre mais: uma lista nova de redes, 9 mil a mais, e os mesmos sites que os jogadores colocam no próprio zapret: YouTube, Google, extensões da Twitch e outros. O zapret continua na versão testada 1.9.8b: a nova 2.0.0 não funciona para muitos. O launcher se atualiza sozinho.",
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
