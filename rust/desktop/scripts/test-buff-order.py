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
 # Browser harness cannot reveal an OS window; only this shell action is modeled.
 if command=="main_window_ready":return None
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

 page.locator('#panel-character select').first.select_option('4255')
 page.locator('#tab-buff').click()
 body=page.locator('#panel-buff [data-buff-order]')
 magic=body.locator('[data-buff-id]').filter(has_text='魔力增幅')
 learned=body.locator('[data-buff-id]').filter(has_text='魔法省悟')
 food=body.locator('[data-buff-id]').filter(has_text='波利蛋糕')
 body.locator('[data-buff-id][data-buff-group="2"]').filter(has_text='魔力增幅').wait_for(timeout=60000)
 assert magic.get_attribute('data-buff-group')=='2'
 assert learned.get_attribute('data-buff-group')=='2'
 assert food.get_attribute('data-buff-group')=='4'
 assert body.locator('[data-buff-separator]').count()==1
 page.locator('#tab-character').click()
 page.get_by_role('button',name='技能表',exact=True).click()
 page.locator('[data-skill-id="2206"]').first.click(timeout=60000)
 page.get_by_role('button',name='關閉',exact=True).click()
 page.locator('#tab-buff').click()
 body.locator('[data-buff-id][data-buff-group="0"]').filter(has_text='魔法省悟').wait_for(timeout=60000)
 assert learned.get_attribute('data-buff-group')=='0'
 assert magic.get_attribute('data-buff-group')=='2'
 groups=[int(el.get_attribute('data-buff-group')) for el in body.locator('[data-buff-id]').all()]
 assert groups==sorted(groups)
 needle=page.locator('#panel-buff input[type=search]')
 needle.fill('波利蛋糕')
 assert food.count()==1 and body.locator('[data-buff-separator]').count()==0
 needle.fill('')
 assert body.locator('[data-buff-separator]').count()==1
 assert not errors, errors
 assert not any(c=='buff_choices' for c,a,r in calls), 'redundant buff catalog query'
 print('actual Rust profession + predecessor + learned priority and search separator PASS',flush=True)
 b.close()
p.terminate();server.shutdown()
