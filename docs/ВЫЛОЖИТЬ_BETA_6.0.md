# Новость BETA 6.0: что сделать, когда появится ключ

Новость готова в ветке `news/beta60`: текст на 4 языках в `news/news.json`, картинка уже на сайте
(`https://coldz.vip/img/news/beta60.webp`). Не хватает только подписи.

В `main` ветка не влита специально. Лаунчер 0.5.0 и новее берёт новость только с верной подписью: неподписанную он
отбросит и покажет прошлую. Поэтому влить, подписать и отправить на GitHub надо одним заходом.

**Что нужно:** файл `news.key` в папке `%USERPROFILE%\.coldz-launcher-keys\` (в git, в чат и другим людям не отдавать),
Python, Node и Rust. Если Rust нет, подпись проверить другим способом, но без проверки в `main` не отправлять.

Из папки лаунчера, по порядку:

```
git fetch origin main news/beta60:refs/remotes/origin/news/beta60
git checkout main
git merge --ff-only origin/main
git merge --ff-only origin/news/beta60
npm install
python -X utf8 scripts/sign-news.py
npm test
git add news/news.json news/news.json.sig release/site/launcher/news.json release/site/launcher/news.json.sig
git commit -m "Новость BETA 6.0: подпись"
git push origin main
```

`git push` только после того, как `sign-news.py` написал «подписано», а `npm test` прошёл. Если `main` успел уйти вперёд и
`--ff-only` не проходит, влить обычным `git merge`, новость 6.0 оставить первой в списке.

Потом `release/site/launcher/news.json` и `news.json.sig` положить на сайт в папку `/launcher/` (README, раздел 7е; готовая
команда записана в трекере сервера, раздел «Осталось после БЕТА 6.0»).

**Проверка:**

- `curl -s https://coldz.vip/launcher/news.json | sha256sum` совпадает с `sha256sum news/news.json`, `.sig` отвечает 200;
- то же для `https://raw.githubusercontent.com/Poopseeque/coldz-launcher/main/news/news.json` (GitHub обновляет до 5 минут);
- в лаунчере первой стоит новость «BETA 6.0».

После выкладки этот файл удалить.
