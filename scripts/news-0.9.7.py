# Новость о лаунчере 0.9.7 в news/news.json (вставляет после закреплённых, повторно не вставляет).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.7 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "launcher-0.9.7",
    "date": "2026-12-15",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.7: меньше вылетов «Early-exit trap»",
        "en": "Launcher 0.9.7: fewer «Early-exit trap» crashes",
        "es": "Lanzador 0.9.7: menos cierres «Early-exit trap»",
        "pt-BR": "Launcher 0.9.7: menos quedas «Early-exit trap»",
    },
    "body": {
        "ru": "Если вас выкидывало с ошибкой «Early-exit trap», закройте лаунчер полностью (и в трее тоже) и откройте заново.\n\nЧерез сервер COLDZ теперь идёт только вход Rockstar. Когда мы меняем список адресов, лаунчер применит его сам при следующем «Играть»: Windows может один раз спросить разрешение.",
        "en": "If you were thrown out with «Early-exit trap», close the launcher completely (in the tray too) and open it again.\n\nOnly the Rockstar sign-in goes through the COLDZ server now. When we change the address list, the launcher applies it by itself on the next «Play»: Windows may ask for permission once.",
        "es": "Si el juego se cerraba con «Early-exit trap», cierra el lanzador por completo (también en la bandeja) y ábrelo de nuevo.\n\nAhora solo el inicio de sesión de Rockstar pasa por el servidor COLDZ. Cuando cambiemos la lista de direcciones, el lanzador la aplicará solo al pulsar «Jugar»: Windows puede pedir permiso una vez.",
        "pt-BR": "Se o jogo fechava com «Early-exit trap», feche o launcher por completo (na bandeja também) e abra de novo.\n\nAgora só o login da Rockstar passa pelo servidor COLDZ. Quando mudarmos a lista de endereços, o launcher a aplica sozinho no próximo «Jogar»: o Windows pode pedir permissão uma vez.",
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
