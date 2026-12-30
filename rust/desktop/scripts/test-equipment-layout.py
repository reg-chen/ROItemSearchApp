"""Check actual workspace preset/equipment column geometry in Chromium."""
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
        row = page.locator(".equipment-row:has(.preset-strip:not(.category-preset))").first
        for width in (920, 1280, 1600, 1920):
            page.set_viewport_size({"width": width, "height": 850})
            rects = row.evaluate("""row => {
                const preset = row.querySelector('.preset-strip:not(.category-preset)');
                const gear = row.querySelector('.native-inline:has(> .short-grade):has(> button.name-field)');
                const box = el => { const r=el.getBoundingClientRect(); return [r.left,r.right,r.width]; };
                return [box(preset.querySelector('input')),box(gear.querySelector('.name-field')),
                        box(preset.children[1]),box(gear.children[1]),
                        box(preset.lastElementChild),box(gear.querySelector('.short-grade'))];
            }""")
            preset, gear, save, clear, load, grade = rects
            assert all(abs(a-b)<1 for a,b in zip(preset,gear)), (width, rects)
            assert all(abs(a-b)<1 for a,b in zip(save,clear)), (width, rects)
            assert abs(load[1]-grade[1])<1, (width, rects)
            assert load[2]<95, (width, rects)
            categories = page.locator(".equipment-row:has(.category-preset)").evaluate_all("""rows=>rows.map(row=>{
                const preset=row.querySelector('.category-preset'),item=row.querySelector('.category-field');
                const box=el=>{const r=el.getBoundingClientRect();return [r.left,r.right,r.width]};
                return {preset:box(preset.children[0]),save:box(preset.children[1]),load:box(preset.children[2]),
                  item:item?box(item.children[0]):null,clear:item?box(item.children[1]):null,last:item?box(item.lastElementChild):null};
            })""")
            assert len(categories)==3
            for category in categories:
                assert all(abs(a-b)<1 for a,b in zip(preset,category["preset"])), (width,category)
                assert all(abs(a-b)<1 for a,b in zip(save,category["save"])), (width,category)
                assert all(abs(a-b)<1 for a,b in zip(load,category["load"])), (width,category)
                if category["item"] is not None:
                    assert all(abs(a-b)<1 for a,b in zip(gear,category["item"])), (width,category)
                    assert all(abs(a-b)<1 for a,b in zip(clear,category["clear"])), (width,category)
                    assert abs(load[1]-category["last"][1])<1, (width,category)
            print(f"{width}px: preset/equipment name width {preset[2]:.1f}px, load {load[2]:.1f}px")
        page.locator("[data-tab-id=damage]").click()
        panel = page.locator("[data-tab=damage]")
        for width in (920, 1280, 1600, 1920):
            page.set_viewport_size({"width": width, "height": 850})
            geometry = panel.evaluate("""panel => {
              const box = el => {const r=el.getBoundingClientRect(); return [r.left,r.right,r.top,r.bottom,r.width];};
              const skill=panel.querySelector('[data-damage-skill]'),level=panel.querySelector('#damage-skill-level');
              const formula=panel.querySelector('.damage-formula input'),row=panel.querySelector('.damage-formula-controls');
              const label=level.parentElement.querySelector('span');
              return {skill:box(skill),level:box(level),formula:box(formula),row:box(row),label:box(label)};
            }""")
            assert abs(geometry["skill"][2]-geometry["level"][2])<1, (width, geometry)
            assert abs(geometry["formula"][1]-geometry["row"][1])<1, (width, geometry)
            assert geometry["label"][4]<=geometry["level"][4]+1, (width,geometry)
            print(f"{width}px: formula width {geometry['formula'][4]:.1f}px")
        assert not errors, errors
        browser.close()
finally:
    server.shutdown()
