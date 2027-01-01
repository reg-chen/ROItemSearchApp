"""Exercise the shared themed confirmation in the actual renderer."""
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
url=f"http://127.0.0.1:{server.server_port}/index.html"
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
    for locale,dark,accept,inform,dimensions in [
        ("zh-TW",True,False,False,(1280,720)),
        ("zh-TW",True,True,False,(760,480)),
        ("en-US",False,True,True,(760,480)),
        ("en-US",False,False,False,(1280,720)),
    ]:
        page=browser.new_page(viewport={"width":dimensions[0],"height":dimensions[1]},color_scheme="dark" if dark else "light")
        page.goto(url)
        page.evaluate("""async ({locale,inform})=>{
          const {showConfirmation,workspacePrompt}=await import('./presentation/confirmation.js');
          const anchor=document.createElement('button');anchor.id='test-anchor';anchor.textContent='Project <b> & 2 ×';
          Object.assign(anchor.style,{position:'fixed',left:'40%',top:'42px'});document.body.append(anchor);anchor.focus();
          window.answer='pending';
          const options={anchor,highlight:true};
          let promise=inform?showConfirmation({title:'Information',message:'<b>Fixed text</b>',confirmLabel:'OK',inform:true,...options}):workspacePrompt('close_tab',locale,{name:'Project <b> & 2',...options});
          promise.then(v=>window.answer=v);
          window.duplicate=await showConfirmation({title:'Second',message:'No overlap',confirmLabel:'OK',cancelLabel:'Cancel'});
        }""",{"locale":locale,"inform":inform})
        modal=page.locator("dialog.confirmation-layer")
        card=modal.locator(".confirmation-card")
        expect(card).to_be_visible()
        assert page.evaluate("window.duplicate") is False
        assert modal.locator("b").count()==0
        assert card.evaluate("e=>parseFloat(getComputedStyle(e).borderRadius)")>=10
        assert "blur" in modal.evaluate("e=>getComputedStyle(e,'::backdrop').backdropFilter")
        bounds=card.bounding_box()
        assert bounds["x"]>=0 and bounds["x"]+bounds["width"]<=dimensions[0]
        assert bounds["y"]>=0 and bounds["y"]+bounds["height"]<=dimensions[1]
        assert card.evaluate("e=>e.scrollHeight<=e.clientHeight+1")
        expect(modal.locator(".confirmation-anchor")).to_be_visible()
        confirm=modal.get_by_role("button",name="OK" if locale=="en-US" else "確定",exact=True)
        if inform:expect(confirm).to_be_focused()
        else:expect(modal.get_by_role("button",name="Cancel" if locale=="en-US" else "取消",exact=True)).to_be_focused()
        page.mouse.click(5,5)
        assert page.evaluate("window.answer")=="pending"
        before=confirm.evaluate("e=>[getComputedStyle(e).backgroundColor,getComputedStyle(e).color]")
        confirm.hover()
        hovered=confirm.evaluate("e=>[getComputedStyle(e).backgroundColor,getComputedStyle(e).color]")
        assert before!=hovered
        assert hovered[1]==page.evaluate("getComputedStyle(document.body).color")
        if accept:confirm.click()
        else:page.keyboard.press("Escape")
        expect(modal).to_have_count(0)
        assert page.evaluate("window.answer") is accept
        expect(page.locator("#test-anchor")).to_be_focused()
        page.close()
    browser.close()
server.shutdown()
print("PASS: compact rounded modal, theme/hover, blur, anchor, cancellation, focus restoration, no duplicate modal")
