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
contexts={"about":about,"diagnostic":diagnostic,"preferences":{"kind":"preferences"},"log":{"kind":"log","log":{"projectId":1,"projectName":"Log fixture","calculationComplete":True,"snapshotCurrent":True,"metadata":{},"warnings":["Warning "+str(i) for i in range(100)],"issues":[{"code":"fixture"}],"history":[]}}}
preference={"active":"divine_pride","divine_pride":{"configured":True,"remembered":True},"ragnaplace":{"configured":False,"remembered":False}}
active={"kind":"about"}
def invoke(command,arguments):
    calls.append((command,arguments))
    if command=="host_status":return {"catalogReady":True,"legacyCatalogReady":True}
    if command=="tool_window_open":active["kind"]=arguments["kind"];return True
    if command=="tool_window_context":return contexts[active["kind"]]
    if command=="divine_pride_preferences":
        provider=arguments.get("provider") or "divine_pride"
        if arguments["action"]=="save": preference[provider].update(configured=True,remembered=bool(arguments["remember"]))
        elif arguments["action"]=="clear": preference[provider].update(configured=False,remembered=False)
        elif arguments["action"]=="select": preference["active"]=provider
        return dict(preference)
    if command=="divine_pride_config":return True
    if command=="monster_window_context":return {"token":1,"scope":{"targetId":None}}
    if command=="monster_window_submit":return None
    if command=="monster_window_search":return {"rows":[],"navigation":True}
    if command=="monster_window_presets":return []
    if command=="monster_window_drops":
        return {"source":"local","fetchedAt":None,"saveError":None,"report":{"monsterId":int(arguments["id"]),"provider":"divine_pride","ordinaryReported":True,"mvpReported":True,"mapReported":True,"unresolved":0,"rows":[{"itemId":"501","name":"紅色藥水","kind":"normal","chancePercent":5.0,"minQuantity":None,"maxQuantity":None,"mapCode":None,"mapName":None}]}}
    if command=="monster_window_lookup":
        if arguments.get("id")=="22371":return {"source":"ragnaplace_live","partial":{"monster_id":22371,"name":"被侵蝕的坦","level":275,"size_id":1,"element_id":0},"reason":"missing class"}
        if preference["active"]=="ragnaplace":
            return {"source":"ragnaplace_live","classSource":"local","fetchedAt":None,"monster":{"monster_id":21981,"name":"終極拉斯甘德","level":215,"size_id":2,"element_id":5,"element_lv":4,"race_id":1,"class_id":1,"def_before":161,"def_after":527,"mdef_before":86,"mdef_after":286,"res":424,"mres":321,"monster_LUK":1070,"monster_f_atk":327,"monster_c_atk":None,"monster_f_matk":327,"monster_c_matk":None,"monster_base_atk":20380,"monster_base_matk":7313}}
        raise RuntimeError("Divine Pride API key not configured for this session")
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
    assert child.locator("pre[data-selectable-output]").first.evaluate("e=>getComputedStyle(e).userSelect")=="text"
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
    assert not any(c=="monster_window_drops" for c,_ in calls)
    monster.get_by_role("button",name="取得掉落物",exact=True).click()
    expect(monster.locator(".monster-drop-pane")).to_contain_text("5%")
    monster.get_by_role("button",name="紅色藥水 (#501)",exact=True).click()
    assert any(c=="item_reference_open" and a["id"]=="501" for c,a in calls)
    monster.get_by_role("button",name="敵方編輯器",exact=True).click()
    expect(monster.get_by_label("前 DEF",exact=True)).to_be_visible()
    expect(monster.locator(".notice")).to_be_hidden()
    assert any(c=="monster_window_mode" and a["mode"]=="edit" for c,a in calls)
    monster.get_by_label("前 DEF",exact=True).fill("123")
    monster.get_by_label("怪物 LUK（選填）",exact=True).fill("25")
    monster.get_by_role("button",name="套用到主畫面",exact=True).click()
    submitted=next(a for c,a in reversed(calls) if c=="monster_window_submit")
    assert submitted["id"] is None and submitted["manual"]["defc"]==123
    assert submitted["manual"]["monster_luk"]==25 and submitted["manual"]["enemy_luck"]==25
    partial=context.new_page();setup(partial);partial.goto(url+"/monster-window.html")
    partial.get_by_role("textbox",name="怪物 ID",exact=True).fill("22371")
    partial.get_by_role("button",name="查詢資料（先快取）",exact=True).click()
    expect(partial.locator(".monster-snapshot")).to_contain_text("275")
    expect(partial.locator(".notice")).to_contain_text("資料不完整")
    expect(partial.get_by_role("button",name="套用到主畫面",exact=True)).to_be_disabled()
    snapshot=partial.locator(".monster-snapshot")
    input_cell=lambda key:snapshot.locator(f'[data-target-field="{key}"]')
    # Click the DATA cell itself. Keep the lookup tab visible and edit in place.
    for key,value in {"element_lv":"1","race":"0","class":"0","defc":"50","def":"100","mdefc":"20","mdef":"0","res":"0","mres":"0","enemy_luck":"0"}.items():
        cell=input_cell(key)
        cell.get_by_role("button").click()
        if key in ("race","class"):cell.locator("select").select_option(value)
        else:cell.locator("input").fill(value)
        expect(snapshot).to_be_visible()
    expect(partial.get_by_role("button",name="套用到主畫面",exact=True)).to_be_enabled()
    partial.get_by_role("button",name="套用到主畫面",exact=True).click()
    submitted=next(a for c,a in reversed(calls) if c=="monster_window_submit")
    assert submitted["id"] is None and submitted["detach"] is True
    assert submitted["manual"]["defc"]==50 and submitted["manual"]["def"]==100
    # Actual preferences entry point: separate surface, no title/close clone,
    # credential status cannot disclose an old key, new key cleared on save.
    main.locator("summary",has_text="設定").click()
    main.get_by_role("button",name="偏好設定",exact=True).click()
    assert active["kind"]=="preferences"
    assert main.locator("dialog[open]").count()==0
    assert not any(c=="divine_pride_preferences" for c,_ in calls)
    preferences=context.new_page();setup(preferences);preferences.goto(url+"/tool-window.html")
    expect(preferences.locator("section.native-tool-surface.preferences-dialog")).to_be_visible()
    expect(preferences.get_by_role("status").first).to_contain_text("已設定 API Key")
    assert preferences.locator("label").first.evaluate("e=>getComputedStyle(e).userSelect")=="none"
    assert preferences.locator("input[type=password]").first.evaluate("e=>getComputedStyle(e).userSelect")=="text"
    assert preferences.get_by_role("button",name="儲存",exact=True).first.evaluate("e=>getComputedStyle(e).userSelect")=="none"
    assert preferences.locator("h2").count()==0
    assert preferences.locator(".preferences-error").is_hidden()
    assert preferences.locator(".preferences-notes p").first.evaluate("e=>getComputedStyle(e).marginTop==='0px' && getComputedStyle(e).marginBottom==='0px'")
    assert preferences.locator(".api-preference-section .check").first.evaluate("e=>getComputedStyle(e).marginTop==='0px' && getComputedStyle(e).marginBottom==='0px'")
    assert preferences.get_by_role("button",name="關閉",exact=True).count()==0
    password=preferences.locator("input[type=password]").first
    expect(password).to_have_value("")
    password.fill("synthetic-test-only")
    preferences.locator("input[type=checkbox]").first.uncheck()
    preferences.get_by_role("button",name="儲存",exact=True).first.click()
    expect(password).to_have_value("")
    expect(preferences.get_by_role("status").first).not_to_contain_text("已安全儲存")
    assert any(c=="divine_pride_preferences" and a.get("action")=="save" and a["key"]=="synthetic-test-only" and a["remember"] is False for c,a in calls)
    preferences.locator("input[type=password]").nth(1).fill("ragna-test-only")
    preferences.locator("input[type=checkbox]").nth(1).check()
    preferences.get_by_role("button",name="儲存",exact=True).nth(1).click()
    expect(preferences.locator("input[type=password]").nth(1)).to_have_value("")
    expect(preferences.get_by_role("status").nth(1)).to_contain_text("已安全儲存")
    preferences.get_by_role("combobox",name="線上資料來源").select_option("ragnaplace")
    expect(preferences.get_by_role("combobox",name="線上資料來源")).to_have_value("ragnaplace")
    assert preference["divine_pride"]["configured"] and preference["ragnaplace"]["configured"]
    assert preference["ragnaplace"]["remembered"] and not preference["divine_pride"]["remembered"]
    expect(preferences.get_by_role("combobox",name="線上資料來源")).to_be_enabled()
    assert preference["active"]=="ragnaplace"
    assert preferences.get_by_role("combobox",name="線上資料來源").evaluate('e=>!CSS.supports("appearance","base-select") || (getComputedStyle(e).appearance==="base-select" && getComputedStyle(e,"::picker(select)").borderRadius==="7px")')
    preferences.close()
    monster.close()
    monster=context.new_page();setup(monster);monster.goto(url+"/monster-window.html")
    monster.get_by_role("textbox",name="怪物 ID",exact=True).fill("21981")
    monster.get_by_role("button",name="重新向 API 查詢",exact=True).click()
    expect(monster.locator(".monster-snapshot")).to_contain_text("階級由相符的本機台服資料補足")
    expect(monster.get_by_role("row",name="基礎 ATK 20380",exact=True)).to_be_visible()
    assert monster.locator(".monster-snapshot tr").filter(has_text="—").count()==2
    expect(monster.get_by_role("button",name="套用到主畫面",exact=True)).to_be_enabled()
    monster.get_by_role("button",name="開啟目前資料庫連結",exact=True).click()
    assert any(c=="monster_window_link" and a.get("provider")=="ragnaplace" for c,a in calls)
    active["kind"]="log"
    log=context.new_page();setup(log);log.goto(url+"/tool-window.html")
    expect(log.locator(".log-scroll")).to_contain_text("Warning 99")
    assert log.locator(".log-scroll").evaluate("e=>e.scrollHeight>e.clientHeight && getComputedStyle(e).overflowY==='auto'")
    assert log.locator("details[data-log-section=preservation]").evaluate("e=>!e.open")
    log.locator(".log-scroll").evaluate("e=>e.scrollTop=e.scrollHeight")
    assert log.locator(".log-scroll").evaluate("e=>e.scrollTop>0")
    expect(log.locator(".log-controls")).to_be_in_viewport()
    log.close()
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
