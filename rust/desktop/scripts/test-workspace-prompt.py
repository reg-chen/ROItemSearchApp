"""Exercise the actual dedicated prompt renderer with a scoped mock IPC.

Native owner/OS close lifecycle is verified in the Windows acceptance build.
"""
import argparse, functools, http.server, pathlib, threading
from playwright.sync_api import sync_playwright, expect

root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("--chromium",type=pathlib.Path,required=True)
args=parser.parse_args()
class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self,*args):pass
server=http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(Quiet,directory=str(root/"rust/desktop/ui")))
threading.Thread(target=server.serve_forever,daemon=True).start()
url=f"http://127.0.0.1:{server.server_port}/prompt-window.html"
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
    for token,locale,inform,accept,dimensions,message in [
        (1,"zh-TW",False,False,(370,148),"<b>Fixed native message</b>"),
        (2,"zh-TW",False,True,(420,178),"仍有未儲存的專案。確定要關閉嗎？目前工作空間及未儲存修改會暫存，下次啟動時還原，不會覆寫原始專案。"),
        (3,"en-US",True,True,(370,148),"Fixed native message"),
        (4,"en-US",False,False,(420,178),"There are unsaved projects. Close now? Workspace and unsaved edits will be recovered next time; original files will not be overwritten."),
    ]:
        calls=[]
        def invoke(command,arguments):
            calls.append((command,arguments))
            if command=="prompt_window_context":
                return {"token":token,"locale":locale,"title":"Fixed native title","message":message,"inform":inform}
            return None
        page=browser.new_page(viewport={"width":dimensions[0],"height":dimensions[1]},color_scheme="dark")
        page.expose_function("rustInvoke",invoke)
        page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})}}")
        page.goto(url)
        surface=page.locator("section.prompt-surface")
        expect(surface).to_be_visible()
        expect(surface).to_have_attribute("aria-label","Fixed native title")
        expect(surface.locator(".prompt-message p")).to_have_text(message)
        assert surface.locator(".prompt-message").evaluate("(node) => node.scrollHeight <= node.clientHeight + 1"), "compact prompt message clipped"
        assert page.locator(".prompt-message b").count()==0
        assert page.locator("header,h1,h2,dialog").count()==0
        confirm=page.get_by_role("button",name="OK" if locale=="en-US" else "確定",exact=True)
        expect(confirm).to_be_enabled()
        assert page.locator("html").get_attribute("data-theme")=="dark"
        assert calls[0][0]=="prompt_window_context"
        assert calls[1][0]=="prompt_window_ready" and calls[1][1]["token"]==token
        assert calls[1][1]["dark"] is True and len(calls[1][1]["background"])==3
        if inform:
            assert page.locator("button").count()==1
            expect(confirm).to_be_focused()
        else:
            cancel=page.get_by_role("button",name="Cancel" if locale=="en-US" else "取消",exact=True)
            expect(cancel).to_be_focused()
        if accept:confirm.click()
        else:page.keyboard.press("Escape")
        expect(confirm).to_have_attribute("aria-disabled","true")
        # Keep the actual button enabled/focused visually until native close.
        assert confirm.evaluate("(button) => !button.disabled")
        confirm.evaluate("(button) => button.click()")
        assert calls[-1]==("prompt_window_answer",{"token":token,"accepted":accept})
        assert len([c for c,_ in calls if c=="prompt_window_answer"])==1
        page.keyboard.press("Escape")
        assert len([c for c,_ in calls if c=="prompt_window_answer"])==1
        page.close()
    browser.close()
server.shutdown()
print("PASS: dedicated dark prompt, fixed text, native title only, safe default focus, scoped OK/Cancel/Escape and duplicate submission guard")
