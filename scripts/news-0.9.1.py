# Новость о лаунчере 0.9.1 в news/news.json (вставляет после закреплённых, повторно не вставляет).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.1 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "launcher-0.9.1",
    "date": "2026-12-07",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.1: выбор папки GTA",
        "en": "Launcher 0.9.1: choose the GTA folder",
        "es": "Lanzador 0.9.1: elegir la carpeta de GTA",
        "pt-BR": "Launcher 0.9.1: escolher a pasta do GTA",
    },
    "body": {
        "ru": "Лаунчер 0.9.1. Если на компьютере две GTA 5, в «Настройках» → «GTA 5» видно, какую запускает FiveM, и её можно сменить кнопкой «Сменить папку GTA» (FiveM при этом должен быть закрыт). Бюджет текстур «Авто» теперь подстраивается и под видеокарты меньше 8 ГБ. Лаунчер обновится сам.",
        "en": "Launcher 0.9.1. If this computer has two copies of GTA 5, «Settings» → «GTA 5» shows which one FiveM starts, and «Change GTA folder» switches it (FiveM must be closed). The «Auto» texture budget now also fits graphics cards under 8 GB. The launcher updates itself.",
        "es": "Lanzador 0.9.1. Si el equipo tiene dos copias de GTA 5, en «Ajustes» → «GTA 5» ves cuál inicia FiveM y la cambias con «Cambiar carpeta de GTA» (FiveM debe estar cerrado). El presupuesto de texturas «Auto» ahora también se ajusta a tarjetas de menos de 8 GB. El lanzador se actualiza solo.",
        "pt-BR": "Launcher 0.9.1. Se o computador tem duas cópias do GTA 5, em «Configurações» → «GTA 5» aparece qual o FiveM inicia, e o botão «Trocar pasta do GTA» troca (o FiveM precisa estar fechado). O orçamento de texturas «Auto» agora também se ajusta a placas com menos de 8 GB. O launcher se atualiza sozinho.",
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
