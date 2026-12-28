"""Live Chromium QA for the real native Lapine editor service."""
import argparse
import functools
import http.server
import json
import pathlib
import shutil
import subprocess
import tempfile
import threading
from playwright.sync_api import sync_playwright

p=argparse.ArgumentParser()
p.add_argument("harness",type=pathlib.Path)
p.add_argument("--data",required=True,type=pathlib.Path)
p.add_argument("--chromium",required=True,type=pathlib.Path)
p.add_argument("--screenshots",type=pathlib.Path)
a=p.parse_args()
ui=pathlib.Path(__file__).resolve().parents[1]/"ui"
temp=pathlib.Path(tempfile.mkdtemp(prefix="ro-lapine-live-"))
overlay=temp/"lapine-overlay.json"
shutil.copytree(ui,temp/"ui",dirs_exist_ok=True)
(temp/"index.html").write_text("""<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="/ui/presentation/style.css"><link rel="stylesheet" href="/ui/presentation/lapine-probability-editor.css">
<button id="open">Open editor</button><script type="module" src="/start.js"></script>""",encoding="utf-8")
(temp/"start.js").write_text(r"""import {openLapineProbabilityEditor} from '/ui/views/lapine-probability-editor.js';
import {lapineProbabilityZhTW} from '/ui/presentation/locales/lapine-probability-editor.js';
function element(tag,props={},children=[]){const el=document.createElement(tag);for(const [key,val] of Object.entries(props)){if(key==='text')el.textContent=val;else if(key==='class')el.className=val;else if(key.startsWith('on'))el.addEventListener(key.slice(2),val);else if(key==='disabled'||key==='checked')el[key]=val;else if(key==='value')el.value=val;else el.setAttribute(key,val);}el.append(...children);return el;}
const button=(label,action,disabled=false)=>element('button',{type:'button',text:label,onclick:action,disabled});
const t=(key,params={})=>(lapineProbabilityZhTW[key]??(key==='save'?'儲存':key)).replace(/\{([A-Za-z]+)\}/g,(_,k)=>params[k]??'');
const adapter={profile:(targetId,routeId)=>window.rustInvoke('lapine_profile',{targetId,routeId}),preview:(targetId,routeId,key,profile)=>window.rustInvoke('probability_preview',{targetId,routeId,key,profile}),save:(targetId,routeId,key,profile,confirmOverflow)=>window.rustInvoke('lapine_save',{targetId,routeId,key,profile,confirmOverflow})};
window.results=[];
document.querySelector('#open').onclick=async()=>window.results.push(await openLapineProbabilityEditor({element,t,button,adapter,targetId:'450355',routeId:'lapine:Magic_of_Cruel_Wounds'}));
""",encoding="utf-8")
handler=functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(temp))
server=http.server.ThreadingHTTPServer(("127.0.0.1",0),handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
proc=subprocess.Popen([str(a.harness.resolve()),str(a.data.resolve()),str(overlay)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
calls=[]
def invoke(command,args):
    proc.stdin.write(json.dumps({"command":command,"args":args},ensure_ascii=False)+"\n");proc.stdin.flush()
    row=json.loads(proc.stdout.readline())
    calls.append((command,args,row))
    if "error" in row: raise RuntimeError(row["error"])
    return row["ok"]
try:
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=str(a.chromium),headless=True,args=["--no-sandbox"])
        page=browser.new_page(viewport={"width":1340,"height":850},color_scheme="light")
        errors=[];page.on("pageerror",lambda error:errors.append(str(error)))
        confirmations=[];allow=[True]
        def confirmation(dialog):
            confirmations.append(dialog.message)
            dialog.accept() if allow[0] else dialog.dismiss()
        page.on("dialog",confirmation)
        page.expose_function("rustInvoke",invoke)
        page.goto(f"http://127.0.0.1:{server.server_port}")
        def open_editor():
            page.locator("#open").click()
            page.get_by_role("button",name="新增群組").wait_for(timeout=60000)
        open_editor()
        original=next(r["ok"] for c,_,r in calls if c=="lapine_profile")
        assert original["key"]=="Magic_of_Cruel_Wounds"
        page.get_by_role("button",name="新增群組").click()
        group=page.locator(".lapine-group-tabs [aria-selected='true']").inner_text()
        page.get_by_role("button",name="新增列").click()
        row=page.locator(".lapine-row-table tbody tr").last
        row.get_by_role("combobox",name="EnumVAR 代碼").fill("VAR_MAXHPAMOUNT")
        row.get_by_role("spinbutton",name="最小值").fill("1000")
        row.get_by_role("spinbutton",name="最大值").fill("1500")
        row.get_by_role("textbox",name="離散值").fill("1000,1500")
        row.get_by_role("spinbutton",name="組內機率 (%)").fill("77.3")
        row.get_by_role("textbox",name="備註").fill("UI test")
        page.wait_for_function("document.querySelector('.lapine-group-total').textContent.includes('77.3')")
        assert not overlay.exists(), "Editing preview must not save"
        if a.screenshots:
            a.screenshots.mkdir(parents=True,exist_ok=True)
            page.screenshot(path=str(a.screenshots/"lapine-editor-light.png"))
            page.emulate_media(color_scheme="dark")
            page.screenshot(path=str(a.screenshots/"lapine-editor-dark.png"))
        page.get_by_role("button",name="儲存",exact=True).click()
        page.wait_for_function("window.results.length===1")
        assert page.evaluate("window.results")==[True]
        initial_bytes=overlay.read_bytes()
        saved=json.loads(initial_bytes)
        current=saved["tables"][original["key"]]
        assert any(r["group"]==group and r["option_code"]=="VAR_MAXHPAMOUNT" and r["value_choices"]==[1000,1500] and r["probability"]==77.3 for r in current["rows"])
        # Cancel has no persistent side effect.
        open_editor()
        page.get_by_role("textbox",name="機率表名稱").fill("will not save")
        page.get_by_role("button",name="取消",exact=True).click()
        page.wait_for_function("window.results.length===2")
        assert page.evaluate("window.results")==[True,False]
        assert overlay.read_bytes()==initial_bytes
        # Native overflow must require explicit confirmation. No client weight math.
        open_editor()
        page.get_by_role("tab",name=group,exact=True).click()
        page.get_by_role("button",name="新增列").click()
        row=page.locator(".lapine-row-table tbody tr").last
        row.get_by_role("combobox",name="EnumVAR 代碼").fill("VAR_MAXHPAMOUNT")
        row.get_by_role("spinbutton",name="最小值").fill("500")
        row.get_by_role("spinbutton",name="最大值").fill("500")
        row.get_by_role("spinbutton",name="組內機率 (%)").fill("60")
        page.wait_for_function("document.querySelector('.lapine-group-total').classList.contains('invalid')")
        allow[0]=False
        previous=len(confirmations)
        page.get_by_role("button",name="儲存",exact=True).click()
        page.wait_for_function("!Array.from(document.querySelectorAll('button')).find(b=>b.textContent==='儲存').disabled")
        assert len(confirmations)>previous and overlay.read_bytes()==initial_bytes
        allow[0]=True
        page.get_by_role("button",name="儲存",exact=True).click()
        page.wait_for_function("window.results.length===3")
        assert page.evaluate("window.results")==[True,False,True]
        assert overlay.read_bytes()!=initial_bytes
        assert any(c=="lapine_save" and x.get("confirmOverflow") is True for c,x,_ in calls)
        assert not errors,errors
        print("PASS native metadata, preview, group/option creation, save, cancel, overflow decline/confirm")
        browser.close()
finally:
    server.shutdown();proc.terminate();proc.wait(timeout=10)
