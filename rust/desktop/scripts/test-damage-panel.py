"""End-to-end damage editor UI with actual Rust catalog/persistence harness."""
import argparse, functools, http.server, json, pathlib, subprocess, tempfile, threading
from playwright.sync_api import sync_playwright
root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('harness',type=pathlib.Path)
parser.add_argument('--chromium',required=True,type=pathlib.Path)
parser.add_argument('--screenshots',type=pathlib.Path)
args=parser.parse_args()
temp=pathlib.Path(tempfile.mkdtemp(prefix='ro-damage-browser-'))
shots=args.screenshots or temp;shots.mkdir(parents=True,exist_ok=True)
saved=temp/'saved.json'
p=subprocess.Popen([str(args.harness.resolve()),str(root/'data'),str(root/'rust/fixtures/real_builds/case-028.json'),str(saved),str(temp/'preset.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(temp/'host.log','w'),text=True,bufsize=1)
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root/'rust/desktop/ui')))
threading.Thread(target=server.serve_forever,daemon=True).start()
calls=[]
def invoke(command,args):
 if command=='main_window_ready':return None # Browser has no HWND to reveal.
 p.stdin.write(json.dumps({'command':command,'args':args})+'\n');p.stdin.flush()
 raw=p.stdout.readline()
 if not raw:raise RuntimeError('Rust host closed')
 response=json.loads(raw);calls.append((command,args,response))
 if 'error' in response:raise RuntimeError(response['error'])
 return response['ok']
try:
 with sync_playwright() as pw:
  browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=['--no-sandbox'])
  page=browser.new_context(viewport={'width':1510,'height':900},color_scheme='light').new_page()
  errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
  page.expose_function('rustInvoke',invoke)
  page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
  page.goto(f'http://127.0.0.1:{server.server_port}/')
  page.locator('#toolbar summary',has_text='檔案').wait_for(timeout=60000)
  page.locator('#toolbar summary',has_text='檔案').click()
  page.locator('#toolbar button',has_text='Ctrl+O').click()
  page.locator('#status span',has_text='已開啟').wait_for(timeout=60000)
  page.locator('#tab-damage').click()
  panel=page.locator('#panel-damage')
  panel.locator('[data-damage-skill] option').nth(1).wait_for(state='attached',timeout=60000)
  vals=panel.locator('[data-damage-skill] option').all()
  print('damage skill options',len(vals),flush=True)
  assert len(vals)>1
  # Select a real native official source skill, then inspect formula metadata.
  current=panel.locator('[data-damage-skill]').input_value()
  choice=next((v.get_attribute('value') for v in vals[1:] if v.get_attribute('value')!=current),None)
  if choice:panel.locator('[data-damage-skill]').select_option(choice)
  formula=panel.get_by_role('textbox',name='技能公式',exact=True)
  assert formula.input_value()!=''
  print('source formula',formula.input_value()[:100],flush=True)
  assert panel.get_by_role('textbox',name='技能 %',exact=True).get_attribute('readonly') is not None
  assert panel.get_by_role('textbox',name='傷害次數',exact=True).get_attribute('readonly') is not None
  assert panel.locator('.damage-special input[type=checkbox]').count()==10
  panel.locator('.damage-special input[type=checkbox]').first.set_checked(True)
  formula.fill('123+WeaponWeight');formula.press('Tab')
  panel.get_by_role('spinbutton',name='武器重量').fill('111')
  panel.get_by_role('spinbutton',name='武器重量').press('Tab')
  page.on('dialog', lambda dialog: dialog.accept())
  panel.get_by_role('button',name='儲存比對基準').click()
  panel.get_by_role('checkbox',name='持續比對').check()
  panel.get_by_role('button',name='手動執行比對').click()
  assert panel.get_by_role('status').inner_text().startswith('傷害／減傷計算尚未實作')
  # Local native identity and original raw monster source values stay intact.
  assert panel.locator('.damage-monster-button').inner_text().startswith('查詢怪物 (')
  panel.get_by_role('spinbutton',name='怪物 LUK').fill('57')
  panel.get_by_role('spinbutton',name='怪物 LUK').press('Tab')
  page.get_by_role('combobox',name='減傷倍率').select_option('10')
  page.screenshot(path=str(shots/'damage-light.png'))
  page.locator('#tab-defense').click()
  defense=page.locator('#panel-defense')
  defense.get_by_role('combobox',name='受攻擊屬性').select_option('4')
  page.screenshot(path=str(shots/'defense-light.png'))
  page.locator('#tab-damage').click()
  assert panel.get_by_role('spinbutton',name='武器重量').input_value()=='111'
  # Actual selected native save, not local storage.
  page.locator('#toolbar summary',has_text='檔案').click()
  page.locator('#toolbar button',has_text='另存新檔').click()
  page.locator('#status span',has_text='已儲存').wait_for(timeout=60000)
  raw=json.loads(saved.read_text());combat=raw['_roitemsearch_combat']
  assert combat['special']['wanzih'] is True
  assert combat['skill_weights']['weapon']==111
  assert combat['monster_attack_element']==4
  assert combat['damage_multiplier_percent']==10
  assert raw['details']['formula_override']=='123+WeaponWeight'
  assert combat['monster']['monster_id']==3503
  page.emulate_media(color_scheme='dark')
  page.screenshot(path=str(shots/'damage-dark.png'))
  assert not errors,errors
  print('PASS actual source formula and combat editor saved',saved,flush=True)
  browser.close()
finally:
 p.terminate();server.shutdown()
