# Новость о лаунчере 0.9.9 в news/news.json (вставляет после закреплённых, повторно не вставляет).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.9 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
# Александр 18.12: «В лаунчер тоже выпусти новость, что мы починили вот это вот все дело, вылеты и так далее».
# Последняя фраза (про сервер) идёт только с ключом --server: когда починка z_indoors уже на живом сервере.
import json
import pathlib
import sys

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
SERVER = '--server' in sys.argv

BODY = {
    "ru": "Со старой версией сервер больше не пускает: закройте лаунчер и откройте снова, он обновится сам. Что нового. Вылеты FiveM при входе с окном «Early-exit trap», которые начались в декабре, исправлены. Вход в FiveM теперь проходит сам: галочки и кнопки включать не надо. Если нужно, лаунчер сам проводит вход через сервер COLDZ, а если FiveM не смог войти, сам пробует ещё раз. Windows спросит разрешение один раз, дальше без окна.",
    "en": "The server no longer lets the old version in: close the launcher and open it again, it updates itself. What is new. FiveM crashes on joining with the «Early-exit trap» window, which started in December, are fixed. Signing in to FiveM now happens by itself: no checkboxes or buttons to turn on. When needed, the launcher takes the sign-in through the COLDZ server by itself, and if FiveM could not sign in, it tries again by itself. Windows asks for permission once, after that no window.",
    "es": "El servidor ya no deja entrar con la versión antigua: cierra el lanzador y ábrelo de nuevo, se actualiza solo. Qué hay de nuevo. Los cierres de FiveM al entrar con la ventana «Early-exit trap», que empezaron en diciembre, están arreglados. El inicio de sesión en FiveM ahora se hace solo: no hay que activar casillas ni botones. Si hace falta, el lanzador lleva el inicio de sesión por el servidor COLDZ solo, y si FiveM no pudo iniciar sesión, lo intenta otra vez solo. Windows pide permiso una sola vez, después sin ventana.",
    "pt-BR": "O servidor não deixa mais entrar com a versão antiga: feche o launcher e abra de novo, ele se atualiza sozinho. O que há de novo. Os fechamentos do FiveM ao entrar com a janela «Early-exit trap», que começaram em dezembro, foram corrigidos. O login no FiveM agora acontece sozinho: não é preciso marcar caixas nem apertar botões. Quando precisa, o launcher leva o login pelo servidor COLDZ sozinho, e se o FiveM não conseguiu fazer login, tenta de novo sozinho. O Windows pede permissão uma vez só, depois sem janela.",
}
SERVER_LINE = {
    "ru": " На сервере убрали одну из причин обрыва связи в первые минуты после входа.",
    "en": " On the server we removed one of the causes of connection drops in the first minutes after joining.",
    "es": " En el servidor quitamos una de las causas de los cortes de conexión en los primeros minutos tras entrar.",
    "pt-BR": " No servidor tiramos uma das causas de queda de conexão nos primeiros minutos depois de entrar.",
}

ITEM = {
    "id": "launcher-0.9.9",
    "date": "2026-12-18",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.9: вход в FiveM сам, вылеты исправлены",
        "en": "Launcher 0.9.9: FiveM sign-in by itself, crashes fixed",
        "es": "Lanzador 0.9.9: inicio de sesión en FiveM solo, cierres arreglados",
        "pt-BR": "Launcher 0.9.9: login no FiveM sozinho, fechamentos corrigidos",
    },
    "body": {lang: text + (SERVER_LINE[lang] if SERVER else '') for lang, text in BODY.items()},
}

for part in (ITEM["title"], ITEM["body"]):
    for lang, text in part.items():
        assert '—' not in text and '–' not in text, lang   # без длинных тире (правило Александра)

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
