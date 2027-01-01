"""Real Rust host rotation catalog and calculation behind original tool-window UI."""
import argparse,functools,http.server,json,pathlib,subprocess,tempfile,threading
from playwright.sync_api import sync_playwright
root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('harness',type=pathlib.Path)
parser.add_argument('--chromium',default='/usr/bin/chromium')
args=parser.parse_args()
temp=pathlib.Path(tempfile.mkdtemp(prefix='ro-rotation-fidelity-'))
p=subprocess.Popen([str(args.harness.resolve()),str(root/'data'),str(root/'rust/fixtures/real_builds/case-003.json'),str(temp/'saved.json'),str(temp/'preset.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(temp/'host.log','w'),text=True,bufsize=1)
calls=[]
def actual(command,args):
 p.stdin.write(json.dumps({'command':command,'args':args})+'\n');p.stdin.flush()
 response=json.loads(p.stdout.readline());calls.append((command,args,response))
 if 'error' in response:raise RuntimeError(response['error'])
 return response['ok']
session=actual('project_open',{})
project={'id':1,'name':'case-003','nativeId':session['id'],'draft':session['draft']}
# This old project has name but no saved skill level. Simulate the actual
# main editor choice from the frozen fixture, not an inferred default.
project['draft']['attackSkill']='5460';project['draft']['attackLevel']=10
def invoke(command,args):
 # Only platform window lifecycle/context is shimmed; selected project and
 # catalog/evaluation results are from the real Rust host.
 if command=='tool_window_context':return {'kind':'rotation','workspace':{'active':1,'projects':[project]}}
 if command in ('tool_window_ready','tool_window_close'):return None
 return actual(command,args)
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root/'rust/desktop/ui')))
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
 with sync_playwright() as pw:
  browser=pw.chromium.launch(executable_path=args.chromium,headless=True,args=['--no-sandbox'])
  page=browser.new_page(viewport={'width':1210,'height':840})
  errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
  page.expose_function('rustInvoke',invoke)
  page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
  page.goto(f'http://127.0.0.1:{server.server_port}/tool-window.html')
  card=page.locator('.rotation-card').first
  try:card.wait_for(timeout=60000)
  except Exception:
   print('body',page.locator('body').inner_text()[:3000],'calls',[(c,r.get('error')) for c,a,r in calls],'errors',errors,flush=True);raise
  title=card.locator('strong').inner_text()
  assert '#5460' not in title and 'Lv.10' in title,title
  print('card visible',title,flush=True)
  try:page.locator('.rotation-summary tbody tr').first.wait_for(timeout=60000)
  except Exception:
   print('body',page.locator('body').inner_text()[:3000],'calls',[(c,r.get('error')) for c,a,r in calls],'errors',errors,flush=True);raise
  print('actual card name',title,flush=True)
  result=next(r['ok'] for c,a,r in reversed(calls) if c=='project_rotation' and 'ok' in r)
  assert result['events'] and result['totalDamage']>0 and result['cards'][0]['appliedElement'] is not None
  assert page.locator('.rotation-timeline canvas').count()==1
  assert '#5460' not in page.locator('.rotation-summary tbody').inner_text()
  page.screenshot(path=str(temp/'rotation.png'))
  search=page.get_by_role('searchbox')
  search.fill('NV_BASIC')
  picker=page.locator('.rotation-picker select')
  assert picker.locator('option').count()==1
  page.locator('#rotation-options + .rotation-split .native-inline select').first.select_option('all')
  assert picker.locator('option').count()>1
  # Search an actual cross-job ID; name from source not ID-only.
  search.fill('5460')
  assert picker.locator('option').count()>1
  assert title.split('. ',1)[1].split(' Lv.',1)[0] in picker.locator('option').nth(1).inner_text()
  search.fill('')
  page.get_by_role('button',name='＋ 目前技能').click()
  assert page.locator('.rotation-card').count()==2
  page.locator('.rotation-card').nth(1).get_by_role('button',name='↑',exact=True).click()
  for _ in range(300):
   page.wait_for_timeout(100)
   if any(c=='project_rotation' and len(a['request']['cards'])==2 and a['request']['cards'][0]['entryId']==2 and 'ok' in r for c,a,r in calls):break
  assert any(c=='project_rotation' and len(a['request']['cards'])==2 and a['request']['cards'][0]['entryId']==2 and 'ok' in r for c,a,r in calls)
  assert not errors,errors
  print('PASS actual rotation names, source filter, reorder and auto recalculation',temp,flush=True)
  browser.close()
finally:
 p.terminate();server.shutdown()
