"""Exercise batch preview, cancel and conversion against the real Rust host."""
import argparse, functools, http.server, json, pathlib, subprocess, tempfile, threading
from playwright.sync_api import sync_playwright

root = pathlib.Path(__file__).resolve().parents[3]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("harness", type=pathlib.Path)
parser.add_argument("--chromium", type=pathlib.Path, required=True)
args = parser.parse_args()
with tempfile.TemporaryDirectory(prefix="ro-batch-browser-") as work:
    temp = pathlib.Path(work)
    projects = temp / "projects"
    presets = temp / "equip_presets"
    projects.mkdir()
    presets.mkdir()
    source = root / "rust/fixtures/real_builds/case-040.json"
    f = projects / "legacy.json"
    original = source.read_bytes()
    f.write_bytes(original)
    old = presets / "飾品左_gear.json"
    old_bytes = json.dumps({"equip":"奇蹟屬性石 [1]","refine":"12","grade":"A","cards":[]},ensure_ascii=False).encode()
    old.write_bytes(old_bytes)
    with (temp / "host.log").open("w") as log:
        p = subprocess.Popen([str(args.harness.resolve()),str(root/"data"),str(source),str(temp/"save.json"),str(temp/"preset.json")],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=log,text=True,bufsize=1)
        server = http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root/"rust/desktop/ui")))
        threading.Thread(target=server.serve_forever,daemon=True).start()
        def invoke(command, arguments):
            if command == "main_window_ready": return None
            p.stdin.write(json.dumps({"command":command,"args":arguments},ensure_ascii=False)+"\n")
            p.stdin.flush()
            response = json.loads(p.stdout.readline())
            if "error" in response: raise RuntimeError(response["error"])
            return response["ok"]
        try:
            with sync_playwright() as pw:
                browser = pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
                page = browser.new_page(viewport={"width":1510,"height":900},color_scheme="light")
                errors=[]
                page.on("pageerror",lambda error:errors.append(str(error)))
                page.expose_function("rustInvoke",invoke)
                page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
                page.goto(f"http://127.0.0.1:{server.server_port}/")
                page.locator("#toolbar summary",has_text="工具").wait_for(timeout=60000)
                page.locator("#tab-character").click()
                page.locator("#panel-character select").first.select_option("4261")
                page.wait_for_timeout(1200)
                page.locator("#toolbar summary",has_text="工具").click()
                page.get_by_role("button",name="批次轉換舊版 JSON",exact=True).click()
                dialog=page.locator("dialog.batch-migration-dialog")
                dialog.get_by_role("button",name="選擇完整專案資料夾").click()
                dialog.locator("[data-batch-status=ready]").wait_for(timeout=60000)
                assert f.read_bytes()==original
                page.once("dialog",lambda d:d.dismiss())
                dialog.get_by_role("button",name="轉換可用檔案").click()
                assert f.read_bytes()==original
                page.once("dialog",lambda d:d.accept())
                dialog.get_by_role("button",name="轉換可用檔案").click()
                dialog.locator("[data-batch-status=converted]").wait_for(timeout=60000)
                assert json.loads(f.read_bytes())["_roitemsearch_build"]["version"]==3
                dialog.get_by_role("button",name="選擇單件預設資料夾").click()
                dialog.locator("[data-batch-status=ready]").wait_for(timeout=60000)
                assert old.read_bytes()==old_bytes
                page.once("dialog",lambda d:d.accept())
                dialog.get_by_role("button",name="轉換可用檔案").click()
                dialog.locator("[data-batch-status=converted]").wait_for(timeout=60000)
                assert not old.exists() and (presets/"gear.accessory_left.json").is_file()
                assert not errors, errors
                browser.close()
                print("PASS: batch UI read-only preview, cancel, V3 in-place, preset migration")
        finally:
            server.shutdown()
            p.terminate()
            p.wait(timeout=10)
