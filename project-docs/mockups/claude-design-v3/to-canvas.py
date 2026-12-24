#!/usr/bin/env python3
"""Turn the v3 boards (g*/NN-name.html) into Claude Design artboards in ../claude-design/.

Run: python3 to-canvas.py [NN ...]   (no numbers = every board, and rewrites canvas.json)
Chrome lays each board out first, so markup is normalised and board scripts are baked in.
"""
import concurrent.futures as cf, glob, html, json, os, re, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "claude-design")
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
FONTS = "https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&amp;family=JetBrains+Mono:ital,wght@0,400;0,500;0,700;1,400&amp;display=swap"
PAGES = {
    "g1-shell": "Shell", "g2-find": "Find", "g3-php": "PHP", "g4-frameworks": "Frameworks",
    "g5-panels": "Panels", "g6-vcs": "Git", "g7-deploy-data": "Deploy and data",
    "g8-run-agents": "Tests and agents", "g9-components": "Components",
    "g10-editor-run": "Editor and run", "g11-system-agents": "System",
    "g12-as-built": "As built",
    "g13-full-screens": "Full screens",
    "g14-settings-pages": "Settings pages",
}
MEASURE = """<script>addEventListener('load',()=>{
const d=document.documentElement,b=document.body;d.dataset.h=Math.max(b.scrollHeight,Math.ceil(b.getBoundingClientRect().height));
const w=document.createTreeWalker(b,NodeFilter.SHOW_TEXT),blank=[];
const drawn=t=>{const r=document.createRange();r.selectNode(t);return r.getClientRects().length>0};
while(w.nextNode()){const t=w.currentNode,c=getComputedStyle(t.parentElement);
if(!t.data.trim()&&drawn(t)&&(t.data.includes('\\u00a0')||t.data.includes('\\n')&&/^(pre|break)/.test(c.whiteSpace)&&!/flex|grid/.test(c.display)))blank.push(t)}
// the canvas runtime drops text made only of newlines or nbsp: use <br>, and a word joiner beside the nbsp
for(const t of blank){const f=document.createDocumentFragment();
t.data.split('\\n').forEach((x,i)=>{if(i)f.append(document.createElement('br'));if(x)f.append(x.includes('\\u00a0')?x+'\\u2060':x)});t.replaceWith(f)}
})</script>"""


def split_top(text, sep):
    out, depth, cur = [], 0, ""
    for ch in text:
        depth += (ch in "([") - (ch in ")]")
        if ch == sep and depth == 0:
            out.append(cur); cur = ""
        else:
            cur += ch
    return out + [cur]


def scope(css, root):
    """Prefix every selector with `root`, so boards can share one document."""
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    css = re.sub(r"@import[^;]*\"\)\s*;", "", css)
    out, i = [], 0
    while (j := css.find("{", i)) != -1:
        head, depth, k = css[i:j].strip(), 1, j + 1
        while depth:
            depth += {"{": 1, "}": -1}.get(css[k], 0)
            k += 1
        body = css[j + 1:k - 1]
        if head.startswith("@media"):
            out.append(f"{head}{{{scope(body, root)}}}")
        elif head.startswith("@"):
            out.append(f"{head}{{{body.strip()}}}")
        else:
            sels = []
            rules = re.sub(r"\s+", " ", body).strip()
            for s in split_top(head, ","):
                s = s.strip()
                sels.append(root if s in (":root", "html", "body") else f"{root} {s}")
            out.append(f"{','.join(dict.fromkeys(sels))}{{{rules}}}")
        i = k
    return "\n".join(out)


def dump(path):
    src = open(path, encoding="utf-8").read().replace("</body>", MEASURE + "</body>")
    if MEASURE not in src:
        src += MEASURE
    tmp = os.path.join(os.path.dirname(path), f".tmp-{os.path.basename(path)}")
    open(tmp, "w", encoding="utf-8").write(src)
    try:
        with tempfile.TemporaryDirectory() as prof:
            return subprocess.run(
                [CHROME, "--headless=new", "--disable-gpu", f"--user-data-dir={prof}", "--window-size=1640,1200",
                 "--virtual-time-budget=4000", "--dump-dom", "file://" + tmp],
                capture_output=True, text=True, timeout=90).stdout
    finally:
        os.remove(tmp)


def convert(path):
    num, name = re.search(r"(\d+)-([^/]+)\.html$", path).groups()
    dom = dump(path)
    height = int(re.search(r'data-h="(\d+)"', dom)[1])
    title = html.unescape(re.search(r"<title>(.*?)</title>", dom, re.S)[1])
    title = num + " · " + re.sub(r"^(Zenith · )?[0-9]+[ ·.:]*", "", title).strip()
    css = []
    for m in re.finditer(r'<link[^>]*href="([^"]+\.css)"[^>]*>|<style[^>]*>(.*?)</style>', dom, re.S):
        css.append(m[2] if m[2] is not None else open(os.path.join(os.path.dirname(path), m[1]), encoding="utf-8").read())
    body = re.search(r"<body[^>]*>(.*)</body>", dom, re.S)[1]
    body = re.sub(r"<(script|style)\b.*?</\1>|<link[^>]*>|<!--.*?-->", "", body, flags=re.S).strip()
    if any("{{" in t for t in re.findall(r"<[a-zA-Z][^>]*>", body)):
        raise SystemExit(f"{path}: '{{{{' inside an attribute")
    body = body.replace("{{", "<span>{</span>{")  # literal braces, not a canvas hole
    root = f"zb{num}"
    page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{html.escape(title)}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link rel="stylesheet" href="{FONTS}">
<style>
body{{margin:0;background:#131416}}
{scope(chr(10).join(css), "." + root)}
</style>
</helmet>
<div class="{root}" style="width: 1640px; height: {height}px; position: relative; overflow: hidden">
{body}
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":1640,"height":{height}}}}}'>
class Component extends DCLogic {{
  renderVals() {{
    return {{}};
  }}
}}
</script>
</body>
</html>
"""
    fname = f"{''.join(w.capitalize() for w in name.split('-'))}{num}.dc.html"
    open(os.path.join(OUT, fname), "w", encoding="utf-8").write(page)
    return int(num), path.split("/")[-2], fname, title, height


def main():
    want = set(sys.argv[1:])
    files = [f for f in glob.glob(os.path.join(HERE, "g*", "[0-9]*.html"))
             if not want or re.search(r"/(\d+)-", f)[1] in want]
    with cf.ThreadPoolExecutor(5) as pool:
        done = sorted(pool.map(convert, files))
    for d in done:
        print(*d)
    if want:
        return
    index = os.path.join(OUT, "canvas.json")
    canvas = json.load(open(index, encoding="utf-8"))
    made = {d[2] for d in done}
    canvas["boards"] = {k: v for k, v in canvas["boards"].items() if k not in made}
    canvas["order"] = [k for k in canvas["order"] if k not in made]
    groups = [g for g in PAGES if any(d[1] == g for d in done)]
    canvas["pages"] = [{"id": "core", "name": "Core screens"}] + [{"id": g, "name": PAGES[g]} for g in groups]
    for g in groups:
        x = y = row = 0
        for n, (_, grp, fname, title, height) in enumerate(d for d in done if d[1] == g):
            if n and n % 3 == 0:
                x, y, row = 0, y + row + 120, 0
            canvas["boards"][fname] = {"x": x, "y": y, "w": 1640, "h": height, "title": title, "page": g}
            canvas["order"].append(fname)
            x, row = x + 1720, max(row, height)
    json.dump(canvas, open(index, "w", encoding="utf-8"), ensure_ascii=False, indent=1)


main()
