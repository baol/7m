#!/usr/bin/env python3
"""A window on the scene bricks' bucket (Cloudflare R2), folder by folder, in a browser:

    python3 tools/r2-browser.py        then open http://127.0.0.1:8767

It only lists: names, sizes, dates, and each file's public address. Listing needs a sign-in;
the tool holds none and asks Cloudflare's own command-line tool, `cf`, signed in beforehand
(`cf auth login`). It answers this computer alone, until Ctrl-C.

M7_WORLD_BUCKET and M7_WORLD_PUBLIC name another bucket and its public address, as for
scripts/publish-world.sh. Needs Python 3.9 or later, no packages.
"""
import collections, json, os, re, shutil, subprocess, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

BUCKET = os.environ.get("M7_WORLD_BUCKET", "rattonero-gt")
PUBLIC = os.environ.get("M7_WORLD_PUBLIC", "https://bricks.gt.rattonero.com")
PORT = 8767
state = {"done": False, "error": "", "totals": {}}
counting = threading.Lock()


def page(*args):
    r = subprocess.run(["cf", "r2", "objects", "list", "--bucket-name", BUCKET, "--per-page", "1000", *args],
                       capture_output=True, text=True, timeout=90)
    start = re.search(r"^\[", r.stdout, re.M)
    if r.returncode or not start:
        said = re.search(r'"message":\s*"((?:[^"\\]|\\.)*)"', r.stdout + r.stderr)
        raise RuntimeError(said[1] if said else "cf gave no answer (is it signed in? cf auth login)")
    objects = json.JSONDecoder().raw_decode(r.stdout[start.start():])[0]
    info = re.search(r"result_info: (\{.*\})", r.stdout + "\n" + r.stderr)
    return objects, json.loads(info[1]) if info else {}


def listing(prefix, *args):
    base, more = [f"--prefix={prefix}"] if prefix else [], []
    while True:
        objects, info = page(*base, *more, *args)
        yield objects, info.get("delimited") or []
        if info.get("is_truncated") and info.get("cursor"):
            more = [f"--cursor={info['cursor']}"]
        elif not info and len(objects) >= 1000:
            # (cf says nothing about a complete page; a full one may not be the last)
            more = [f"--start-after={objects[-1]['key']}"]
        else:
            return


def folder(prefix):
    dirs, files = set(), []
    for objects, delimited in listing(prefix, "--delimiter", "/"):
        dirs.update(delimited)
        files += [{"key": o["key"], "size": int(o["size"]), "modified": o["last_modified"]}
                  for o in objects if o["key"] != prefix]
    return {"folders": sorted(dirs), "files": files}


def count():
    """The objects, bytes and latest date under every folder; one count at a time."""
    if not counting.acquire(blocking=False):
        return
    state.update(done=False, error="")
    t = collections.defaultdict(lambda: [0, 0, ""])
    try:
        for objects, _ in listing(""):
            for o in objects:
                parts = o["key"].split("/")[:-1]
                for d in range(len(parts) + 1):
                    e = t["".join(p + "/" for p in parts[:d])]
                    e[0] += 1
                    e[1] += int(o["size"])
                    e[2] = max(e[2], o["last_modified"])
        state["totals"] = dict(t)
    except Exception as e:
        state["error"] = str(e)
    finally:
        state["done"] = True
        counting.release()


class H(BaseHTTPRequestHandler):
    def reply(self, code, body, kind):
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body.encode())

    def do_GET(self):
        if self.headers.get("Host") not in (f"127.0.0.1:{PORT}", f"localhost:{PORT}"):
            return self.reply(403, "local only", "text/plain")
        if self.headers.get("Sec-Fetch-Site") in ("cross-site", "same-site"):
            return self.reply(403, "not from another page", "text/plain")
        u = urlsplit(self.path)
        try:
            if u.path == "/":
                self.reply(200, PAGE, "text/html; charset=utf-8")
            elif u.path == "/list":
                self.reply(200, json.dumps(folder(parse_qs(u.query).get("prefix", [""])[0])), "application/json")
            elif u.path == "/totals":
                self.reply(200, json.dumps(state), "application/json")
            elif u.path == "/recount":
                threading.Thread(target=count, daemon=True).start()
                self.reply(200, "{}", "application/json")
            else:
                self.reply(404, "not found", "text/plain")
        except Exception as e:
            self.reply(502, json.dumps({"error": str(e)}), "application/json")

    def log_message(self, *a):
        pass


def js(text):
    return json.dumps(text).replace("<", "\\u003c")


PAGE = r"""<!doctype html><html lang="en"><meta charset="utf-8"><title>R2 bucket</title>
<style>
:root{color-scheme:light dark;--bg:light-dark(#fff,#1e1e1e);--bar:light-dark(#f3f3f3,#2b2b2b);--alt:light-dark(#f6f7f8,#252525);
--line:light-dark(#dcdcdc,#3a3a3a);--dim:light-dark(#666,#a0a0a0);--sel:light-dark(#0a60d0,#1059c0)}
*{box-sizing:border-box}body{margin:0;height:100vh;display:flex;flex-direction:column;background:var(--bg);font:13px -apple-system,system-ui,sans-serif}
header,footer{background:var(--bar);padding:8px 12px;display:flex;gap:8px;align-items:center}
header{border-bottom:1px solid var(--line)}footer{border-top:1px solid var(--line);color:var(--dim);min-height:34px;flex-wrap:wrap}
button{font:inherit;color:inherit;background:none;border:0;border-radius:5px;padding:4px 8px;cursor:pointer}
button:hover:enabled{background:var(--line)}button:disabled{opacity:.35;cursor:default}
#path{flex:1;font-weight:600;white-space:nowrap;overflow:auto}#path button{font-weight:600;padding:4px}
input{font:inherit;width:150px;padding:4px 8px;border:1px solid var(--line);border-radius:6px;background:var(--bg)}
main{scroll-padding-top:32px;flex:1;overflow:auto;outline:0}table{width:100%;border-collapse:collapse;table-layout:fixed}
th{position:sticky;top:0;background:var(--bg);border-bottom:1px solid var(--line);text-align:left;padding:0}th button{width:100%;text-align:inherit;color:var(--dim);padding:6px 12px}
td{padding:5px 12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;cursor:default;user-select:none}
.n{text-align:right;font-variant-numeric:tabular-nums}td+td{color:var(--dim)}tbody tr:nth-child(even){background:var(--alt)}
tbody tr.sel,tbody tr.sel td{background:var(--sel);color:#fff}
#msg{padding:40px;text-align:center;color:var(--dim);white-space:pre-wrap}#msg:empty{display:none}footer a{color:inherit}
@media(max-width:560px){.m{display:none}input{width:90px}}
</style>
<header><button id="back" aria-label="Back">‹</button><button id="fwd" aria-label="Forward">›</button><button id="up" aria-label="Enclosing folder">↑</button>
<div id="path"></div><input id="q" type="search" placeholder="Filter" aria-label="Filter this folder"><button id="re" aria-label="Reload">⟳</button></header>
<main tabindex="0"><table><colgroup><col><col style="width:90px"><col style="width:90px"><col class="m" style="width:160px"></colgroup>
<thead><tr><th><button data-k="name">Name</button><th class="n"><button data-k="items">Items</button><th class="n"><button data-k="size">Size</button><th class="m"><button data-k="modified">Modified</button></tr></thead><tbody></tbody></table><div id="msg"></div></main>
<footer id="foot"></footer>
<script>
const $=s=>document.querySelector(s),PUBLIC=__PUBLIC__,BUCKET=__BUCKET__,cache={};let cur="",hist=[""],at=0,data=null,rows=[],sel=-1,key="name",dir=1,totals={},blank="…",timer;
const size=b=>{if(b==null)return"–";let u=["B","KB","MB","GB"],i=0;while(b>=1000&&i<3){b/=1000;i++}return(i&&b<100?b.toFixed(1):Math.round(b))+" "+u[i]};
const when=s=>s?new Date(s).toLocaleString("en-GB",{day:"numeric",month:"short",year:"numeric",hour:"2-digit",minute:"2-digit"}):"–";
const el=(t,x,c)=>{const e=document.createElement(t);if(x!=null)e.textContent=x;if(c)e.className=c;return e};
async function load(fresh){const p=cur;sel=-1;$("#q").value="";crumbs();data=fresh?null:cache[p]||null;draw();if(data)return;$("#msg").textContent="Loading…";
 try{const r=await fetch("/list?prefix="+encodeURIComponent(p)),j=await r.json();if(!r.ok)throw Error(j.error);cache[p]=j;if(p===cur){data=j;draw()}}
 catch(e){if(p===cur)$("#msg").textContent="Could not list this folder.\n"+e.message}}
function go(p){if(p===cur)return;hist=hist.slice(0,at+1);hist.push(p);at++;cur=p;load()}
function step(d){if(hist[at+d]==null)return;at+=d;cur=hist[at];load()}
const parent=()=>cur.replace(/[^/]*\/$/,"");
function crumbs(){const c=$("#path");c.replaceChildren();let p="";const add=(n,t)=>{const b=el("button",n);b.onclick=()=>go(t);c.append(b)};add(BUCKET,"");
 for(const s of cur.split("/").slice(0,-1)){p+=s+"/";c.append(" › ");add(s,p)}$("#back").disabled=!at;$("#fwd").disabled=at>=hist.length-1;$("#up").disabled=!cur}
function draw(){const q=$("#q").value.toLowerCase(),tb=$("tbody"),keep=rows[sel]?.key;
 rows=!data?[]:[...data.folders.map(k=>{const t=totals[k]||[];return{key:k,folder:1,name:k.slice(cur.length,-1),items:t[0],size:t[1],modified:t[2]}}),
 ...data.files.map(f=>({...f,name:f.key.slice(cur.length)}))].filter(r=>r.name.toLowerCase().includes(q));
 rows.sort((a,b)=>(b.folder||0)-(a.folder||0)||dir*(key==="name"?0:key==="modified"?(a.modified||"").localeCompare(b.modified||""):(a[key]||0)-(b[key]||0))||(key==="name"?dir:1)*a.name.localeCompare(b.name,"en",{numeric:true}));
 sel=keep?rows.findIndex(r=>r.key===keep):-1;
 tb.replaceChildren(...rows.map((r,i)=>{const t=el("tr");const n=el("td",(r.folder?"📁 ":"📄 ")+r.name);n.title=r.name;t.append(n,el("td",r.folder?(r.items==null?blank:r.items.toLocaleString("en")):"","n"),el("td",r.folder&&r.size==null?blank:size(r.size),"n"),el("td",when(r.modified),"m"));
 t.onclick=()=>pick(i);t.ondblclick=()=>r.folder&&go(r.key);return t}));
 document.querySelectorAll("th button").forEach(b=>{b.textContent=b.textContent.replace(/ [▲▼]$/,"")+(b.dataset.k===key?(dir>0?" ▲":" ▼"):"")});
 if(data)$("#msg").textContent=rows.length?"":q?"Nothing matches the filter.":"This folder is empty.";pick(sel)}
function pick(i){const trs=$("tbody").children;trs[sel]?.classList.remove("sel");sel=i;trs[i]?.classList.add("sel");trs[i]?.scrollIntoView({block:"nearest"});const f=$("#foot"),r=rows[i];f.replaceChildren();
 if(r&&!r.folder){const a=el("a",r.key);a.href=PUBLIC+"/"+r.key.split("/").map(encodeURIComponent).join("/");a.target="_blank";a.rel="noreferrer";f.append(a,` ${r.size.toLocaleString("en")} bytes`)}
 else if(data){const d=rows.filter(r=>r.folder).length,n=rows.length-d;f.textContent=`${d} folder${d===1?"":"s"}, ${n} file${n===1?"":"s"}`+(n?` (${size(rows.reduce((s,r)=>s+(r.folder?0:r.size),0))})`:"")}}
$("#back").onclick=()=>step(-1);$("#fwd").onclick=()=>step(1);$("#up").onclick=()=>go(parent());$("#re").onclick=async()=>{for(const k in cache)delete cache[k];load(true);await fetch("/recount");tick()};$("#q").oninput=draw;
document.querySelectorAll("th button").forEach(b=>b.onclick=()=>{dir=key===b.dataset.k?-dir:1;key=b.dataset.k;draw()});
document.onkeydown=e=>{if(e.target.id==="q")return;const k=e.key;if(k==="ArrowUp"&&e.metaKey||k==="Backspace")go(parent());else if(k==="ArrowDown"&&!e.metaKey)pick(Math.min(sel+1,rows.length-1));else if(k==="ArrowUp")pick(Math.max(sel-1,0));
 else if((k==="Enter"&&e.target.tagName!=="BUTTON"||k==="ArrowDown")&&rows[sel]?.folder)go(rows[sel].key);else return;e.preventDefault()};
async function tick(){clearTimeout(timer);try{const j=await(await fetch("/totals")).json();if(j.done){totals=j.totals;blank=j.error?"?":"–";$("#re").title=j.error?"The folder totals could not be counted: "+j.error:"Reload";if(data)draw();return}}catch{}timer=setTimeout(tick,2000)}tick();load();
</script></html>""".replace("__PUBLIC__", js(PUBLIC)).replace("__BUCKET__", js(BUCKET))

if __name__ == "__main__":
    if not shutil.which("cf"):
        sys.exit("r2-browser: Cloudflare's command-line tool `cf` is not installed")
    try:
        server = ThreadingHTTPServer(("127.0.0.1", PORT), H)
    except OSError as e:
        sys.exit(f"r2-browser: port {PORT}: {e.strerror} (is it running already?)")
    threading.Thread(target=count, daemon=True).start()
    print(f"{BUCKET}: http://127.0.0.1:{PORT} (Ctrl-C ends it)", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
