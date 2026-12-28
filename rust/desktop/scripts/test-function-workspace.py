import argparse, json, subprocess, threading, http.server, functools, pathlib, tempfile
from playwright.sync_api import sync_playwright
root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description="Browser test using actual Rust host services, not native Windows chooser acceptance")
parser.add_argument("harness",type=pathlib.Path)
parser.add_argument("--chromium",type=pathlib.Path,required=True)
parser.add_argument("--screenshots",type=pathlib.Path)
args=parser.parse_args()
target=args.harness.resolve()
temp=pathlib.Path(tempfile.mkdtemp(prefix="ro-parity-browser-"))
shots=args.screenshots or temp
shots.mkdir(parents=True,exist_ok=True)
save=temp/'saved.json'; preset=temp/'equip.json'
source=root/'rust/fixtures/real_builds/case-040.json'
p=subprocess.Popen([str(target),str(root/'data'),str(source),str(save),str(preset)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(temp/'host.log','w'),text=True,bufsize=1)
handler=functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root/'rust/desktop/ui'))
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
calls=[]
def invoke(command,args):
 # Portable browser lacks the native desktop window reveal operation.
 if command=='main_window_ready': return None
 p.stdin.write(json.dumps({'command':command,'args':args},ensure_ascii=False)+'\n');p.stdin.flush()
 raw=p.stdout.readline()
 if not raw: raise RuntimeError('Host harness closed')
 response=json.loads(raw);calls.append((command,args,response))
 if 'error' in response: raise RuntimeError(command+': '+response['error'])
 return response['ok']
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=['--no-sandbox'])
 page=b.new_context(viewport={'width':1510,'height':900},color_scheme='light').new_page()
 errors=[]
 page.on('pageerror',lambda e:errors.append(str(e)))
 page.expose_function('rustInvoke',invoke)
 bridge='''const bus=new BroadcastChannel('ro-test-window-events'); const callbacks=new Map();bus.onmessage=e=>{for(const cb of callbacks.get(e.data.name)??[])cb({payload:e.data.payload});};
 globalThis.__TAURI__={core:{invoke:async(command,args)=>{const result=await window.rustInvoke(command,args??{});if(command==='query_window_submit')bus.postMessage({name:'ro-query-selection',payload:args.token});if(command==='query_window_finish')bus.postMessage({name:'ro-query-applied',payload:result});return result;}},event:{listen:async(name,callback)=>{if(!callbacks.has(name))callbacks.set(name,[]);callbacks.get(name).push(callback);return ()=>{};}}};'''
 page.add_init_script(bridge)
 page.goto(f'http://127.0.0.1:{server.server_port}/')
 page.locator('#toolbar summary',has_text='檔案').wait_for()
 page.wait_for_timeout(500)
 page.locator('#toolbar button',has_text='開啟').count()
 page.wait_for_timeout(1000)
 # Actual workspace entry: select equipment tab, then click original note field.
 page.locator('#tab-equipment').click()
 note=page.locator('#panel-equipment textarea').first
 note.click()
 source=page.locator('#panel-function .function-source')
 source.wait_for(timeout=30000)
 page.locator("#panel-function select.function-choice option[value='AddExtParam']").wait_for(state='attached',timeout=60000)
 source.fill('')
 source.press_sequentially('ExtParam')
 popup=page.locator('.function-completion')
 popup.wait_for(state='visible')
 assert popup.evaluate("el=>el.parentElement===document.body")
 assert popup.evaluate("el=>{const r=el.getBoundingClientRect();return r.top>=0&&r.bottom<=innerHeight&&r.left>=0&&r.right<=innerWidth}")
 option=popup.get_by_role('option',name='AddExtParam(1, 能力, n)',exact=False)
 assert option.evaluate("el=>{const r=el.getBoundingClientRect();const p=document.elementFromPoint(r.left+5,r.top+r.height/2);return el===p||el.contains(p)}")
 option.click()
 assert source.input_value()=='AddExtParam(1, 能力, n)'
 source.press_sequentially('ATK')
 popup.get_by_role('option',name='41 = ATK',exact=True).click()
 assert source.input_value()=='AddExtParam(1, 41, n)'
 source.press_sequentially('7')
 source.press('Enter')
 assert source.input_value()=='AddExtParam(1, 41, 7)\n'
 page.locator("#panel-function button:not([disabled])",has_text="套用至詞條").wait_for(timeout=30000)
 assert any(c=='function_preview' and r.get('ok',{}).get('valid') for c,_,r in calls)
 source.press_sequentially('if')
 popup.get_by_role('option').first.wait_for()
 source.press('Escape')
 assert popup.count()==0
 assert not errors,errors
 print('PASS main workspace equipment-note entry, viewport caret popup hit target without scroll, canonical map insertion, keyboard and native preview')
 b.close()
server.shutdown()
p.terminate()
p.wait(timeout=10)
