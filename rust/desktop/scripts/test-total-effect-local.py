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
 page.screenshot(path=str(shots/'ro-rebuilt-character.png'))
 # Real new project, actual job selection
 page.locator('#panel-character select').first.select_option('4255')
 page.locator('#tab-equipment').click()
 page.screenshot(path=str(shots/'ro-rebuilt-equipment.png'))
 # actual shield search and apply
 field=page.locator('#equip-3 button.name-field').first
 field.click()
 inp=page.get_by_role('searchbox',name='以名稱或物品 ID 搜尋')
 inp.fill('460020')
 page.locator('#panel-search select').first.wait_for()
 page.locator("#panel-search select option[value^='460020|']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('460020|equipment')
 page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#equip-3 button.name-field').first.wait_for()
 expected=next(r['name'] for c,a,resp in reversed(calls) if c=='catalog_choices' for r in resp.get('ok',{}).get('rows',[]) if r['id']=='460020');actual=page.locator('#equip-3 button.name-field').first.inner_text();print('shield selection',expected,actual,flush=True);assert expected==actual

 page.locator('#tab-total_effect').click()
 page.locator('#source-total_effect .effect-value').first.wait_for(timeout=60000)
 rows=page.locator('#source-total_effect .effect-value').all_text_contents()
 print('original visible effects',len(rows))
 assert len(rows)>1
 keyword=next((text for text in rows if text and len(text)<200),rows[0])
 search=page.locator('#total-effect-search');before=sum(c=='character_stats' for c,a,r in calls)
 search.fill(keyword)
 assert page.locator('#source-total_effect .effect-value').all_text_contents()==[r for r in rows if keyword in r]
 search.fill('nonexistent-total-effect-98765')
 assert not page.locator('#source-total_effect .effect-value').count()
 page.locator('#panel-total_effect').get_by_role('button',name='清空',exact=True).click()
 assert page.locator('#source-total_effect .effect-value').all_text_contents()==rows
 page.wait_for_timeout(300)
 assert sum(c=='character_stats' for c,a,r in calls)==before
 # Set 2000004270 from the actual official source: hat 420523 and boots 470198.
 page.locator('#tab-equipment').click()
 for slot,item in [(12,'420523'),(6,'470198')]:
  page.locator(f'#equip-{slot} button.name-field').first.click()
  page.get_by_role('searchbox',name='以名稱或物品 ID 搜尋').fill(item)
  select=page.locator('#panel-search select').first
  select.locator(f"option[value='{item}|equipment']").wait_for(state='attached',timeout=30000)
  select.select_option(f'{item}|equipment')
  page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#tab-total_effect').click()
 member='雪花氣息-LT'
 other='黯淡冰晶長靴 [1]'
 combo_filter=page.locator('#source-total_effect .effect-value').filter(has_text=member).filter(has_text=other)
 combo_filter.first.wait_for(timeout=60000)
 combo_rows=page.locator('#source-total_effect .effect-value').all_text_contents()
 assert any(member in row and other in row for row in combo_rows)
 assert not any('物品#2000004270' in row for row in combo_rows)
 before=sum(c=='character_stats' for c,a,r in calls)
 search.fill(member)
 assert page.locator('#source-total_effect .effect-value').all_text_contents()==[row for row in combo_rows if member in row]
 assert combo_filter.count()>0
 page.locator('#panel-total_effect').get_by_role('button',name='清空',exact=True).click()
 assert page.locator('#source-total_effect .effect-value').all_text_contents()==combo_rows
 page.wait_for_timeout(300)
 assert sum(c=='character_stats' for c,a,r in calls)==before
 print('actual official combo member source and member-name search PASS')
 # The original damage skill filter searches the actual Rust choices by name or ID.
 page.locator('#tab-damage').click()
 select=page.locator('[data-damage-skill]')
 select.locator('option').nth(1).wait_for(state='attached',timeout=60000)
 options=select.locator('option').all_text_contents()
 assert len(options)>2
 skill_filter=page.locator('.damage-filter input')
 skill_filter.fill('nonexistent-skill-98765')
 assert select.locator('option').count()==1
 skill_filter.fill('')
 assert select.locator('option').all_text_contents()==options
 assert not errors,errors
 print('actual native-host rendered search/clear, no recalculation PASS')
 b.close()
p.terminate();server.shutdown()
