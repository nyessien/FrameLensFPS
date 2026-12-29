#!/usr/bin/env python3
"""Builds docs/releases.html (the website's release notes) from CHANGELOG.md.
Run from the repository's top folder: python3 tools/releasenotes.py"""
import html, re

src = open('CHANGELOG.md', encoding='utf-8').read()
parts = re.split(r'^## (.+)$', src, flags=re.M)
versions = []
for i in range(1, len(parts), 2):
    ver = parts[i].strip()
    body = re.sub(r'^```text\n|```\s*$', '', parts[i + 1].strip(), flags=re.M).strip()
    versions.append((ver, body))
versions.reverse()  # newest first


def body_html(body):
    out, items, para = [], [], []

    def flush_para():
        if para:
            out.append('<p>' + html.escape(' '.join(para)) + '</p>')
            para.clear()

    def flush_items():
        if items:
            out.append('<ul>' + ''.join('<li>' + html.escape(t) + '</li>' for t in items) + '</ul>')
            items.clear()

    for line in body.split('\n'):
        s = line.rstrip()
        if not s.strip():
            flush_para(); flush_items()
        elif s.lstrip().startswith('- '):
            flush_para()
            items.append(s.lstrip()[2:])
        elif items and s.startswith('  '):
            items[-1] += ' ' + s.strip()
        else:
            flush_items()
            para.append(s.strip())
    flush_para(); flush_items()
    return '\n'.join(out)


def card(ver, body, latest=False):
    tag = '<span class="tag">Latest</span>' if latest else ''
    return f'<article class="ver" id="v{html.escape(ver)}"><h2>{html.escape(ver)}{tag}</h2>\n{body_html(body)}\n</article>'


# the ten newest show; the rest wait behind Older versions
new = versions[:10]
old = versions[10:]
latest = versions[0][0]
cards = '\n'.join(card(v, b, i == 0) for i, (v, b) in enumerate(new))
older = '\n'.join(card(v, b) for v, b in old)
jump = ' '.join(f'<a href="#v{v}">{v}</a>' for v, _ in new)
# (no Older versions until there are more than ten)
older_block = (f'<details><summary>Older versions ({html.escape(old[0][0])} and earlier)</summary>\n{older}\n</details>'
               if old else '')

page = f'''<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Release notes · FrameLens FPS</title>
<link rel="icon" type="image/png" href="favicon.png">
<link rel="apple-touch-icon" href="apple-touch-icon.png">
<meta name="description" content="What's new in each version of FrameLens FPS, the free FPS overlay for Windows.">
<meta name="author" content="Nyeneime Ibokessien">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Fraunces:opsz,wght@9..144,400;9..144,600&family=Inter:wght@400;500;600&display=swap" rel="stylesheet">
<style>
:root{{--paper:#F5F3EE;--card:#FFFFFF;--ink:#16181B;--soft:#3E4248;--mute:#62666C;--line:#DAD6CC;--green:#1F5A43;--green2:#133B2B}}
*{{box-sizing:border-box}}
body{{margin:0;background:var(--paper);color:var(--ink);font:400 17px/1.65 Inter,system-ui,-apple-system,"Segoe UI",sans-serif}}
a{{color:var(--green)}}a:hover{{color:var(--green2)}}
.wrap{{max-width:900px;margin:0 auto;padding:0 32px}}
h1,h2{{margin:0;font-family:Fraunces,Georgia,serif;font-weight:400;line-height:1.08;letter-spacing:-.015em}}
h1{{font-size:clamp(42px,6vw,64px)}}
nav{{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:14px;padding:24px 0;border-bottom:1px solid var(--line)}}
.brand{{display:flex;align-items:center;gap:12px;text-decoration:none;color:var(--ink)}}
.brand img{{width:36px;height:36px;display:block}}
.brand b{{font-family:Fraunces,Georgia,serif;font-size:22px;font-weight:600}}
.links{{display:flex;flex-wrap:wrap;align-items:center;gap:6px 24px;font-size:15px}}
.links a{{color:var(--soft);text-decoration:none}}.links a:hover{{color:var(--ink)}}
.btn{{display:inline-block;text-decoration:none;border-radius:999px;font-weight:600;font-size:15px;padding:10px 18px;background:var(--ink);color:var(--paper)!important}}
.btn:hover{{background:#000}}
header{{padding:64px 0 32px;display:flex;flex-direction:column;gap:16px}}
.lead{{font-size:19px;color:var(--soft)}}
.jump{{display:flex;flex-wrap:wrap;gap:8px 14px;font-size:15px}}
.ver{{background:var(--card);border:1px solid var(--line);border-radius:18px;padding:28px 32px;margin:0 0 20px}}
.ver h2{{font-size:34px;display:flex;align-items:center;gap:14px;margin-bottom:14px}}
.tag{{font:600 12px/1 Inter,sans-serif;letter-spacing:.12em;text-transform:uppercase;background:var(--green);color:#fff;border-radius:999px;padding:7px 12px}}
.ver ul{{margin:0 0 12px;padding-left:22px}}.ver li{{margin:6px 0;color:var(--soft)}}
.ver p{{margin:0 0 12px;color:var(--soft)}}
details{{margin:8px 0 40px}}summary{{cursor:pointer;font-weight:600;padding:14px 0}}
footer{{display:flex;flex-wrap:wrap;justify-content:space-between;gap:12px 24px;padding:28px 0 44px;border-top:1px solid var(--line);font-size:14px;color:var(--mute)}}
footer a{{color:var(--mute)}}
:focus-visible{{outline:3px solid var(--green);outline-offset:3px}}
@media (max-width:640px){{.wrap{{padding:0 20px}}.ver{{padding:22px 20px}}}}
</style>
</head>
<body>
<div class="wrap">
<nav aria-label="Main">
<a class="brand" href="index.html" aria-label="FrameLens FPS, home"><img src="logo.png" alt="" width="36" height="36"><b>FrameLens</b></a>
<div class="links">
<a href="index.html#features">Features</a>
<a href="index.html#install">Install</a>
<a href="index.html#faq">FAQ</a>
<a href="https://github.com/nyessien/FrameLensFPS">GitHub</a>
<a class="btn" href="https://github.com/nyessien/FrameLensFPS/releases/latest/download/FrameLensFPSSetup.exe">Download {html.escape(latest)}</a>
</div>
</nav>
<header>
<h1>Release notes</h1>
<p class="lead">What changed in each version of FrameLens FPS, newest first. FrameLens updates itself: when a new version is out, UPDATE NOW appears in the app.</p>
<div class="jump">{jump}</div>
</header>
<main>
{cards}
{older_block}
</main>
<footer>
<span>FrameLens FPS · made by nyessien</span>
<span><a href="index.html">Home</a> · <a href="https://github.com/nyessien/FrameLensFPS/releases">Downloads on GitHub</a> · <a href="https://github.com/nyessien/FrameLensFPS/issues">Report a problem</a></span>
</footer>
</div>
</body>
</html>
'''
open('docs/releases.html', 'w', encoding='utf-8').write(page)
print(f'{len(versions)} versions, latest {latest}')
