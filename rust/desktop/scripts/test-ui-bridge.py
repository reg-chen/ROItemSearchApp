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
 # same original card socket click filters attachment; use actual known card
 page.locator('#equip-3 button.name-field').nth(1).click(); inp.fill('4058')
 page.locator("#panel-search select option[value^='4058|']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('4058|card');page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#equip-3 button.name-field').nth(4).click();inp.fill('310853')
 page.locator("#panel-search select option[value^='310853|']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('310853|enchant');page.get_by_role('button',name='套用',exact=True).click()
 # Filled field keeps all applicable options, empty keyword, selected current item.
 page.locator('#equip-3 button.name-field').first.click()
 page.locator("#panel-search select option[value^='460020|']").wait_for(state='attached',timeout=60000)
 assert inp.input_value()=='' and page.locator('#panel-search select').input_value()=='460020|equipment'
 assert page.locator('#panel-search select option').count()>80
 assert not page.get_by_role('button',name='解除同步',exact=True).count()
 # Real linked armor choice for actual source route/socket.
 page.locator('#equip-2 button.name-field').first.click();inp.fill('450177')
 page.locator("#panel-search select option[value^='450177|']").wait_for(state='attached',timeout=60000)
 page.locator('#panel-search select').select_option('450177|equipment');page.get_by_role('button',name='套用',exact=True).click()
 link=page.locator('#equip-2 .native-inline').filter(has=page.get_by_role('button',name='附魔',exact=True)).last.get_by_role('button',name='附魔',exact=True)
 link.wait_for(timeout=60000);link.click()
 child=page.context.new_page();child.on('pageerror',lambda e:errors.append(str(e)));child.expose_function('rustInvoke',invoke);child.add_init_script(bridge)
 child.goto(f'http://127.0.0.1:{server.server_port}/query-window.html')
 child.locator('select[aria-label]').first.wait_for(timeout=60000)
 child.locator('table tbody tr').first.wait_for(timeout=60000)
 # Actual route row resolved by native source; choose the known table1/socket3 explicitly.
 child.locator("select:has(option[value='1'])").select_option("1")
 for _ in range(100):
  child.wait_for_timeout(100)
  if any(c=="catalog_detail" and a.get("request",{}).get("routeId")=="1:3" and "ok" in r for c,a,r in calls):break
 detail=next(resp['ok'] for c,a,resp in reversed(calls) if c=='catalog_detail' and resp.get('ok'))
 choices=[(i,r) for i,r in enumerate(detail['rows']) if r.get('itemId')==310478 and r.get('slotId')==3]
 if not choices:
  tabs=child.locator('button[aria-pressed]')
  for j in range(tabs.count()):
   if '第四洞' in tabs.nth(j).inner_text():tabs.nth(j).click();child.wait_for_timeout(300);break
  detail=next(resp['ok'] for c,a,resp in reversed(calls) if c=='catalog_detail' and resp.get('ok'))
  choices=[(i,r) for i,r in enumerate(detail['rows']) if r.get('itemId')==310478 and r.get('slotId')==3]
 assert choices,detail
 index,row=choices[0]
 child.locator('table').first.locator('tbody tr').nth(index).get_by_role('button',name='套用附魔',exact=True).click()
 page.locator('#status span',has_text='已套用附魔').wait_for(timeout=30000)
 assert any(c=='query_window_apply' and (resp.get('ok',{}).get('patch') or {}).get('itemId')=='310478' for c,a,resp in calls)
 child.set_viewport_size({'width':1281,'height':942})
 child.emulate_media(color_scheme='dark')
 for box in child.locator('.query-material-table').all():
  assert box.bounding_box()['height'] >= 60
 child.screenshot(path=str(shots/'ro-native-enchant-window-dark.png'))
 child.emulate_media(color_scheme='light')
 child.screenshot(path=str(shots/'ro-native-enchant-window.png'))
 # The real scoped random button uses Core probability selection with OS RNG.
 random=child.get_by_role('button',name='隨機／機率升階附魔',exact=True)
 previous_rolls=sum(1 for c,a,r in calls if c=='query_window_apply' and r.get('ok',{}).get('outcome'))
 random.click(timeout=30000)
 for _ in range(100):
  child.wait_for_timeout(100)
  if sum(1 for c,a,r in calls if c=='query_window_apply' and r.get('ok',{}).get('outcome'))>previous_rolls:break
 outcome=next(r['ok']['outcome'] for c,a,r in reversed(calls) if c=='query_window_apply' and r.get('ok',{}).get('outcome'))
 assert 0<=outcome['roll']<outcome['rollRange']
 child.close()
 # Live original character status and actual source equipment changes.
 page.locator('#tab-character').click();page.locator('[data-stat-projection="STR"]').wait_for()
 page.wait_for_timeout(1000)
 assert any(c=='character_stats' and resp.get('ok',{}).get('rows') for c,a,resp in calls)
 columns=page.locator('[data-stat-projection="STR"] span')
 assert columns.count()==4
 boxes=[x.bounding_box() for x in columns.all()]
 assert all(boxes[i]['x']+boxes[i]['width']<=boxes[i+1]['x']+1 for i in range(3))
 rowBox=page.locator('[data-stat-projection="STR"]').locator('..').bounding_box()
 assert boxes[-1]['x']+boxes[-1]['width']<=rowBox['x']+rowBox['width']+1
 page.emulate_media(color_scheme='dark')
 page.screenshot(path=str(shots/'ro-character-stats-dark.png'))
 page.emulate_media(color_scheme='light')
 page.screenshot(path=str(shots/'ro-character-stats.png'))
 page.locator('#tab-equipment').click()
 # Confirm raw all-items browsing works without permitting mismatched placement
 page.locator('#equip-3 button.name-field').first.click()
 page.locator('#panel-search input[type=checkbox]').first.check()
 inp.fill('501');page.locator("#panel-search select option[value^='501|']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('501|unknown')
 assert page.get_by_role('button',name='套用',exact=True).is_disabled()
 page.locator('#panel-search input[type=checkbox]').first.uncheck()
 inp.fill('460020');page.locator("#panel-search select option[value^='460020|']").wait_for(state="attached",timeout=30000)
 page.locator('#panel-search select').select_option('460020|equipment')
 page.screenshot(path=str(shots/'ro-rebuilt-search.png'))
 # User reported advanced upgrade exact source: no random execution.
 page.locator('#equip-35 button.name-field').first.click();inp.fill('24885')
 page.locator("#panel-search select option[value^='24885|']").wait_for(state='attached',timeout=60000)
 page.locator('#panel-search select').select_option('24885|equipment');page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#equip-35 .native-inline').filter(has=page.get_by_role('button',name='附魔',exact=True)).first.get_by_role('button',name='附魔',exact=True).click(timeout=60000)
 child=page.context.new_page();child.on('pageerror',lambda e:errors.append(str(e)));child.expose_function('rustInvoke',invoke);child.add_init_script(bridge)
 child.goto(f'http://127.0.0.1:{server.server_port}/query-window.html')
 child.locator('table tbody tr').first.wait_for(timeout=60000)
 if child.locator("select:has(option[value='128'])").count():child.locator("select:has(option[value='128'])").select_option("128")
 for _ in range(100):
  child.wait_for_timeout(100)
  if any(c=="catalog_detail" and a.get("request",{}).get("routeId")=="128:2" and "ok" in r for c,a,r in calls):break
 detail=next(resp['ok'] for c,a,resp in reversed(calls) if c=='catalog_detail' and resp.get('ok'))
 choices=[(i,r) for i,r in enumerate(detail['rows']) if r.get('itemId')==312664 and r.get('slotId')==2 and '40%' in ' '.join(str(x) for x in r['cells'])]
 assert choices,detail
 child.locator('table').first.locator('tbody tr').nth(choices[0][0]).get_by_role('button',name='套用附魔',exact=True).click()
 page.locator('#status span',has_text='已套用附魔').wait_for(timeout=30000)
 assert any(c=='query_window_apply' and (resp.get('ok',{}).get('patch') or {}).get('itemId')=='312664' for c,a,resp in calls)
 child.close()
 # Rune/pet compact controls and actual separate preset save/read.
 page.locator('#equip-100 button.name-field').first.click();inp.fill('1260024')
 page.locator("#panel-search select option[value^='1260024|']").wait_for(state='attached',timeout=60000)
 page.locator('#panel-search select').select_option('1260024|rune');page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#equip-100 .short-number').fill('9');page.locator('#equip-100 .short-number').press('Tab')
 page.locator('#equip-100 .category-field select').select_option('2')
 page.locator('#equip-100 .category-preset input').fill('真正石碑測試')
 page.locator('#equip-100 .category-preset button').first.click();page.locator('#status span',has_text='已儲存').wait_for()
 assert (temp/'equip_presets'/'真正石碑測試.rune_tablet.json').exists()
 page.locator('#equip-100 .category-field').get_by_role('button',name='清空',exact=True).click()
 page.locator('#equip-100 .category-preset button').last.click();page.locator('dialog.equipment-preset-dialog select').select_option('真正石碑測試');page.locator('dialog.equipment-preset-dialog').get_by_role('button',name='讀取',exact=True).click();page.locator('#status span',has_text='已開啟').wait_for()
 assert page.locator('#equip-100 .category-field select').input_value()=='2'
 assert page.locator('#equip-100 .short-number').input_value()=='9'
 page.locator('#equip-101 button.name-field').first.click();inp.fill('白色騎士寵物蛋');page.locator("#panel-search select option").nth(1).wait_for(state='attached',timeout=60000)
 pet_value=page.locator('#panel-search select option').nth(1).get_attribute('value')
 page.locator('#panel-search select').select_option(pet_value);page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#equip-101 .category-field select').select_option('4')
 page.locator('#equip-101 .category-preset input').fill('真正寵物測試');page.locator('#equip-101 .category-preset button').first.click();page.locator('#status span',has_text='已儲存').wait_for()
 assert (temp/'equip_presets'/'真正寵物測試.pet_egg.json').exists()
 page.locator('#equip-100').scroll_into_view_if_needed()
 page.emulate_media(color_scheme='dark')
 page.screenshot(path=str(shots/'ro-category-presets-dark.png'))
 page.emulate_media(color_scheme='light')
 page.screenshot(path=str(shots/'ro-category-presets-light.png'))
 # Select a real damage-capable learned profile skill. Non-damage learned
 # rows may remain in the skill tree but must never leak into the attack list.
 page.locator('#tab-character').click();page.get_by_role('button',name='技能表',exact=True).click();page.locator('[data-skill-id="2214"]').first.click(timeout=60000)
 page.get_by_role('button',name='關閉',exact=True).click()
 page.locator('#tab-equipment').click()
 page.locator('#equip-102 .category-preset input').fill('真正技能測試');page.locator('#equip-102 .category-preset button').first.click();page.locator('#status span',has_text='已儲存').wait_for()
 assert (temp/'equip_presets'/'真正技能測試.skill.json').exists()
 page.locator('#tab-damage').click()
 page.locator('[data-damage-skill] option').nth(1).wait_for(state='attached',timeout=60000)
 eligible=next(resp['ok']['damageSkills'] for c,a,resp in reversed(calls) if c=='character_stats' and resp.get('ok',{}).get('damageSkills'))
 choices=[json.loads(v) for v in page.locator('[data-damage-skill] option').evaluate_all("nodes=>nodes.map(n=>n.value).filter(Boolean)")]
 assert all(any(row['id']==id for row in eligible) for id,level in choices)
 page.locator('[data-damage-skill]').select_option(json.dumps(choices[0],separators=(',',':')))
 assert page.locator('#damage-skill-level').input_value()==str(choices[0][1])
 # Actual computed effects for occupied current slot, not original Lua text.
 page.locator('#tab-current_effect').click();page.locator('#equip-10 button.name-field').first.click();inp.fill('400958')
 page.locator("#panel-search select option[value^='400958|']").wait_for(state='attached',timeout=60000)
 page.locator('#panel-search select').select_option('400958|equipment');page.get_by_role('button',name='套用',exact=True).click()
 page.locator('#equip-10 .short-number').fill('13');page.locator('#equip-10 .short-number').press('Tab')
 page.locator('#equip-10 .short-grade').select_option('4')
 page.locator('#source-current_effect .effect-value',has_text='MATK +220').wait_for(timeout=60000)
 page.screenshot(path=str(shots/'ro-evaluated-effects.png'))
 # Restore shield active selection for original equipment preset test.
 page.locator('#equip-3 button.name-field').first.click()
 # Native standalone preset write from original per-slot row
 page.locator('#equip-3 .preset-strip input').fill('真正裝備測試')
 page.locator('#equip-3 .preset-strip button').first.click()
 page.locator('#status span',has_text='已儲存').wait_for(timeout=30000)
 preset=temp/'equip_presets'/'真正裝備測試.left_hand.json';assert preset.exists()
 # Actual typed skill profile and buff source browsing
 page.locator('#tab-character').click();page.get_by_role('button',name='技能表',exact=True).click()
 page.locator('dialog .skill-tree-card').first.wait_for(timeout=30000)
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
 assert any(c=='item_sources' and 'ok' in resp for c,a,resp in calls);print('PASS native source catalog, all items, contextual lookup, direct advanced enchant, categorized presets, damage skill filter, actual evaluated effects, equipment preset, Save As/Current, legacy open',flush=True)
 b.close()
p.terminate()
