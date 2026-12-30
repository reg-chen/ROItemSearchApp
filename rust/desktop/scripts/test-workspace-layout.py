import argparse,functools,http.server,json,pathlib,subprocess,tempfile,threading
from playwright.sync_api import sync_playwright
root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description='Verify damage groups, original quick locator, and responsive spacing against native catalog projections.')
parser.add_argument('harness',type=pathlib.Path)
parser.add_argument('--chromium',required=True,type=pathlib.Path)
args=parser.parse_args()
browser_exe=str(args.chromium.resolve())
with tempfile.TemporaryDirectory(prefix='ro-followup-ui-') as tmp:
 temp=pathlib.Path(tmp)
 source=root/'rust/fixtures/real_builds/case-001.json'
 p=subprocess.Popen([str(args.harness.resolve()),str(root/'data'),str(source),str(temp/'save.json'),str(temp/'preset.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(temp/'host.log','w'),text=True,bufsize=1)
 server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root/'rust/desktop/ui')))
 threading.Thread(target=server.serve_forever,daemon=True).start()
 def invoke(command,args):
  if command in ('main_window_ready','tool_window_log_update'):return None
  p.stdin.write(json.dumps({'command':command,'args':args})+'\n');p.stdin.flush()
  raw=p.stdout.readline()
  if not raw:raise RuntimeError('host closed')
  result=json.loads(raw)
  if 'error' in result:raise RuntimeError(result['error'])
  return result['ok']
 try:
  with sync_playwright() as pw:
   browser=pw.chromium.launch(executable_path=browser_exe,headless=True,args=['--no-sandbox'])
   page=browser.new_page(viewport={'width':1510,'height':900},color_scheme='dark')
   errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
   page.expose_function('rustInvoke',invoke)
   page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
   page.goto(f'http://127.0.0.1:{server.server_port}/')
   page.locator('#toolbar summary',has_text='檔案').wait_for(timeout=60000)
   page.locator('#toolbar summary',has_text='設定').click()
   page.locator('#toolbar button',has_text='語系').click()
   language=page.locator('dialog.compact-settings-dialog')
   language.wait_for()
   assert 260<=language.bounding_box()['width']<=310
   language.locator('select').select_option('en-US')
   assert language.get_attribute('aria-label')=='Language'
   language.locator('select').select_option('zh-TW')
   assert language.get_attribute('aria-label')=='語系'
   language.locator('button').click()
   language.wait_for(state='detached')
   page.locator('#toolbar summary',has_text='檔案').click()
   page.locator('#toolbar button',has_text='Ctrl+O').click()
   page.locator('#status span',has_text='已開啟').wait_for(timeout=60000)
   page.locator('#tab-damage').click()
   page.locator('[data-damage-skill] optgroup').nth(1).locator('option').first.wait_for(state='attached',timeout=60000)
   groups=page.locator('[data-damage-skill] optgroup').evaluate_all('(nodes)=>nodes.map(n=>({label:n.label,count:n.options?.length??n.querySelectorAll("option").length}))')
   assert len(groups)==2 and all(x['count']>0 for x in groups),groups
   learned=page.locator('[data-damage-skill] optgroup').nth(1).locator('option').first.get_attribute('value')
   page.locator('[data-damage-skill]').select_option(learned)
   assert json.loads(page.locator('[data-damage-skill]').input_value())[2]=='learned'
   print('groups',groups,flush=True)
   page.locator('#tab-equipment').click()
   page.wait_for_timeout(800)
   page.locator('.part-nav-trigger').hover()
   page.locator('#part-nav-popup:popover-open').wait_for(timeout=5000)
   assert page.locator('.part-nav-row').count()==6
   assert page.locator('.part-nav-row button').count()==24
   page.locator('.part-nav-row').nth(3).locator('button').last.click()
   page.locator('#equip-33.part-nav-flash').wait_for(timeout=3000)
   assert page.locator('#part-nav-popup:popover-open').count()==0
   print('locator 6x4, smooth-scroll highlighted slot 33',flush=True)
   page.locator('#tab-search').click()
   for width in [1510,1200,1024]:
    page.set_viewport_size({'width':width,'height':900})
    page.wait_for_timeout(80)
    result=page.evaluate('''() => {const a=document.querySelector('.workspace-external'),b=document.querySelector('.workspace-description'),p=document.querySelector('#panel-search');return {gap:b.getBoundingClientRect().top-a.getBoundingClientRect().bottom,overflow:p.scrollWidth>p.clientWidth+2}}''')
    assert result['gap']>=5 and not result['overflow'],(width,result)
    print('search layout',width,result,flush=True)
   assert not errors,errors
   browser.close()
 finally:
  p.terminate();server.shutdown()
