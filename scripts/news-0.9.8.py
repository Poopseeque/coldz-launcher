# Новость о лаунчере 0.9.8 в news/news.json (вставляет после закреплённых, повторно не вставляет).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.8 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "launcher-0.9.8",
    "date": "2026-12-15",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.8: чинит «Error updating FiveM»",
        "en": "Launcher 0.9.8: fixes «Error updating FiveM»",
        "es": "Lanzador 0.9.8: arregla «Error updating FiveM»",
        "pt-BR": "Launcher 0.9.8: corrige «Error updating FiveM»",
    },
    "body": {
        "ru": "Если FiveM не открывался с ошибкой «Error updating FiveM», обновите лаунчер и нажмите «Играть». Когда обновление FiveM не отвечает у провайдера, лаунчер сам проведёт его через сервер COLDZ. Windows один раз спросит разрешение: нажмите «Да» и не закрывайте лаунчер, пока играете.",
        "en": "If FiveM did not open and showed «Error updating FiveM», update the launcher and press «Play». When FiveM updates do not answer at your provider, the launcher gets them through the COLDZ server by itself. Windows asks for permission once: press «Yes» and keep the launcher open while you play.",
        "es": "Si FiveM no se abría y mostraba «Error updating FiveM», actualiza el lanzador y pulsa «Jugar». Cuando las actualizaciones de FiveM no responden con tu proveedor, el lanzador las recibe solo por el servidor COLDZ. Windows pide permiso una vez: pulsa «Sí» y no cierres el lanzador mientras juegas.",
        "pt-BR": "Se o FiveM não abria e mostrava «Error updating FiveM», atualize o launcher e clique em «Jogar». Quando as atualizações do FiveM não respondem no seu provedor, o launcher as recebe sozinho pelo servidor COLDZ. O Windows pede permissão uma vez: clique em «Sim» e não feche o launcher enquanto joga.",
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
