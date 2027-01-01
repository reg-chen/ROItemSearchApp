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
 # Native show-window is presentation-only; the Chromium test has no OS HWND.
 if command=='main_window_ready':return None
 p.stdin.write(json.dumps({'command':command,'args':args},ensure_ascii=False)+'\n');p.stdin.flush()
 raw=p.stdout.readline()
 if not raw: raise RuntimeError('Host harness closed')
 response=json.loads(raw);calls.append((command,args,response))
 if 'error' in response: raise RuntimeError(response['error'])
 return response['ok']
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=['--no-sandbox'])
 page=b.new_context(viewport={'width':1510,'height':900},color_scheme='dark').new_page()
 errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
 page.expose_function('rustInvoke',invoke)
 page.add_init_script("""globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};""")
 page.goto(f'http://127.0.0.1:{server.server_port}/')
 page.locator('#toolbar summary',has_text='檔案').wait_for(timeout=60000)
 page.locator('#toolbar summary',has_text='檔案').click()
 page.locator('#toolbar button',has_text='Ctrl+O').click()
 page.locator('#status span',has_text='已開啟').wait_for(timeout=60000)
 page.locator('#tab-equipment').click()
 page.locator('#equip-41 button.name-field').first.wait_for()
 page.locator('#equip-42 button.name-field').nth(4).wait_for()
 assert page.locator('#equip-41 button.name-field').count()==5
 assert page.locator('#equip-42 button.name-field').count()==5
 # Native name resolution is asynchronous.
 for _ in range(100):
  page.wait_for_timeout(100)
  upper=page.locator('#equip-41 button.name-field').first.inner_text()
  middle=page.locator('#equip-42 button.name-field').first.inner_text()
  if upper==middle and '430001' not in upper:break
 assert upper==middle and upper!=''
 print('costume shared name',upper,flush=True)
 page.locator('#equip-42 button.name-field').nth(2).click()
 sel=page.locator('#panel-search select')
 sel.locator('option').nth(1).wait_for(state='attached',timeout=60000)
 prior=next(resp['ok'] for c,a,resp in reversed(calls) if c=='project_open')
 previous=next((x['itemId'] for x in prior['draft']['slotEnchants'] if x['slot']==42 and x['socket']==1),None)
 candidates=next(resp['ok']['rows'] for c,a,resp in reversed(calls) if c=='catalog_choices' and a['request'].get('slot')==42 and a['request'].get('socket')==1)
 choice=next(r for r in candidates if r['eligible'] is True and r['id']!=previous)
 sel.select_option(choice['id']+'|enchant')
 page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#toolbar summary',has_text='檔案').click()
 page.locator('#toolbar button',has_text='另存新檔').click()
 page.locator('#status span',has_text='已儲存').wait_for(timeout=60000)
 raw=json.loads(save.read_text())
 assert len([x for x in raw['equipment'] if x['item']==430001])==1
 assert any(x['slot']==42 and x['socket']==1 and x['item']==int(choice['id']) for x in raw['details']['slot_enchants'])
 assert all(x['slot']!=42 for x in raw['equipment'])
 print('saved distinct secondary socket',choice['id'],flush=True)
 page.screenshot(path=str(shots/'shared-costume.png'))
 # New project and real normal combined headgear from catalog intersection.
 page.get_by_role('button',name='＋',exact=True).click()
 page.locator('#tab-character').click()
 page.locator('#panel-character select').first.select_option('4255')
 page.locator('#tab-equipment').click()
 player={'jobId':4255,'baseLevel':275}
 def candidates(slot):
  return invoke('catalog_choices',{'request':{'kind':'equipment','query':'','offset':0,'limit':80,'slot':slot,'player':player,'eligibleOnly':True}})['rows']
 upper_rows=candidates(10);middle_ids={r['id'] for r in candidates(11)}
 normal=next(r for r in upper_rows if r['id'] in middle_ids and 11 in invoke('equipment_enhancement_preview',{'request':{'slot':10,'itemId':r['id'],'refine':0,'grade':0,'player':player}})['occupiedSlots'])
 print('normal shared actual item',normal['id'],normal['name'],flush=True)
 page.locator('#equip-10 button.name-field').first.click()
 page.locator('#panel-search input[type=search]').fill(normal['id'])
 page.locator('#panel-search select option[value^="'+normal['id']+'|"]').wait_for(state='attached',timeout=60000)
 page.locator('#panel-search select').select_option(normal['id']+'|equipment')
 page.get_by_role('button',name='套用',exact=True).click()
 for _ in range(100):
  page.wait_for_timeout(100)
  if page.locator('#equip-11 button.name-field').first.inner_text()==normal['name']:break
 assert page.locator('#equip-10 button.name-field').first.inner_text()==page.locator('#equip-11 button.name-field').first.inner_text()==normal['name']
 page.locator('#equip-11 button.name-field').nth(1).click()
 page.locator('#panel-search select option').first.wait_for(state='attached',timeout=60000)
 assert any(c=='catalog_choices' and a['request'].get('slot')==10 and a['request'].get('hostId')==normal['id'] and a['request'].get('socket')==0 for c,a,r in calls)
 page.screenshot(path=str(shots/'shared-normal.png'))
 unsupported=[(c,a,r) for c,a,r in calls if 'error' in r]
 print('host errors',[(c,r['error']) for c,a,r in unsupported],flush=True)
 assert not errors,errors
 print('PASS actual shared costume independent slot and normal physical host alias',flush=True)
 b.close()
p.terminate()
