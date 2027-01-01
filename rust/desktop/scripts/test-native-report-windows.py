"""Browser verification of the actual bundled entry points with a scoped mock IPC.

Windows titlebar/chooser ownership still requires the native acceptance test.
"""
import argparse, functools, http.server, pathlib, threading
from playwright.sync_api import sync_playwright, expect

root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("--chromium",type=pathlib.Path,required=True)
args=parser.parse_args()
class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self,*args): pass
server=http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(Quiet,directory=str(root/"rust/desktop/ui")))
threading.Thread(target=server.serve_forever,daemon=True).start()
url=f"http://127.0.0.1:{server.server_port}"
about={"kind":"about","about":{"version":"TEST-ONLY","projectLicense":"License text <b>not markup</b>","thirdPartyLicenses":None,"thirdPartyError":"test notice missing"}}
diagnostic={"kind":"diagnostic","diagnostic":{"readOnly":True,"blockers":[{"field":"head","category":"fixture_reason","candidates":["123"],"detail":"test detail"}],"migrationCorrections":[{"field":"slot","from":"left","to":"right","reason":"fixture_correction"}]}}
calls=[]
contexts={"about":about,"diagnostic":diagnostic,"preferences":{"kind":"preferences"}}
preference={"configured":True,"remembered":True}
active={"kind":"about"}
def invoke(command,arguments):
    calls.append((command,arguments))
    if command=="host_status":return {"catalogReady":True,"legacyCatalogReady":True}
    if command=="tool_window_open":active["kind"]=arguments["kind"];return True
    if command=="tool_window_context":return contexts[active["kind"]]
    if command=="divine_pride_preferences":
        if arguments["action"]=="save": preference.update(configured=True,remembered=bool(arguments["remember"]))
        elif arguments["action"]=="clear": preference.update(configured=False,remembered=False)
        return dict(preference)
    if command=="divine_pride_config":return True
    if command=="monster_window_context":return {"token":1,"scope":{"targetId":None}}
    if command=="monster_window_search":return {"rows":[],"navigation":True}
    if command=="monster_window_presets":return []
    if command=="monster_window_lookup":raise RuntimeError("Divine Pride API key not configured for this session")
    return None
def setup(page):
    page.expose_function("rustInvoke",invoke)
    page.add_init_script("""globalThis.__listeners={};
globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async(name,callback)=>{globalThis.__listeners[name]=callback;return()=>{};}}};""")
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
    context=browser.new_context(viewport={"width":1280,"height":850},color_scheme="dark")
    main=context.new_page();main.set_default_timeout(10000);setup(main);main.goto(url+"/")
    main.get_by_role("button",name="關於",exact=True).click()
    assert calls[-1][0]=="tool_window_open" and active["kind"]=="about"
    assert main.locator("dialog[open]").count()==0
    child=context.new_page();setup(child);child.goto(url+"/tool-window.html")
    expect(child.locator("section.native-tool-surface h3")).to_contain_text("TEST-ONLY")
    assert child.locator("dialog").count()==0
    assert child.locator(".analysis-head").count()==0
    assert child.get_by_role("button",name="關閉",exact=True).count()==0
    child.locator("summary",has_text="第三方").click()
    expect(child.locator(".about-license").last).to_contain_text("test notice missing")
    assert child.locator(".about-license").first.text_content()=="License text <b>not markup</b>"
    assert child.locator(".about-license b").count()==0
    assert child.locator("html").get_attribute("data-theme")=="dark"
    expect(child.locator("[data-selectable-output]").last).to_have_attribute("tabindex","0")
    assert any(c=="tool_window_ready" and a.get("locale")=="zh-TW" for c,a in calls)
    # Diagnostic is launched from the existing editor menu, not from a
    # renderer-side file/session reader, and report replacement is event driven.
    # The file-menu label is translated; Debug also has the same entry.
    main.locator("#toolbar summary",has_text="偵錯").click()
    main.get_by_role("button",name="舊版專案診斷",exact=True).click()
    assert active["kind"]=="diagnostic"
    assert main.locator("dialog[open]").count()==0
    assert not any(c in ("desktop_about","project_diagnose") for c,_ in calls)
    report=context.new_page();setup(report);report.goto(url+"/tool-window.html")
    expect(report.locator("table").first).to_contain_text("test detail")
    expect(report.locator("table").last).to_contain_text("fixture_correction")
    assert report.get_by_role("button",name="關閉",exact=True).count()==0
    assert report.locator("dialog").count()==0
    assert report.locator(".analysis-head").count()==0
    contexts["diagnostic"]={"kind":"diagnostic","diagnostic":{"readOnly":True,"blockers":[{"field":"head2","category":"fixture_new","candidates":[],"detail":"second report"}],"migrationCorrections":[]}}
    report.evaluate("globalThis.__listeners['ro-tool-context']({payload:null})")
    expect(report.locator("table")).to_contain_text("second report")
    assert report.get_by_text("test detail",exact=True).count()==0
    # The monster tool no longer has an API credential field, import or
    # reset UI. Missing-key feedback points to the global main Preferences.
    monster=context.new_page();setup(monster);monster.goto(url+"/monster-window.html")
    expect(monster.locator("section.native-tool-surface")).to_be_visible()
    assert monster.locator(".analysis-head").count()==0
    assert monster.locator("input[type=password]").count()==0
    assert monster.get_by_role("button",name="關閉",exact=True).count()==0
    assert monster.get_by_role("button",name="設定 Key",exact=True).count()==0
    monster.get_by_role("textbox",name="怪物 ID",exact=True).fill("1036")
    monster.get_by_role("button",name="查詢資料（先快取）",exact=True).click()
    expect(monster.locator(".notice")).to_contain_text("偏好設定")
    assert not any(c in ("divine_pride_key","divine_pride_config") for c,_ in calls)
    # Actual preferences entry point: separate surface, no title/close clone,
    # credential status cannot disclose an old key, new key cleared on save.
    main.locator("summary",has_text="設定").click()
    main.get_by_role("button",name="偏好設定",exact=True).click()
    assert active["kind"]=="preferences"
    assert main.locator("dialog[open]").count()==0
    assert not any(c=="divine_pride_preferences" for c,_ in calls)
    preferences=context.new_page();setup(preferences);preferences.goto(url+"/tool-window.html")
    expect(preferences.locator("section.native-tool-surface.preferences-dialog")).to_be_visible()
    expect(preferences.get_by_role("status")).to_contain_text("已設定 API Key")
    assert preferences.locator("h2").count()==0
    assert preferences.get_by_role("button",name="關閉",exact=True).count()==0
    password=preferences.locator("input[type=password]")
    expect(password).to_have_value("")
    password.fill("synthetic-test-only")
    preferences.locator("input[type=checkbox]").uncheck()
    preferences.get_by_role("button",name="儲存",exact=True).click()
    expect(password).to_have_value("")
    assert any(c=="divine_pride_preferences" and a.get("action")=="save" and a["key"]=="synthetic-test-only" and a["remember"] is False for c,a in calls)
    preferences.close()
    # Browser/modal fallback still has a close button; actual native child
    # has only the OS titlebar close control.
    report.evaluate("""async()=>{
      const {openAboutReport}=await import('/views/report-tools.js');
      const element=(tag,props={},children=[])=>{const n=document.createElement(tag);for(const [k,v] of Object.entries(props)){if(k==='text')n.textContent=v;else if(k==='class')n.className=v;else n.setAttribute(k,v);}n.append(...children);return n;};
      const button=(text,action)=>{const b=element('button',{text});b.onclick=action;return b;};
      openAboutReport({version:'fallback',projectLicense:'test'}, {element,button,t:k=>k});
    }""")
    fallback=report.locator("dialog[open]")
    expect(fallback).to_be_visible()
    fallback.get_by_role("button",name="tool.close",exact=True).click()
    expect(fallback).to_have_count(0)
    browser.close()
server.shutdown()
print("PASS: native about and diagnostic launch, themed read-only content, report refresh, no duplicate native title/close, scoped native preferences and cleared key, no monster credential fields, modal fallback close")
