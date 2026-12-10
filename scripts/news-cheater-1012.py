# Новость 10.12: античит поймал читера, промокод ЧИТЕРЛОХ (+20 CZ коинов). Вставляет после закреплённых, повторно не вставляет.
# После неё: python scripts/sign-news.py. Картинка — coldz.vip/img/news/cheater1012.webp (E:/COLDZ-work/cheater_1012/banner).
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
ITEM = {
    "id": "anticheat-2026-12-10",
    "date": "2026-12-10",
    "pinned": False,
    "title": {
        "ru": "Наш античит поймал читера. Промокод ЧИТЕРЛОХ: +20 CZ коинов",
        "en": "Our anti-cheat caught a cheater. Code ЧИТЕРЛОХ: +20 CZ coins",
        "es": "Nuestro anticheat atrapó a un tramposo. Código ЧИТЕРЛОХ: +20 CZ monedas",
        "pt-BR": "Nosso anticheat pegou um trapaceiro. Código ЧИТЕРЛОХ: +20 CZ moedas",
    },
    "body": {
        "ru": "Игрок sqeewo летал в ноклипе со скоростью 44 м/с и залетал на чужую базу через шлюз. Античит выкидывал его 9 раз подряд, а он каждый раз заходил и летел снова. Потом сказал, что невиновен и «просто подошёл к двери». На проверке ПК нашлись чит-меню, инжектор и самосборный «FiveM-External». Итог: бан навсегда по железу. Античит у нас свой, писали его сами, и он не спит. В честь этого промокод ЧИТЕРЛОХ: +20 CZ коинов каждому, один раз. Ввести: F2, кнопка «Промокод» рядом с CZ коинами. Видите читера, пишите /report в игре.",
        "en": "Player sqeewo flew around in noclip at 44 m/s and flew into someone else's base through the airlock. The anti-cheat kicked him 9 times in a row, and every time he came back and flew again. Then he said he was innocent and «just walked up to the door». A PC check found a cheat menu, an injector and a home-built «FiveM-External». Result: a permanent hardware ban. Our anti-cheat is our own, we wrote it ourselves, and it never sleeps. To celebrate, code ЧИТЕРЛОХ (Russian letters): +20 CZ coins for everyone, once. Enter it in F2, the «Promo code» button next to CZ coins. See a cheater? Type /report in game.",
        "es": "El jugador sqeewo volaba en noclip a 44 m/s y entró volando a una base ajena por la esclusa. El anticheat lo expulsó 9 veces seguidas, y cada vez volvía a entrar y a volar. Luego dijo que era inocente y que «solo se acercó a la puerta». En la revisión del PC aparecieron un menú de trampas, un inyector y un «FiveM-External» hecho por él mismo. Resultado: ban permanente por hardware. Nuestro anticheat es propio, lo escribimos nosotros y nunca duerme. Para celebrarlo, código ЧИТЕРЛОХ (letras rusas): +20 CZ monedas para todos, una vez. Escríbelo en F2, botón «Código promocional» junto a las CZ monedas. ¿Ves a un tramposo? Escribe /report en el juego.",
        "pt-BR": "O jogador sqeewo voava em noclip a 44 m/s e entrou voando numa base alheia pela eclusa. O anticheat o expulsou 9 vezes seguidas, e toda vez ele voltava e voava de novo. Depois disse que era inocente e que «só chegou perto da porta». Na verificação do PC apareceram um menu de trapaça, um injetor e um «FiveM-External» feito por ele mesmo. Resultado: ban permanente por hardware. Nosso anticheat é nosso, escrevemos nós mesmos, e ele nunca dorme. Para comemorar, código ЧИТЕРЛОХ (letras russas): +20 CZ moedas para todos, uma vez. Digite no F2, botão «Código promocional» ao lado das CZ moedas. Viu um trapaceiro? Digite /report no jogo.",
    },
    "image": "https://coldz.vip/img/news/cheater1012.webp",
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
