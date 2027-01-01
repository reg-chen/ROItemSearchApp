"""Actual workspace equipment scroll/focus regression. Catalog IPC is a UI-only mock."""
import argparse
import functools
import http.server
import pathlib
import threading
from playwright.sync_api import sync_playwright

parser = argparse.ArgumentParser()
parser.add_argument("--chromium", type=pathlib.Path, required=True)
args = parser.parse_args()
ui = pathlib.Path(__file__).resolve().parents[1] / "ui"
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(ui))
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
try:
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=str(args.chromium), headless=True, args=["--no-sandbox"])
        page = browser.new_page(viewport={"width": 1280, "height": 850})
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(f"http://127.0.0.1:{server.server_port}")
        page.locator("[data-tab-id=equipment]").click()
        # Linked search must not replace or reposition the visible equipment
        # form. Use a lower gear row, first the equipment name, then a socket.
        page.set_viewport_size({"width": 1280, "height": 850})
        # Synthetic catalog response is only used to drive actual frontend
        # search/focus/apply behavior; this is not a domain eligibility test.
        page.evaluate('''async()=>{const {setNativeHost}=await import('/app.js');await setNativeHost({
          status:async()=>({catalogReady:true}),
          choices:async req=>{const rows=req.kind==='equipment'?[{id:'12345',name:'Scroll test item',kind:'equipment',description:['Fixture'],eligible:true}]:[];return {rows,total:rows.length,offset:0,truncated:false}},
          itemSources:async()=>({items:[],sets:[]}),
          enchantSlots:ids=>new Promise(resolve=>{window.__resolveEnchant=()=>resolve(Object.fromEntries(ids.map(id=>[id,[2]])))}),
          characterStats:async()=>({complete:false,rows:[],damageSkills:[]})
        });}''')
        lower = page.locator("#equip-35")
        lower.scroll_into_view_if_needed()
        page.evaluate("window.__testEquipmentPanel = document.querySelector('#panel-equipment')")
        before = page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")
        assert before > 0
        lower.locator("button[data-search-slot='35'][data-search-socket='']").click()
        assert page.evaluate("window.__testEquipmentPanel === document.querySelector('#panel-equipment')")
        after = page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")
        assert abs(after-before)<1,(before,after)
        assert page.locator("#panel-search input[type=search]").evaluate("(el)=>el === document.activeElement")
        # An actual catalog selection from the middle intentionally rebuilds
        # gear, but the same visible row must remain in the viewport.
        page.locator("#panel-search option[value='12345|equipment']").wait_for(state='attached')
        page.locator("#panel-search .native-edit-row button").last.click()
        assert lower.locator("button[data-search-slot='35'][data-search-socket='']").inner_text()=="Scroll test item"
        assert abs(page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")-before)<1
        page.evaluate("window.__testEquipmentPanel = document.querySelector('#panel-equipment')")
        field = lower.locator("button[data-search-slot='35'][data-search-socket='2']")
        field.scroll_into_view_if_needed()
        before = page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")
        field.click()
        assert page.evaluate("window.__testEquipmentPanel === document.querySelector('#panel-equipment')")
        assert abs(page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")-before)<1
        assert field.evaluate("(el)=>el.classList.contains('active')")
        # An actual editable lower-row field must retain focus and viewport
        # across the necessary rerender caused by changing an option.
        refine = lower.locator("input[data-refine-slot='35']")
        refine.scroll_into_view_if_needed()
        refine.focus()
        before = page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")
        refine.fill("5")
        refine.dispatch_event("change")
        assert refine.evaluate("(el)=>el===document.activeElement")
        assert abs(page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")-before)<1
        # Delayed enchant-catalog response forces a real equipment rebuild.
        # A focused lower-row input and scroll anchor must survive replacement.
        page.evaluate("window.__testEquipmentPanel = document.querySelector('#panel-equipment')")
        page.wait_for_function("typeof window.__resolveEnchant === 'function'")
        page.evaluate("window.__resolveEnchant()")
        page.wait_for_function("window.__testEquipmentPanel !== document.querySelector('#panel-equipment')")
        assert refine.evaluate("(el)=>el===document.activeElement")
        assert abs(page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")-before)<1
        # Deliberate quick navigation must still move the viewport and flash.
        page.locator(".part-nav-trigger").hover()
        page.locator("#part-nav-popup:popover-open").wait_for()
        page.locator(".part-nav-row").nth(2).locator("button").nth(2).click()
        page.locator("#equip-31.part-nav-flash").wait_for(timeout=3000)
        assert abs(page.locator("#panel-equipment").evaluate("(panel)=>panel.scrollTop")-before)>1
        print("lower equipment scroll, middle search apply, delayed rebuild input focus, quick navigation verified")

        assert not errors, errors
        browser.close()
finally:
    server.shutdown()
