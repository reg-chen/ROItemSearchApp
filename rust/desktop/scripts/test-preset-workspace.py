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
store=temp/'equip_presets';store.mkdir()
legacy={'equip':'奇蹟屬性石 [1]','refine':'12','grade':'A','cards':[]}
(store/'飾品左_舊版.json').write_text(json.dumps(legacy,ensure_ascii=False),encoding='utf-8')
(store/'飾品左_改名.json').write_text(json.dumps(legacy,ensure_ascii=False),encoding='utf-8')
(store/'飾品左_a.v1.json').write_text(json.dumps(legacy,ensure_ascii=False),encoding='utf-8')
(store/'頭上_其他部位.json').write_text(json.dumps(legacy,ensure_ascii=False),encoding='utf-8')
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
 page.locator('#panel-character select').first.select_option('4261')
 page.locator('#tab-equipment').click()
 row=page.locator('#equip-8 .preset-strip')
 row.locator('button').last.click()
 dialog=page.locator('dialog.equipment-preset-dialog')
 select=dialog.locator('select')
 box=dialog.bounding_box();assert box and 300<=box['width']<=361 and box['x']>=0 and box['y']>=0 and box['x']+box['width']<=1510 and box['y']+box['height']<=900,box
 select.locator('option[value="舊版"]').wait_for()
 assert set(select.locator('option').evaluate_all('nodes=>nodes.map(n=>n.value)'))=={'舊版','改名','a.v1'}
 select.select_option('舊版')
 dialog.get_by_role('button',name='讀取',exact=True).click()
 page.locator('#equip-8 .preset-strip input').wait_for()
 assert row.locator('input').input_value()=='舊版'
 assert page.locator('#equip-8 .short-number').input_value()=='12'
 assert page.locator('#equip-8 .short-grade').input_value()=='4'
 # Reading did not modify or remove source. Saving same name migrates it.
 old=store/'飾品左_舊版.json'
 assert old.read_text(encoding='utf-8')==json.dumps(legacy,ensure_ascii=False)
 page.once('dialog',lambda d:d.dismiss())
 row.locator('button').first.click()
 page.locator('#workspace:not([inert])').wait_for(timeout=30000)
 assert old.exists() and not (store/'舊版.accessory_left.json').exists()
 page.once('dialog',lambda d:d.accept())
 row.locator('button').first.click()
 page.locator('#status span',has_text='已儲存').wait_for(timeout=30000)
 new=store/'舊版.accessory_left.json'
 assert new.exists() and not old.exists()
 assert json.loads(new.read_text(encoding='utf-8'))['_roitemsearch_equipment']['schema']=='ROItemSearchApp.EquipmentPreset'
 assert row.locator('input').input_value()==''
 # A different loaded legacy file can be explicitly renamed; cancellation preserves it.
 def load_name(name):
  row.locator('button').last.click();select.select_option(name)
  page.once('dialog',lambda d:d.accept())
  dialog.get_by_role('button',name='讀取',exact=True).click()
  dialog.wait_for(state='detached')
 load_name('改名')
 assert (store/'飾品左_改名.json').exists()
 row.locator('input').fill('新.版')
 assert '.' not in row.locator('input').input_value()
 row.locator('input').fill('新版')
 page.once('dialog',lambda d:d.dismiss());row.locator('button').first.click()
 page.locator('#workspace:not([inert])').wait_for(timeout=30000)
 assert (store/'飾品左_改名.json').exists() and not (store/'新版.accessory_left.json').exists()
 page.once('dialog',lambda d:d.accept());row.locator('button').first.click()
 page.locator('#status span',has_text='已儲存').wait_for(timeout=30000)
 new=store/'新版.accessory_left.json'
 assert new.exists() and not (store/'飾品左_改名.json').exists()
 # Dotted legacy name must be renamed to a valid basename; exact source is retired.
 load_name('a.v1')
 assert (store/'飾品左_a.v1.json').exists()
 row.locator('input').fill('av1')
 page.once('dialog',lambda d:d.accept());row.locator('button').first.click()
 page.locator('#status span',has_text='已儲存').wait_for(timeout=30000)
 assert (store/'av1.accessory_left.json').exists() and not (store/'飾品左_a.v1.json').exists()
 # Unrelated old part file is never touched.
 assert (store/'頭上_其他部位.json').exists()
 before=new.read_bytes()
 row.locator('input').fill('新版')
 page.once('dialog',lambda d:d.dismiss())
 row.locator('button').first.click()
 page.locator('#workspace:not([inert])').wait_for(timeout=30000)
 assert new.read_bytes()==before
 row.locator('button').last.click();select.select_option('新版')
 page.once('dialog',lambda d:d.accept())
 dialog.get_by_role('button',name='刪除',exact=True).click()
 select.locator('option[value="新版"]').wait_for(state='detached')
 assert not new.exists() and (store/'舊版.accessory_left.json').exists()
 assert any(c=='equipment_open' and a.get('name')=='舊版' for c,a,_ in calls)
 assert any(c=='preset_list' and a.get('slot')==8 for c,a,_ in calls)
 assert not errors,errors
 print('PASS read-only legacy preservation, same-name migration, confirmed renamed and dotted migration, cancellation, stable-ID JSON, unrelated file preservation',flush=True)
 b.close()
server.shutdown();p.terminate();p.wait(timeout=10)
