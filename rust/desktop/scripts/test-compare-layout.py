"""Actual comparison surface: inline selection labels, independent removal and flat toolbar."""
import argparse,functools,http.server,pathlib,threading
from playwright.sync_api import sync_playwright,expect

parser=argparse.ArgumentParser();parser.add_argument("--chromium",required=True,type=pathlib.Path);args=parser.parse_args()
root=pathlib.Path(__file__).resolve().parents[1]/"ui"
class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self,*args):pass
server=http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(Quiet,directory=str(root)))
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
        page=browser.new_page(viewport={"width":1180,"height":850})
        page.goto(f"http://127.0.0.1:{server.server_port}/")
        toolbar=page.locator("#toolbar > button").first
        assert toolbar.evaluate("n=>getComputedStyle(n).backgroundColor")=="rgba(0, 0, 0, 0)"
        page.evaluate("document.querySelector('#toolbar').dataset.pointerActive='true'")
        page.evaluate("window.dispatchEvent(new Event('blur'))")
        assert page.locator("#toolbar").get_attribute("data-pointer-active") is None
        page.evaluate("""async()=>{const {openAnalysisTool}=await import('/views/analysis-tools.js');const {newComparison,captureComparison}=await import('/state/analysis-drafts.js');const {newDraft}=await import('/state/workspace.js');const {translate}=await import('/presentation/strings.js');
          const el=(tag,props={},kids=[])=>{const n=document.createElement(tag);for(const [k,v] of Object.entries(props)){if(k==='text')n.textContent=v;else if(k==='class')n.className=v;else if(k.startsWith('on'))n.addEventListener(k.slice(2),v);else if(['checked','disabled','inert'].includes(k))n[k]=v;else n.setAttribute(k,v)}n.append(...kids);return n};
          const button=(text,onclick,disabled=false)=>el('button',{text,onclick,disabled});
          let p={id:1,nativeId:'one',name:'很長的工作區專案名稱_TEST_111111111111111111111',draft:newDraft()},q={id:2,nativeId:'two',name:'很長的工作區專案名稱_TEST_222222222222222222222',draft:newDraft()};
          const state=newComparison();captureComparison(state,p);captureComparison(state,q);
          window.__released=[];const root=el('div');root.style.position='fixed';root.style.inset='0';root.style.background='var(--bg)';document.body.append(root);
          openAnalysisTool('tool.compare',{projects:[p,q],active:1},p,{comparison:state},{element:el,t:(k,v)=>translate('zh-TW',k,v),button,hostContainer:root,
          adapter:{available:true,release:async id=>window.__released.push(id),compare:async req=>({columns:req.entries.map(e=>({entryId:e.entryId,complete:true,stats:[],skills:[]})),effects:[]})}}); }""")
        expect(page.locator(".compare-inline-field")).to_have_count(2)
        for field in page.locator(".compare-inline-field").all():
            label=field.locator("span").bounding_box();select=field.locator("select").bounding_box()
            assert abs((label["y"]+label["height"]/2)-(select["y"]+select["height"]/2))<2
            assert field.locator("select").get_attribute("title")
        expect(page.locator(".compare-snapshot")).to_have_count(2)
        assert page.get_by_role("button",name="移除選擇",exact=True).count()==0
        page.locator(".compare-snapshot").last.get_by_role("button").click()
        expect(page.locator(".compare-snapshot")).to_have_count(1)
        assert page.evaluate("window.__released")==["two"]
        browser.close()
    print("PASS: aligned inline comparison selectors, long title hints, scoped X removal and inactive toolbar styling")
finally:
    server.shutdown()
