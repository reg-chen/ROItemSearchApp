"""Verify actual workspace geometry with the real command metadata.
Only host startup/catalog data are supplied by a local test fixture; no
calculation, project mutation or native validation is tested here."""
import argparse
import functools
import http.server
import json
import pathlib
import threading
from playwright.sync_api import sync_playwright

parser = argparse.ArgumentParser()
parser.add_argument("--chromium", type=pathlib.Path, required=True)
args = parser.parse_args()
desktop = pathlib.Path(__file__).resolve().parents[1]
catalog = json.loads((desktop / "host-core/data/function_editor.json").read_text(encoding="utf-8"))
# Skill choices are populated at native runtime; use a display fixture only.
for fn in catalog["functions"]:
    for arg in fn["args"]:
        if arg.get("searchable"):
            arg["choices"] = [{"value":"1","label":"測試技能名稱"}]
ui = desktop / "ui"
server = http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(ui)))
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
        page=browser.new_page(viewport={"width":1280,"height":850})
        errors=[]
        page.on("pageerror",lambda e: errors.append(str(e)))
        def invoke(command, _args):
            if command=="host_status": return {"catalogReady":True}
            if command=="function_catalog": return catalog
            if command=="function_preview": return {"valid":False,"lines":[]}
            if command=="catalog_choices": return {"rows":[],"total":0}
            if command=="project_new": return None
            return []
        page.expose_function("layoutInvoke",invoke)
        page.add_init_script("""globalThis.__TAURI__={core:{invoke:(command,args)=>window.layoutInvoke(command,args??{})},event:{listen:async()=>()=>{}}};""")
        page.goto(f"http://127.0.0.1:{server.server_port}/")
        page.locator("[data-tab-id=equipment]").click()
        page.locator("#panel-equipment textarea").first.click()
        fn=page.locator("#panel-function")
        fn.locator("select.function-choice option[value=EnableSkill]").wait_for(state="attached")
        fn.locator("select.function-choice").select_option("EnableSkill")
        for width in (920,1280,1600,1920):
            page.set_viewport_size({"width":width,"height":850})
            geom=fn.evaluate("""p=>{const b=e=>{const r=e.getBoundingClientRect();return [r.left,r.right,r.top,r.bottom]};return {top:b(p.querySelector('.function-top')),actions:b(p.querySelector('.function-actions')),controls:b(p.querySelector('.function-controls')),choice:b(p.querySelector('.function-choice')),args:b(p.querySelector('.function-args')),number:b(p.querySelector('.function-arg input[type=number]')),skill:b(p.querySelector('.function-arg select')),filter:b(p.querySelector('.function-skill-filter'))}}""")
            assert abs(geom["actions"][1]-geom["top"][1])<1,(width,geom)
            assert abs(geom["number"][1]-geom["controls"][1])<1,(width,geom)
            assert abs(geom["choice"][0]-geom["controls"][0])<1,(width,geom)
            assert geom["skill"][1]<=geom["controls"][1]+1,(width,geom)
            assert geom["filter"][1]<=geom["top"][1]+1,(width,geom)
            print(f"{width}px function controls aligned")
        page.locator("#panel-equipment .name-field").first.click()
        panel=page.locator("#panel-search")
        panel.locator(".search-form-row").first.wait_for()
        for width in (920,1280,1600,1920):
            page.set_viewport_size({"width":width,"height":850})
            geom=panel.evaluate("""p=>{const b=e=>{const r=e.getBoundingClientRect();return [r.left,r.right,r.top,r.bottom]};return {row:b(p.querySelector('.search-form-row')),labels:[...p.querySelectorAll('.search-form-row>label')].map(b),search:b(p.querySelector('.search-entry')),input:b(p.querySelector('.search-entry input[type=search]')),select:b(p.querySelector('.search-form-row>select')),external:b(p.querySelector('.workspace-external')),buttons:[...p.querySelectorAll('.workspace-external button')].map(b)}}""")
            assert abs(geom["labels"][0][0]-geom["labels"][1][0])<1,(width,geom)
            assert abs(geom["input"][0]-geom["select"][0])<1,(width,geom)
            assert abs(geom["external"][0]-geom["select"][0])<1,(width,geom)
            assert abs(geom["buttons"][0][0]-geom["select"][0])<1,(width,geom)
            assert abs(geom["buttons"][1][1]-geom["select"][1])<1,(width,geom)
            assert abs(geom["external"][1]-geom["search"][1])<1,(width,geom)
            print(f"{width}px search labels and external controls aligned")
        assert not errors,errors
        browser.close()
finally:
    server.shutdown()
