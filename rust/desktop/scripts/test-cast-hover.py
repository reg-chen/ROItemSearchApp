"""Actual themed cast tooltip; canonical Core fields are validated in cast_projection.rs."""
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
        page=browser.new_page(viewport={"width":1280,"height":850})
        page.goto(f"http://127.0.0.1:{server.server_port}/")
        page.evaluate("""async()=>{const {paintCastStatus}=await import('/views/cast-status.js');const {translate}=await import('/presentation/strings.js');
        const root=document.createElement('div');root.id='test-cast';root.style='position:fixed;z-index:500;top:30px;left:40px;width:420px;background:var(--bg)';document.body.append(root);
        const element=(tag,props={},children=[])=>{let n=document.createElement(tag);for(const [k,v] of Object.entries(props)){if(k==='text')n.textContent=v;else if(k==='class')n.className=v;else n.setAttribute(k,v)}n.append(...children);return n};
        const entry={data:{complete:true,castInfo:{noCast:{totalDex:'184',intPart:'77',score:'261',target:'265',reached:false,neededDex:'4',neededInt:'8'},aspd:{rounded:195.182,attacksPerSecond:7.14},timing:{fixedMs:0,fixedBaseMs:1000,fixedFlatDeltaMs:-1000,fixedPercentDelta:-50,variableEquipmentPercentDelta:-100,globalPostPercentDelta:-83,variableMs:0,variableBaseMs:500,globalPostMs:85,globalPostBaseMs:500,cooldownMs:300,cooldownBaseMs:500,cooldownFlatDeltaMs:-200,castTotalMs:0}}}};
        window.__paint=mode=>paintCastStatus(root,entry,mode,{element,t:(k,v)=>translate('zh-TW',k,v)});window.__paint('text');}""")
        root=page.locator("#test-cast")
        assert root.locator(".cast-text-timing-cell").count()==4
        assert "裝備變詠" not in root.inner_text()
        tip=page.locator("#effect-detail-tooltip")
        root.locator(".cast-text-timing-cell").nth(0).hover()
        expect(tip).to_contain_text("固詠: -1s / -50%")
        root.locator(".cast-text-timing-cell").nth(1).hover()
        expect(tip).to_contain_text("裝備變詠: -100%")
        root.locator(".cast-text-timing-cell").nth(2).hover()
        expect(tip).to_contain_text("共延: -83%")
        root.locator(".cast-text-timing-cell").nth(3).hover()
        expect(tip).to_contain_text("技能冷卻: -0.2s")
        page.evaluate("window.__paint('bar')")
        root.locator(".cast-no-cast").hover()
        expect(tip).to_contain_text("裝備變詠: -100%")
        expect(tip).to_contain_text("共延: -83%")
        browser.close()
    print("PASS: both modes retain original layout; themed hover shows actual signed cast/delay fields")
finally:
    server.shutdown()
