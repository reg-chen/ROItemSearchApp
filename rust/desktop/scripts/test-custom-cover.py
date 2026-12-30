"""Optional local character image preview and canonical PNG save with real Rust host."""
import argparse, base64, struct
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
with tempfile.TemporaryDirectory(prefix="ro-custom-cover-browser-") as work:
    temp=pathlib.Path(work)
    source=temp/"legacy.json"
    shutil.copyfile(root/"rust/fixtures/real_builds/case-040.json",source)
    original=source.read_bytes()
    save=temp/"cover.png"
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
                from playwright.sync_api import expect
                file_action("Ctrl+O");wait_status("已開啟")
                page.locator('#tab-character').click()
                preview=page.locator('.character-cover-image')
                assert not preview.is_visible()
                # Independent animated GIF, not the game's assets.
                from PIL import Image
                local=temp/'local.gif'
                first=Image.new('RGB',(2,1),'red');second=Image.new('RGB',(2,1),'green')
                first.save(local,save_all=True,append_images=[second],duration=500,loop=0)
                page.locator('.character-cover-heading input[type=file]').set_input_files(str(local))
                expect(preview).to_be_visible()
                page.wait_for_function("document.querySelector('.character-cover-image')?.naturalWidth===2")
                assert preview.evaluate('e=>[e.naturalWidth,e.naturalHeight]')==[2,1]
                assert preview.get_attribute('src').startswith('data:image/gif;base64,')
                file_action("匯出 PNG")
                dialog=page.locator("dialog.confirmation-layer")
                dialog.wait_for(timeout=60000)
                dialog.locator("select").first.select_option("custom")
                dialog.locator(".button-primary").click()
                wait_status("已匯出 PNG")
                assert save.exists() and source.read_bytes()==original
                saved=save.read_bytes();offset=8;envelope=None;dims=None
                while offset+12<=len(saved):
                    size,kind=struct.unpack_from('>I4s',saved,offset)
                    contents=saved[offset+8:offset+8+size]
                    if kind==b'IHDR':dims=struct.unpack('>II',contents[:8])
                    if kind==b'iTXt' and contents.startswith(b'ROItemSearchProject\0'):
                        envelope=json.loads(contents.split(b'\0',5)[5])
                    offset+=12+size
                assert dims==(2,1)
                assert Image.open(save).convert("RGB").getpixel((0,0))==(255,0,0)
                assert envelope['cover']=='custom'
                assert envelope['project']['_roitemsearch_build']['version']==3
                assert any(c=='project_save' and a.get('customCover') for c,a,r in calls)
                expect(page.locator('.character-cover-image')).to_be_visible()
                page.get_by_role('button',name='移除圖片',exact=True).click()
                assert not page.locator('.character-cover-image').is_visible()
                assert not page.get_by_role('button',name='移除圖片',exact=True).is_visible()
                assert not errors,errors
                print("PASS real browser local cover preview, original raster dimensions, canonical V3 PNG save, removal",flush=True)
                browser.close()
        finally:
            p.terminate();p.wait(timeout=10);server.shutdown()
