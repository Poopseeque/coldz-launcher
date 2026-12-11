# Новость о лаунчере 0.9.5 в news/news.json (вставляет после закреплённых, повторно не вставляет).
# После неё: python scripts/sign-news.py. Запускать только при выпуске 0.9.5 (ПРАВИЛА, «Выпуск по шагам», шаг 9).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "launcher-0.9.5",
    "date": "2026-12-11",
    "pinned": False,
    "title": {
        "ru": "Лаунчер 0.9.5: помощь, если FiveM не может войти",
        "en": "Launcher 0.9.5: help when FiveM cannot sign in",
        "es": "Lanzador 0.9.5: ayuda cuando FiveM no puede iniciar sesión",
        "pt-BR": "Launcher 0.9.5: ajuda quando o FiveM não consegue entrar",
    },
    "body": {
        "ru": "Лаунчер 0.9.5. Если FiveM пишет «Failed to connect to authentication services», лаунчер сам это заметит и предложит одной кнопкой включить вход через сервер COLDZ: закроет FiveM и запустит снова. Если FiveM открылся, а вход на сервер за минуту не начался, лаунчер подскажет: нажать F8 и ввести connect с адресом. В проверке связи теперь видно, включён ли вход через сервер COLDZ. Лаунчер обновится сам.",
        "en": "Launcher 0.9.5. If FiveM says «Failed to connect to authentication services», the launcher notices it and offers one button to turn on sign-in through the COLDZ server: it closes FiveM and starts it again. If FiveM opened but joining the server has not started within a minute, the launcher tells you to press F8 and type connect with the address. The connection check now shows whether sign-in through the COLDZ server is on. The launcher updates itself.",
        "es": "Lanzador 0.9.5. Si FiveM muestra «Failed to connect to authentication services», el lanzador lo detecta y ofrece un botón para activar el inicio de sesión por el servidor COLDZ: cierra FiveM y lo abre de nuevo. Si FiveM se abrió pero la entrada al servidor no empezó en un minuto, el lanzador te dice que pulses F8 y escribas connect con la dirección. La comprobación de conexión ahora muestra si el inicio de sesión por el servidor COLDZ está activo. El lanzador se actualiza solo.",
        "pt-BR": "Launcher 0.9.5. Se o FiveM mostrar «Failed to connect to authentication services», o launcher percebe e oferece um botão para ligar o login pelo servidor COLDZ: fecha o FiveM e abre de novo. Se o FiveM abriu mas a entrada no servidor não começou em um minuto, o launcher avisa para apertar F8 e digitar connect com o endereço. A verificação de conexão agora mostra se o login pelo servidor COLDZ está ligado. O launcher se atualiza sozinho.",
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
