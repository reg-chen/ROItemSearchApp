"""Explicit legacy JSON migration on Save Current / Save As using real Rust host."""
import argparse
import functools
import http.server
import json
import pathlib
import shutil
import subprocess
import tempfile
import threading
from playwright.sync_api import sync_playwright

root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("harness",type=pathlib.Path)
parser.add_argument("--chromium",type=pathlib.Path,required=True)
args=parser.parse_args()
with tempfile.TemporaryDirectory(prefix="ro-project-save-browser-") as work:
    temp=pathlib.Path(work)
    source=temp/"legacy.json"
    shutil.copyfile(root/"rust/fixtures/real_builds/case-040.json",source)
    original=source.read_bytes()
    save=temp/"copy.json"
    with (temp/"host.log").open("w") as host_log:
        p=subprocess.Popen([str(args.harness.resolve()),str(root/"data"),str(source),str(save),str(temp/"preset.json")],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=host_log,text=True,bufsize=1)
        server=http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root/"rust/desktop/ui")))
        threading.Thread(target=server.serve_forever,daemon=True).start()
        calls=[]
        cancel_next_save=[False]
        def invoke(command,arguments):
            # Model only the native file chooser returning None; no Rust write is invoked.
            if command=="project_save" and cancel_next_save[0]:
                cancel_next_save[0]=False
                return None
            if command=="main_window_ready":return None
            p.stdin.write(json.dumps({"command":command,"args":arguments},ensure_ascii=False)+"\n");p.stdin.flush()
            response=json.loads(p.stdout.readline())
            calls.append((command,arguments,response))
            if "error" in response:raise RuntimeError(response["error"])
            return response["ok"]
        try:
            with sync_playwright() as pw:
                browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
                page=browser.new_context(viewport={"width":1510,"height":900},color_scheme="light").new_page()
                errors=[];page.on("pageerror",lambda error:errors.append(str(error)))
                page.expose_function("rustInvoke",invoke)
                page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
                page.goto(f"http://127.0.0.1:{server.server_port}/")
                page.locator("#toolbar summary",has_text="檔案").wait_for(timeout=60000)
                def file_action(text,exclude=None):
                    page.locator("#toolbar summary",has_text="檔案").click()
                    button=page.locator("#toolbar button",has_text=text)
                    if exclude:button=button.filter(has_not_text=exclude)
                    button.click()
                def wait_status(text):
                    page.locator("#status span",has_text=text).wait_for(timeout=60000)
                file_action("Ctrl+O");wait_status("已開啟")
                assert source.read_bytes()==original
                opened=next(r["ok"] for c,a,r in reversed(calls) if c=="project_open")
                assert opened["canSave"] and not opened["saveBlockReason"]
                cancel_next_save[0]=True
                file_action("另存新檔")
                page.wait_for_function("!document.getElementById('workspace').inert",timeout=60000)
                assert source.read_bytes()==original and not save.exists()
                file_action("另存新檔");wait_status("已儲存")
                assert save.exists() and json.loads(save.read_bytes())["_roitemsearch_build"]["version"]==3
                assert source.read_bytes()==original
                assert calls[-1][0]!="project_save_current"
                file_action("Ctrl+O");wait_status("已開啟")
                assert source.read_bytes()==original
                # Save explicitly with no intervening edit still converts the legacy file.
                before=sum(c=="project_save" for c,a,r in calls)
                file_action("Ctrl+S",exclude="Shift");wait_status("已儲存")
                assert sum(c=="project_save" for c,a,r in calls)==before
                assert any(c=="project_save_current" and "ok" in r for c,a,r in calls)
                raw=json.loads(source.read_bytes())
                assert raw["_roitemsearch_build"]["version"]==3
                assert "右手(武器)_equip" not in raw
                assert raw==json.loads(save.read_bytes())
                file_action("Ctrl+O");wait_status("已開啟")
                reopened=next(r["ok"] for c,a,r in reversed(calls) if c=="project_open")
                assert reopened["draft"]==opened["draft"]
                assert reopened["confirmedLegacyAttachments"]==opened["confirmedLegacyAttachments"]
                assert reopened["migrationCorrections"]==opened["migrationCorrections"]
                assert not errors,errors
                print("PASS browser Save As preserves legacy bytes; explicit Save Current migrates same path and reopens V3",flush=True)
                browser.close()
        finally:
            p.terminate();p.wait(timeout=10);server.shutdown()
