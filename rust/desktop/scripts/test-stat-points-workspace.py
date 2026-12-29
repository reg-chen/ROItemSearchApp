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
 if command=='main_window_ready':return None
 p.stdin.write(json.dumps({'command':command,'args':args},ensure_ascii=False)+'\n');p.stdin.flush()
 raw=p.stdout.readline()
 if not raw: raise RuntimeError('Host harness closed')
 response=json.loads(raw);calls.append((command,args,response))
 if 'error' in response: raise RuntimeError(response['error'])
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
 page.locator('#tab-character').click(timeout=60000)
 panel=page.locator('#panel-character')
 output=panel.locator('output[data-allocation-points]')
 panel.locator('select').first.select_option('4255')
 from playwright.sync_api import expect
 expect(output).to_have_text('素質點：4151/4151｜特性點：292/292',timeout=60000)
 def edit(label,value):
  row=panel.locator('.native-character-row').filter(has=page.locator('label',has_text=label))
  inp=row.locator('input[type=number]')
  inp.fill(str(value));inp.press('Tab')
 edit('STR',10)
 expect(output).to_have_text('素質點：4133/4151｜特性點：292/292',timeout=60000)
 edit('POW',5)
 expect(output).to_have_text('素質點：4133/4151｜特性點：287/292',timeout=60000)
 panel.locator('select').first.select_option('4307')
 expect(output).to_have_text('素質點：4081/4099｜特性點：287/292',timeout=60000)
 edit('BaseLv',199)
 expect(output).to_have_text('素質點：4046/4064｜特性點：-5/0',timeout=60000)
 assert any(c=='character_stats' and ((r.get('ok') or {}).get('allocationPoints') or {}).get('traitRemaining')=='-5' for c,_,r in calls)
 assert not errors,errors
 print('PASS actual character projection shows base stat and trait remaining/total; stat edits, expanded job, level boundary, signed overspend',flush=True)
 b.close()
server.shutdown();p.terminate();p.wait(timeout=10)
