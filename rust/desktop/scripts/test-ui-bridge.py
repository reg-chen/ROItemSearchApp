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
 p.stdin.write(json.dumps({'command':command,'args':args},ensure_ascii=False)+'\n');p.stdin.flush()
 raw=p.stdout.readline()
 if not raw: raise RuntimeError('Host harness closed')
 response=json.loads(raw);calls.append((command,args,response))
 if 'error' in response: raise RuntimeError(response['error'])
 return response['ok']
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=['--no-sandbox'])
 page=b.new_page(viewport={'width':1510,'height':900},color_scheme='light')
 errors=[]
 page.on('pageerror',lambda e:errors.append(str(e)))
 page.expose_function('rustInvoke',invoke)
 page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})}};")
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
 page.locator("#panel-search select option[value=\'460020\']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('460020')
 page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#equip-3 button.name-field').first.wait_for()
 expected=next(r['name'] for c,a,resp in reversed(calls) if c=='catalog_search' for r in resp.get('ok',{}).get('rows',[]) if r['id']=='460020');actual=page.locator('#equip-3 button.name-field').first.inner_text();print('shield selection',expected,actual,flush=True);assert expected==actual
 # same original card socket click filters attachment; use actual known card
 page.locator('#equip-3 button.name-field').nth(1).click(); inp.fill('4058')
 page.locator("#panel-search select option[value=\'4058\']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('4058');page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#equip-3 button.name-field').nth(4).click();inp.fill('310853')
 page.locator("#panel-search select option[value=\'310853\']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('310853');page.get_by_role('button',name='套用',exact=True).click()
 # Confirm raw all-items browsing works without permitting mismatched placement
 page.locator('#equip-3 button.name-field').first.click()
 page.locator('#panel-search input[type=checkbox]').first.check()
 inp.fill('501');page.locator("#panel-search select option[value='501']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('501')
 assert page.get_by_role('button',name='套用',exact=True).is_disabled()
 page.locator('#panel-search input[type=checkbox]').first.uncheck()
 inp.fill('460020');page.locator("#panel-search select option[value='460020']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('460020')
 page.screenshot(path=str(shots/'ro-rebuilt-search.png'))
 # Native standalone preset write from original per-slot row
 page.locator('#equip-3 .preset-strip input').fill('真正裝備測試')
 page.locator('#equip-3 .preset-strip button').first.click()
 page.locator('#status span',has_text='已儲存').wait_for(timeout=30000)
 assert preset.exists()
 # Actual typed skill profile and buff source browsing
 page.locator('#tab-character').click();page.get_by_role('button',name='技能表',exact=True).click()
 page.locator('dialog .analysis-table tbody tr').first.wait_for(timeout=30000)
 page.get_by_role('button',name='關閉',exact=True).click()
 page.locator('#tab-buff').click();page.locator('#panel-buff input[type=checkbox]').first.wait_for(timeout=30000)
 page.locator('#panel-buff input[type=checkbox]').first.check()
 page.locator('#tab-equipment').click()

 # real host persistence save-as and inspect stored JSON
 page.locator('#toolbar summary',has_text='檔案').click()
 page.locator('#toolbar button',has_text='另存新檔').click()
 page.locator('#status span',has_text='已儲存').wait_for(timeout=30000)
 assert save.exists(); raw=json.loads(save.read_text()); print('saved schema keys',list(raw),flush=True)
 gear=next(x for x in raw['equipment'] if x['slot']==3);assert (gear['item'],gear['cards'],gear['enchants'])==(460020,[4058,None,None,None],[None,None,None,310853])
 # Direct Save Current after changing refinement, actual previous destination
 page.locator('#equip-3 .short-number').fill('9');page.locator('#equip-3 .short-number').press('Tab')
 page.locator('#toolbar summary',has_text='檔案').click()
 page.locator('#toolbar button',has_text='Ctrl+S').filter(has_not_text='Shift').click()
 page.locator('#status span',has_text='已儲存').wait_for(timeout=30000)
 assert next(x for x in json.loads(save.read_text())['equipment'] if x['slot']==3)['refine']==9

 # open real legacy fixture through original menu; selected names from actual lookup
 page.locator('#toolbar summary',has_text='檔案').click()
 page.locator('#toolbar button',has_text='Ctrl+O').click()
 page.locator('#status span',has_text='已開啟').wait_for(timeout=30000)
 page.wait_for_timeout(500)
 page.locator('#tab-equipment').click()
 page.screenshot(path=str(shots/'ro-rebuilt-opened.png'))
 assert 'case-040' in page.locator('#projects').inner_text()
 print('calls',[x[0] for x in calls],flush=True)
 assert not errors, errors
 assert any(c=='item_sources' and 'ok' in resp for c,a,resp in calls);print('PASS native source catalog, all items, combined attachment, named equipment preset, learned skill/buff browse, Save As/Current, actual legacy open',flush=True)
 b.close()
p.terminate()
