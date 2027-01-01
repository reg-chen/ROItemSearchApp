"""Exercise the actual UI confirmations with test-only host transport."""
import argparse
import functools
import http.server
import pathlib
import threading

from playwright.sync_api import sync_playwright, expect

parser = argparse.ArgumentParser()
parser.add_argument("--chromium", type=pathlib.Path, required=True)
args = parser.parse_args()
ui = pathlib.Path(__file__).resolve().parents[1] / "ui"
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(ui)))
threading.Thread(target=server.serve_forever, daemon=True).start()
try:
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=str(args.chromium), headless=True, args=["--no-sandbox"])
        page = browser.new_page(viewport={"width":1280,"height":850})
        page.goto(f"http://127.0.0.1:{server.server_port}/")
        page.evaluate("""async()=>{const {setNativeHost}=await import('/app.js');const {newDraft}=await import('/state/workspace.js');
          window.__calls=[];window.__allow=false;window.__events={};globalThis.__TAURI__={event:{listen:async(k,fn)=>{window.__events[k]=fn;return ()=>{};}}};let next=0;
          await setNativeHost({status:async()=>({catalogReady:true}),newProject:async()=>({id:'fixture-'+(++next),name:'fixture-'+next,draft:newDraft()}),
            closeProject:async id=>window.__calls.push(['close',id]),
            closeWorkspace:async (req,updateId)=>window.__calls.push(['closeWorkspace',req,updateId]),
            cancelWorkspaceClose:async id=>window.__calls.push(['cancelUpdate',id]),
            workspacePrompt:async(kind,locale)=>{window.__calls.push(['prompt',kind,locale]);return window.__allow;},
            damageBaseline:{restore:async()=>null,save:async source=>{window.__calls.push(['save',source]);return {calculation:{damage:{segments:[]}},syncAvailable:true}}},
            skills:{rows:async()=>[]},choices:async()=>({rows:[],total:0,offset:0}),itemSources:async()=>({items:[],sets:[]}),
            characterStats:async()=>({complete:false}),enchantSlots:async()=>({}),buffChoices:async()=>[]
          });}""")
        page.get_by_role("button",name="＋",exact=True).click()
        expect(page.locator("#projects .project")).to_have_count(2)
        close=page.locator("#projects .project.active .close")
        close.click()
        page.wait_for_function("window.__calls.some(x=>x[0]==='prompt'&&x[1]==='close_tab')")
        expect(page.locator("#projects .project")).to_have_count(2)
        assert page.evaluate("window.__calls.filter(x=>x[0]==='close').length")==0
        page.evaluate("window.__allow=true")
        close.click()
        expect(page.locator("#projects .project")).to_have_count(1)
        page.locator("#tab-damage").click()
        save=page.get_by_role("button",name="儲存比對基準",exact=True)
        page.evaluate("window.__allow=false")
        save.click()
        page.wait_for_function("window.__calls.some(x=>x[0]==='prompt'&&x[1]==='save_baseline')")
        assert page.evaluate("window.__calls.filter(x=>x[0]==='save').length")==0
        page.evaluate("window.__allow=true")
        save.click()
        page.wait_for_function("window.__calls.some(x=>x[0]==='save')")
        expect(page.get_by_role("checkbox",name="連續比對")).to_be_checked()
        source=page.evaluate("window.__calls.find(x=>x[0]==='save')[1]")
        assert set(source["draft"]["selectedBuffs"])=={"custom:a754ffd78b155e0195dd0e08016766c4","custom:15414a5970ce582d87b4b9b47e6b3e4e"}
        assert page.evaluate("window.__calls.filter(x=>x[0]==='prompt').map(x=>x[1])")==["close_tab","close_tab","save_baseline","save_baseline","baseline_saved"]
        page.evaluate("window.__allow=false; window.__events['ro-workspace-close']()")
        page.wait_for_function("window.__calls.some(x=>x[0]==='prompt'&&x[1]==='workspace_close_dirty')")
        assert page.evaluate("window.__calls.filter(x=>x[0]==='closeWorkspace').length")==0
        page.evaluate("window.__allow=false; window.__events['ro-workspace-close']({payload:{updateId:'update-a'}})")
        page.wait_for_function("window.__calls.some(x=>x[0]==='cancelUpdate'&&x[1]==='update-a')")
        assert page.evaluate("window.__calls.filter(x=>x[0]==='closeWorkspace').length")==0
        page.evaluate("window.__allow=true; window.__events['ro-workspace-close']({payload:{updateId:'update-b'}})")
        page.wait_for_function("window.__calls.some(x=>x[0]==='closeWorkspace'&&x[2]==='update-b')")
        assert page.evaluate("window.__calls.find(x=>x[0]==='closeWorkspace')[1].projects.length")==1
        browser.close()
    print("PASS: native IPC confirmation routes for cancelled/confirmed tab close, unsaved app close, baseline confirmation, exact maximum buffs, success prompt and continuous comparison")
finally:
    server.shutdown()
