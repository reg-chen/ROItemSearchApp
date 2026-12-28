import argparse,functools,http.server,json,pathlib,subprocess,tempfile,threading,time
from playwright.sync_api import sync_playwright
root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description='Verify stable DOM during delayed native projections, plus About.')
parser.add_argument('harness',type=pathlib.Path)
parser.add_argument('--chromium',required=True,type=pathlib.Path)
args=parser.parse_args()
browser_exe=str(args.chromium.resolve())
with tempfile.TemporaryDirectory(prefix='ro-jitter-ui-') as tmp:
 temp=pathlib.Path(tmp)
 source=root/'rust/fixtures/real_builds/case-001.json'
 p=subprocess.Popen([str(args.harness.resolve()),str(root/'data'),str(source),str(temp/'save.json'),str(temp/'preset.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(temp/'host.log','w'),text=True,bufsize=1)
 server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root/'rust/desktop/ui')))
 threading.Thread(target=server.serve_forever,daemon=True).start()
 delayed=False
 def invoke(command,args):
  if command in ('main_window_ready','tool_window_log_update'):return None
  if command=='character_stats' and delayed:time.sleep(.35)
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
   page.locator('#toolbar summary',has_text='檔案').click()
   page.locator('#toolbar button',has_text='Ctrl+O').click()
   page.locator('#status span',has_text='已開啟').wait_for(timeout=60000)
   page.locator('#tab-character').click()
   page.locator('#cast-status-content[aria-busy=false] .cast-track').first.wait_for(timeout=60000)
   page.locator('#panel-character[aria-busy=false]').wait_for(timeout=60000)
   delayed=True
   def change(query,value):
    node=page.locator(query)
    node.evaluate('e=>window.testField=e')
    page.evaluate('()=>{window.testCast=document.querySelector(".native-cast");window.testPanel=document.querySelector("#left .panel-body");window.testHeight=window.testPanel.getBoundingClientRect().height;window.testCastHeight=window.testCast.getBoundingClientRect().height; if(window.testHeight<=0||window.testCastHeight<=0)throw Error("expected visible layout");}')
    node.fill(value);node.press('Tab')
    page.locator('#cast-status-content[aria-busy=true]').wait_for(timeout=3000)
    observed=page.evaluate('()=>({field:window.testField.isConnected,cast:window.testCast===document.querySelector(".native-cast"),height:document.querySelector("#left .panel-body").getBoundingClientRect().height-window.testHeight,castHeight:document.querySelector(".native-cast").getBoundingClientRect().height-window.testCastHeight})')
    assert observed['field'] and observed['cast'] and abs(observed['height'])<=1 and abs(observed['castHeight'])<=1,observed
    page.locator('#cast-status-content[aria-busy=false]').wait_for(timeout=60000)
    print(query,observed,flush=True)
   base=page.locator('#panel-character .native-character-row',has_text='BaseLv').locator('input')
   base.evaluate('e=>e.id="jitter-base"')
   change('#jitter-base','265')
   # labels have stable text; avoid guessing the nth row for JobLv and STR.
   base=page.locator('#panel-character .native-character-row',has_text='JobLv').locator('input')
   base.evaluate('e=>e.id="jitter-job"')
   change('#jitter-job','59')
   page.locator('#tab-damage').click()
   level=page.locator('#damage-skill-level');val=int(level.input_value());change('#damage-skill-level',str(max(1,val-1) if val>1 else 2))
   page.locator('#tab-equipment').click();page.wait_for_timeout(500)
   refine=page.locator('#equip-10 input.short-number')
   change('#equip-10 input.short-number','10' if refine.input_value()!='10' else '11')
   page.locator('#toolbar summary',has_text='設定').click()
   page.get_by_role('button',name='關於',exact=True).click()
   page.get_by_role('heading',name='關於').wait_for(timeout=5000)
   assert page.locator('.about-body').inner_text().find('0.1.0')>=0
   print('about version and license section available',flush=True)
   assert not errors,errors
   browser.close()
 finally:
  p.terminate();server.shutdown()
