"""Live Chromium function editor regression against the actual Rust host service.
   A harness executable must accept {command,args} JSON lines on stdin and reply
   {ok:...} or {error:"..."}. No metadata or validation is mocked by this test.
"""
import argparse
import functools
import http.server
import json
import pathlib
import re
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
temp=pathlib.Path(tempfile.mkdtemp(prefix="ro-function-live-"))
# Serve only known app assets and a focused entrypoint, not the repository.
shutil.copytree(ui,temp/"ui",dirs_exist_ok=True)
(temp/"index.html").write_text("""<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="/ui/presentation/style.css"><link rel="stylesheet" href="/ui/presentation/workspace.css"><link rel="stylesheet" href="/ui/presentation/function-editor.css">
<style>body{min-width:0}.panel-body{width:100%;height:100vh}</style><div class="panel-body" data-tab="function" id="panel"></div><script type="module" src="/start.js"></script>""",encoding="utf-8")
(temp/"start.js").write_text(r"""import {functionEditorView,createFunctionEditorSession} from '/ui/views/function-editor.js';
import {functionEditorZhTW} from '/ui/presentation/locales/function-editor.js';
function element(tag,props={},children=[]){const el=document.createElement(tag);for(const [key,val] of Object.entries(props)){if(key==='text')el.textContent=val;else if(key==='class')el.className=val;else if(key.startsWith('on'))el.addEventListener(key.slice(2),val);else if(key==='disabled'||key==='checked')el[key]=val;else if(key==='value')el.value=val;else el.setAttribute(key,val);}el.append(...children);return el;}
const button=(label,action,disabled=false)=>element('button',{text:label,onclick:action,disabled});
const t=(key,params={})=>(functionEditorZhTW[key]??(key==='clear'?'清空':key)).replace(/\{([A-Za-z]+)\}/g,(_,k)=>params[k]??'');
window.current=true;window.applied=[];
const session=createFunctionEditorSession('');
const adapter={catalog:()=>window.rustInvoke('function_catalog',{}),generate:(id,args)=>window.rustInvoke('function_generate',{id,args}),preview:source=>window.rustInvoke('function_preview',{source})};
document.querySelector('#panel').append(...functionEditorView({element,t,button,adapter,session,slotLabel:'頭上',source:'',onApply:s=>{window.applied.push(s);return true;},onClear:()=>{window.applied.push('');return true;},isCurrent:()=>window.current}));
""",encoding="utf-8")
handler=functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(temp))
server=http.server.ThreadingHTTPServer(("127.0.0.1",0),handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
proc=subprocess.Popen([str(a.harness.resolve()),str(a.data.resolve())],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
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
        page=browser.new_page(viewport={"width":620,"height":780},color_scheme="light")
        errors=[];page.on("pageerror",lambda error:errors.append(str(error)))
        page.expose_function("rustInvoke",invoke)
        page.goto(f"http://127.0.0.1:{server.server_port}")
        choice=page.get_by_role("combobox",name="函數",exact=True)
        choice.locator("option[value='AddExtParam']").wait_for(state="attached",timeout=60000)
        choice.select_option("AddExtParam")
        page.locator(".function-args select").select_option("41")
        page.locator(".function-args input[type='number']").fill("7")
        page.get_by_role("button",name="產生語法").click()
        page.get_by_role("button",name="套用至詞條").wait_for(timeout=30000)
        source=page.get_by_role("textbox",name="產生的語法")
        page.wait_for_function("document.querySelector('.function-source').value.includes('AddExtParam')")
        page.wait_for_function("!Array.from(document.querySelectorAll('button')).find(b=>b.textContent==='套用至詞條').disabled")
        assert page.evaluate("window.applied")==[], "Generate must not alter active project"
        assert any(c=="function_preview" and r.get("ok",{}).get("valid") for c,_,r in calls)
        page.get_by_role("button",name="套用至詞條").click()
        page.wait_for_function("window.applied.length===1")
        assert page.evaluate("window.applied")[0]==source.input_value()
        if a.screenshots:
            a.screenshots.mkdir(parents=True,exist_ok=True)
            page.screenshot(path=str(a.screenshots/"function-editor-light.png"))
            page.emulate_media(color_scheme="dark")
            page.screenshot(path=str(a.screenshots/"function-editor-dark.png"))
        # The same source editor must support completion without the Generate button.
        source.fill("")
        source.press_sequentially("ExtParam")
        popup=page.locator(".function-completion")
        popup.get_by_role("option",name="AddExtParam(1, 能力, n)",exact=False).click()
        assert source.input_value()=="AddExtParam(1, 能力, n)"
        assert page.evaluate("document.querySelector('.function-source').value.substring(document.querySelector('.function-source').selectionStart,document.querySelector('.function-source').selectionEnd)")=="能力"
        source.press_sequentially("ATK")
        popup.get_by_role("option",name="41 = ATK",exact=True).click()
        assert source.input_value()=="AddExtParam(1, 41, n)"
        source.press_sequentially("7")
        source.press("Enter")
        assert source.input_value()=="AddExtParam(1, 41, 7)\n"
        source.press_sequentially("if")
        popup.get_by_role("option",name=re.compile(r"^if 條件 then")).click()
        popup.get_by_role("option",name="get(11) — BaseLv",exact=True).click()
        popup.get_by_role("option",name=">= —",exact=False).click()
        assert "if get(11) >=  then" in source.input_value()
        source.press_sequentially("100")
        source.fill("if malformed")
        page.wait_for_function("Array.from(document.querySelectorAll('button')).find(b=>b.textContent==='套用至詞條').disabled")
        page.wait_for_function("document.querySelector('.function-editor-status').classList.contains('invalid')")
        assert len(page.evaluate("window.applied"))==1
        assert not errors,errors
        print("PASS actual function metadata, native generation and preview, explicit apply, invalid-source rejection")
        browser.close()
finally:
    server.shutdown();proc.terminate();proc.wait(timeout=10)
