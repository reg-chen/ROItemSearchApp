"""Actual editor entry-point regression for the scoped random-option tool.
The verified source route is mocked here; Rust owns roll probability and legality.
"""
import argparse, functools, http.server, pathlib, threading
from playwright.sync_api import sync_playwright, expect

parser=argparse.ArgumentParser()
parser.add_argument("--chromium",required=True,type=pathlib.Path)
args=parser.parse_args()
root=pathlib.Path(__file__).resolve().parents[1]/"ui"
class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self,*args): pass
server=http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(Quiet,directory=str(root)))
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
        page=browser.new_page(viewport={"width":1280,"height":850})
        page.goto(f"http://127.0.0.1:{server.server_port}/")
        page.evaluate("""async()=>{const {setNativeHost}=await import('/app.js');const {newDraft,emptyEquipment}=await import('/state/workspace.js');
          const draft=newDraft();draft.equipment[30]={...emptyEquipment(),itemId:'24728',note:'ManualNote()'};draft.equipment[31]={...emptyEquipment(),itemId:'99999'};
          window.__calls=[];window.__events={};globalThis.__TAURI__={event:{listen:async(k,cb)=>{window.__events[k]=cb;return()=>{};}}};
          await setNativeHost({status:async()=>({catalogReady:true}),newProject:async()=>({id:'fixture',name:'fixture',draft}),
            query:{targets:async()=>[],detail:async()=>({}),routes:async req=>req.targetId==='24728'?[{id:'lapine:MajorAutoSpell_Up',label:'fixture'}]:[{id:'reform:1',label:'not a Lapine target'}]},
            queryWindow:{open:async(kind,token,scope,lapineScope)=>window.__calls.push({kind,token,scope,lapineScope}),
            apply:async(token,d)=>{const scope=window.__calls.at(-1).lapineScope;const next=structuredClone(d);next.equipment[30].note='ManualNote()\\nSyntheticEffect()';
              return {lapinePatch:{...scope,generatedLines:['SyntheticEffect()'],draft:next},outcome:{attempts:[]}}},
            finish:async(token,ok)=>window.__applied=ok},choices:async()=>({rows:[],total:0,offset:0}),itemSources:async()=>({items:[],sets:[]}),
            characterStats:async()=>({complete:false}),enchantSlots:async()=>({}),buffChoices:async()=>[]});}""")
        page.locator("#tab-equipment").click()
        button=page.locator("#equip-30").get_by_role("button",name="附加能力附魔工具")
        expect(button).to_be_visible()
        assert page.locator("#equip-31").get_by_role("button",name="附加能力附魔工具").count()==0
        button.click()
        scope=page.evaluate("window.__calls.at(-1).lapineScope")
        assert scope=={"sessionId":"fixture","slot":30,"hostId":"24728","expectedNote":"ManualNote()","previousLines":[]}
        page.evaluate("window.__events['ro-query-selection']({payload:window.__calls.at(-1).token})")
        page.wait_for_function("window.__applied===true")
        button.click()
        scope=page.evaluate("window.__calls.at(-1).lapineScope")
        assert scope["slot"]==30 and scope["hostId"]=="24728"
        assert scope["expectedNote"]=="ManualNote()\nSyntheticEffect()" and scope["previousLines"]==["SyntheticEffect()"]
        browser.close()
    print("PASS: per-equipment Lapine button opens exact source slot, excludes reform-only items, applies verified patch, preserves generated tail across reopening")
finally:
    server.shutdown()
