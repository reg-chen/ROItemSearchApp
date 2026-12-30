"""Actual Chromium/native Rust character status and source timing integration."""
import argparse, functools, http.server, json, pathlib, subprocess, tempfile, threading
from playwright.sync_api import sync_playwright
root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('harness',type=pathlib.Path)
parser.add_argument('--chromium',required=True,type=pathlib.Path)
parser.add_argument('--screenshots',type=pathlib.Path)
args=parser.parse_args()
temp=pathlib.Path(tempfile.mkdtemp(prefix='ro-cast-status-browser-'))
shots=args.screenshots or temp;shots.mkdir(parents=True,exist_ok=True)
p=subprocess.Popen([str(args.harness.resolve()),str(root/'data'),str(root/'rust/fixtures/real_builds/case-028.json'),str(temp/'saved.json'),str(temp/'preset.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(temp/'host.log','w'),text=True,bufsize=1)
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
def timing_info(skill=None,level=None):
 return next((r['ok']['castInfo'] for c,a,r in reversed(calls) if c=='character_stats' and 'ok' in r and r['ok'].get('castInfo',{}).get('aspd') and (skill is None or (r['ok']['castInfo'].get('timing') or {}).get('skillId')==skill) and (level is None or (r['ok']['castInfo'].get('timing') or {}).get('level')==level)),None)
try:
 with sync_playwright() as pw:
  browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=['--no-sandbox'])
  page=browser.new_context(viewport={'width':1510,'height':900},color_scheme='light').new_page()
  errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
  page.expose_function('rustInvoke',invoke)
  page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
  page.goto(f'http://127.0.0.1:{server.server_port}/')
  page.locator('#toolbar summary',has_text='檔案').wait_for(timeout=60000)
  page.locator('#panel-character select').first.select_option('4255',timeout=60000)
  status=page.locator('#cast-status-content')
  status.locator('[data-cast-track=aspd]').wait_for(timeout=60000)
  initial=timing_info()
  assert initial and initial['noCast'] and initial['aspd'] and initial['timing'] is None
  assert initial['timingError']=='no_skill_selected'
  page.locator('#tab-damage').click()
  choice=page.locator('[data-damage-skill] option[value=\'["2214",5]\']')
  choice.wait_for(state='attached',timeout=60000)
  page.locator('[data-damage-skill]').select_option(choice.get_attribute('value'))
  for _ in range(300):
   page.wait_for_timeout(100)
   if timing_info('2214',5):break
  info=timing_info('2214',5);assert info, 'actual source timing not returned'
  actual=info['timing'];assert actual['skillId']=='2214' and actual['level']==5
  print('actual timing:',actual,'ASPD:',info['aspd'],'stat no-cast:',info['noCast'],flush=True)
  # Reactivity and original visual modes, without relying on fake defaults.
  assert status.locator('[data-cast-track=aspd]').count()==1
  page.screenshot(path=str(shots/'timing-bar.png'))
  page.locator('.native-cast').get_by_role('button',name='文字').click()
  assert status.locator('[data-cast-track]').count()==0
  cells=status.locator('.cast-text-timing-cell')
  assert cells.count()==6
  rects=cells.evaluate_all("nodes=>nodes.map(n=>{const r=n.getBoundingClientRect();return [r.left,r.right,r.top]})")
  for a,b in ((0,2),(0,4),(1,3),(1,5)):
   assert all(abs(rects[a][i]-rects[b][i])<1 for i in (0,1)),rects
  assert abs(rects[4][2]-rects[5][2])<1
  assert '固詠' in cells.nth(0).inner_text() and 'ASPD' in cells.nth(4).inner_text() and '技能頻率' in cells.nth(5).inner_text()
  assert info['noCast']['score'] in status.inner_text()
  page.screenshot(path=str(shots/'timing-text.png'))
  page.locator('#damage-skill-level').fill('3')
  page.locator('#damage-skill-level').press('Tab')
  for _ in range(300):
   page.wait_for_timeout(100)
   if timing_info('2214',3):break
  assert timing_info('2214',3), 'actual level-specific timing not returned'
  page.locator('.native-cast').get_by_role('button',name='長條').click()
  page.emulate_media(color_scheme='dark')
  status.locator('[data-cast-track=aspd]').wait_for(timeout=60000)
  page.screenshot(path=str(shots/'timing-bar-dark.png'))
  assert not errors,errors
  print('PASS real no-cast/ASPD and skill timing on actual editor; bar and text',shots,flush=True)
  browser.close()
finally:
 p.terminate();server.shutdown()
