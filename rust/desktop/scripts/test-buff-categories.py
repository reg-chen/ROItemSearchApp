import argparse,functools,http.server,json,pathlib,subprocess,tempfile,threading
from playwright.sync_api import sync_playwright
root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description='Verify NPC/food/skill regular filters and checked-state preservation against native catalog projections.')
parser.add_argument('harness',type=pathlib.Path)
parser.add_argument('--chromium',required=True,type=pathlib.Path)
args=parser.parse_args()
browser_exe=str(args.chromium.resolve())
with tempfile.TemporaryDirectory(prefix='ro-buff-ui-') as tmp:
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
   page.set_default_timeout(120000)
   errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
   page.expose_function('rustInvoke',invoke)
   page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
   page.goto(f'http://127.0.0.1:{server.server_port}/')
   page.locator('#toolbar summary',has_text='檔案').wait_for(timeout=60000)
   page.locator('#toolbar summary',has_text='檔案').click()
   page.locator('#toolbar button',has_text='Ctrl+O').click()
   page.locator('#status span',has_text='已開啟').wait_for(timeout=60000)
   page.locator('#tab-buff').click()
   page.locator('[data-buff-priority] [data-buff-id]').first.wait_for(timeout=60000)
   page.locator('[data-buff-regular] [data-buff-id]').first.wait_for(timeout=60000)
   first=page.locator('[data-buff-priority] [data-buff-id]').first
   first.evaluate('e=>window.priorityBefore=e')
   page.locator('[data-buff-category=npc]').click()
   assert page.locator('[data-buff-category=npc]').get_attribute('aria-pressed')=='true'
   assert first.evaluate('e=>e===window.priorityBefore')
   npcs=page.locator('[data-buff-regular] [data-buff-id]')
   assert npcs.count()==12,npcs.count()
   assert npcs.locator('svg.buff-category-icon').count()==12
   select=page.locator('[data-buff-regular] label',has_text='露那佛瑪的祝福(攻擊力)').locator('input')
   select.scroll_into_view_if_needed()
   select.evaluate('e=>{window.clickedBuff=e;window.buffPanel=e.closest(".panel-body");window.buffScroll=window.buffPanel.scrollTop;window.buffRect=e.getBoundingClientRect().top;window.buffWorkspace=document.querySelector("#workspace").getBoundingClientRect().height;window.buffHeader=window.buffPanel.querySelector(".buff-search-sticky");}')
   select.check()
   assert select.evaluate('e=>e===window.clickedBuff && e.checked')
   page.locator('#cast-status-content[aria-busy=false]').wait_for(timeout=60000)
   assert select.evaluate('e=>e===window.clickedBuff && e.checked && e.isConnected && Math.abs(window.buffPanel.scrollTop-window.buffScroll)<=2 && Math.abs(e.getBoundingClientRect().top-window.buffRect)<=2 && Math.abs(document.querySelector("#workspace").getBoundingClientRect().height-window.buffWorkspace)<=1')
   assert page.locator('.buff-search-sticky').evaluate('e=>getComputedStyle(e).position==="sticky" && e.getBoundingClientRect().top>=window.buffPanel.getBoundingClientRect().top-1')
   page.locator('[data-buff-category=food]').click()
   assert page.locator('[data-buff-category=food]').get_attribute('aria-pressed')=='true'
   assert page.locator('[data-buff-regular] label',has_text='露那佛瑪的祝福(攻擊力)').count()==0
   page.locator('[data-buff-category=npc]').click()
   assert page.locator('[data-buff-regular] label',has_text='露那佛瑪的祝福(攻擊力)').locator('input').is_checked()
   assert page.locator('[data-buff-regular] label').evaluate_all(r"(rows)=>rows.every(r=>!/^\s*(npc|food|skill)\b/i.test(r.textContent))")
   page.locator('[data-buff-category=all]').click()
   cart=page.locator('[data-movement-buff="cart:true"] input')
   cart.scroll_into_view_if_needed()
   cart.evaluate('e=>window.cartBefore=e')
   previous=cart.is_checked()
   cart.set_checked(not previous)
   page.locator('#cast-status-content[aria-busy=false]').wait_for(timeout=60000)
   assert cart.evaluate('e=>e===window.cartBefore && e.isConnected')
   cart.set_checked(previous)
   page.locator('#cast-status-content[aria-busy=false]').wait_for(timeout=60000)
   assert cart.evaluate('e=>e===window.cartBefore && e.isConnected')
   page.locator('#tab-damage').click()
   mode=page.locator('#panel-damage .calculation-display-select')
   assert mode.evaluate('e=>e.parentElement.classList.contains("damage-formula-controls") && Math.abs(e.getBoundingClientRect().bottom-e.parentElement.querySelector("#calculation-percent").getBoundingClientRect().bottom)<=1')
   assert page.locator('#panel-damage .calculation-display-controls').count()==0
   assert mode.evaluate('e=>!CSS.supports("appearance","base-select") || (getComputedStyle(e).appearance==="base-select" && getComputedStyle(e,"::picker(select)").borderRadius==="7px")')
   mode.select_option('text')
   assert mode.input_value()=='text'
   page.locator('#tab-defense').click()
   assert page.locator('#panel-defense .survival-details').evaluate('e=>e.open')
   assert page.locator('#panel-defense .defense-detail-mode .calculation-display-select').count()==1
   print('NPC 12 rows, category icons, Buff/auxiliary DOM and scroll stability, sticky search, compact shared report selector and rounded picker PASS',flush=True)
   assert not errors,errors
   browser.close()
 finally:
  p.terminate();server.shutdown()
