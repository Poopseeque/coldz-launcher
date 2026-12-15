# 15.12: cnl.cfx-services.net больше не идёт через сервер COLDZ (группа «cnl» выключена так же, как «cfx»: check пуст).
# Журнал релея 8–15.12 против журнала выходов: 172 из 183 ловушек (Early-exit trap) у тех, чьё соединение с cnl шло
# через релей; доля ловушек среди выходов 42 % через релей и 1,4 % напрямую, у одних и тех же 42 игроков 38 % и 2 %.
# Разбор: E:\COLDZ-work\краши_1512. После: python scripts/sign-news.py
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
d = json.loads(P.read_text(encoding='utf-8'))
g = [x for x in d['signin']['groups'] if x['id'] == 'cnl']
assert len(g) == 1 and g[0]['hosts'] == ['cnl.cfx-services.net'], g
g[0]['check'] = []
print('cnl: check пуст, имён в группах с проверкой:', sum(len(x['hosts']) for x in d['signin']['groups'] if x['check']))
P.write_text(json.dumps(d, indent=2, ensure_ascii=False) + '\n', encoding='utf-8', newline='\n')
