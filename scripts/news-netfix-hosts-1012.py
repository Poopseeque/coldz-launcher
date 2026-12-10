# 10.12: «Помощь со связью» — те же сайты, что у Foxs в его zapret 1.9.8b (list-general + list-google), кроме Cfx/FiveM
# (их winws не трогает, FIVEM_EXCLUDE) и того, что уже вшито в zapret::HOSTS. Пишет news.json → netfix.hosts (без
# повторов). После: python scripts/sign-news.py
import json
import pathlib

P = pathlib.Path(__file__).resolve().parent.parent / 'news' / 'news.json'
HOSTS = ["7tv.app", "7tv.io", "ai.google.dev", "antigravity.google", "api.grok.x.ai", "betterttv.net", "cloudflare-ech.com", "cloudflareaccess.com", "cloudflareapps.com", "cloudflarebolt.com", "cloudflareclient.com", "cloudflareinsights.com", "cloudflareok.com", "cloudflarepartners.com", "cloudflareportal.com", "cloudflarepreview.com", "cloudflareresolve.com", "cloudflaressl.com", "cloudflarestatus.com", "cloudflarestorage.com", "cloudflarestream.com", "cloudflaretest.com", "cloudfront.net", "dis.gd", "encryptedsni.com", "ffzap.com", "frankerfacez.com", "gemini.google.com", "generativelanguage.googleapis.com", "google.com", "googleapis.com", "googleusercontent.com", "googlevideo.com", "grok.com", "grok.x.ai", "gstatic.com", "jnn-pa.googleapis.com", "klipy.com", "localizeapi.com", "play.google.com", "stable.dl2.discordapp.net", "upgrader.pro", "wide-youtube.l.google.com", "x.ai", "youtu.be", "youtube-nocookie.com", "youtube-ui.l.google.com", "youtube.com", "youtubeembeddedplayer.googleapis.com", "youtubei.googleapis.com", "youtubekids.com", "yt-video-upload.l.google.com", "yt3.ggpht.com", "yt3.googleusercontent.com", "yt4.ggpht.com", "ytimg.com", "ytimg.l.google.com"]

d = json.loads(P.read_text(encoding='utf-8'))
nf = d.setdefault('netfix', {})
cur = nf.setdefault('hosts', [])
add = [h for h in HOSTS if h not in cur]
cur.extend(add)
print('добавлено', len(add), 'всего', len(cur))
P.write_text(json.dumps(d, indent=2, ensure_ascii=False) + '\n', encoding='utf-8', newline='\n')
