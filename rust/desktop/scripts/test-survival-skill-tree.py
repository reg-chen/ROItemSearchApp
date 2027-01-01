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
 if command=='main_window_ready':return None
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
 from playwright.sync_api import expect
 page.locator('#tab-character').click(timeout=60000)
 panel=page.locator('#panel-character')
 panel.locator('select').first.select_option('4255')
 expect(panel.locator('output[data-allocation-points]')).to_have_text('素質點：4151/4151｜特性點：292/292',timeout=60000)
 expect(panel.locator('[data-stat-next-cost]')).to_have_count(6)
 expect(panel.locator('[data-stat-next-cost=STR]')).to_have_text('2')
 expect(panel.locator('.stat-trait-heading')).to_have_text('特性素質')
 merge=panel.get_by_role('checkbox',name='合併職業跟裝備加成點數')
 legend=panel.locator('[data-stat-component-legend]')
 merge.check()
 expect(legend.locator('span').first).to_have_text('加成')
 expect(legend.locator('span').nth(1)).to_be_hidden()
 expect(legend.locator('span').nth(2)).to_be_hidden()
 merge.uncheck()
 expect(legend.locator('span').first).to_have_text('職業')
 expect(legend.locator('span').nth(1)).to_be_visible()
 expect(legend.locator('span').nth(2)).to_be_visible()
 page.locator('#tab-defense').click(timeout=60000)
 summary=page.locator('#survival-summary')
 expect(summary.locator('h3').first).to_have_text('生存摘要',timeout=60000)
 expect(summary.locator('.calculation-visual-label').first).to_have_text('近距離承傷',timeout=60000)
 expect(summary.locator('.calculation-visual-label')).to_have_count(20,timeout=60000)
 result=next((r['ok']['calculation'] for c,_,r in reversed(calls) if c=='character_stats' and r.get('ok',{}).get('calculation',{}).get('survival')),None)
 assert result is not None
 rows=summary.evaluate("e=>Object.fromEntries([...e.querySelectorAll('.calculation-visual-label')].map(x=>[x.textContent,x.nextElementSibling.textContent]))")
 assert rows['FLEE'].replace(',','')==str(int(result['survival']['flee'])),rows
 assert rows['HP 平均 / 秒']!='—',rows
 # A resizable result pane must use its actual width, not the window width.
 # Full-width cards must remain stacked; only their metric grids reflow.
 layout=summary.evaluate('''e=>{
  const panel=e.closest('.panel-body'),old=panel.style.cssText;
  const measure=width=>{
   panel.style.width=width+'px';
   panel.style.maxWidth='none';
   const cards=[...e.querySelectorAll('.calculation-visual-card')];
   const marks=[...cards[0].querySelectorAll('.is-emphasis')];
   const rect=n=>{const r=n.getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height};};
   const detailMetrics=cards.slice(1).map(card=>{
    const grid=card.querySelector('.calculation-visual-grid'),rows=[...grid.children];
    return {columns:getComputedStyle(grid).gridTemplateColumns.split(' ').length,
     firstRows:rows.slice(0,2).map(rect),firstMetric:[...rows[0].children].map(rect)};
   });
   return {display:getComputedStyle(e).display,cards:cards.map(rect),marks:marks.map(rect),detailMetrics};
  };
  try{return [measure(697),measure(560),measure(385),measure(300)];}finally{panel.style.cssText=old;}
 }''')
 wide,compact,medium,narrow=layout
 assert wide['display']=='grid',wide
 assert len({round(r['y']) for r in wide['marks']})==1,wide
 for size in [wide,compact,medium,narrow]:
  assert size['cards'][0]['y']<size['cards'][1]['y']<size['cards'][2]['y'],size
  assert all(abs(card['w']-size['cards'][0]['w'])<2 for card in size['cards'][1:]),size
  assert all(abs(card['x']-size['cards'][0]['x'])<2 for card in size['cards'][1:]),size
 for size in [wide,compact]:
  for metrics in size['detailMetrics']:
   assert metrics['columns']==2,metrics
   a,b=metrics['firstRows'];assert abs(a['y']-b['y'])<3 and b['x']>a['x'],metrics
   label,value=metrics['firstMetric'];assert abs(label['y']-value['y'])<3 and value['x']>label['x'],metrics
 for size in [medium,narrow]:
  for metrics in size['detailMetrics']:
   assert metrics['columns']==1,metrics
   a,b=metrics['firstRows'];assert a['y']<b['y'],metrics
 assert len({round(r['y']) for r in medium['marks']})==1,medium
 assert medium['cards'][1]['y']<medium['cards'][2]['y'],medium
 assert len({round(r['y']) for r in narrow['marks']})==3,narrow
 assert not errors,errors
 details=page.locator('.survival-details')
 assert details.evaluate('e=>e.open')
 expect(page.locator('#calculation-defense')).to_be_visible()
 # Both report modes must grow naturally; the survival pane, not the
 # worksheet, handles scrolling even when the entire report is very long.
 report=page.locator('#calculation-defense')
 for mode in ['ui','text']:
  page.locator('.defense-detail-mode select').select_option(mode)
  expect(report).to_be_visible()
  layout=report.evaluate('''e=>{
   const panel=e.closest('.panel-body'),old=panel.style.cssText;
   try{
    panel.style.height='480px';panel.style.maxHeight='480px';panel.style.flex='none';
    const style=getComputedStyle(e),initial=e.scrollTop;
    e.scrollTop=100;
    const innerScroll=e.scrollTop;
    e.scrollTop=initial;
    panel.scrollTop=panel.scrollHeight;
    const visible=panel.scrollTop>0;
    return {maxHeight:style.maxHeight,flexBasis:style.flexBasis,overflow:style.overflowY,
     height:e.clientHeight,content:e.scrollHeight,innerScroll,visible};
   }finally{panel.style.cssText=old;panel.scrollTop=0;}
  }''')
  assert layout['maxHeight']=='none' and layout['flexBasis']=='auto',layout
  assert layout['overflow']=='visible' and layout['height']>=layout['content']-1,layout
  assert layout['innerScroll']==0 and layout['visible'],layout
 details.locator('summary').click()
 assert not page.locator('#calculation-defense').is_visible()
 details.locator('summary').click()
 expect(page.locator('#calculation-defense')).to_be_visible()
 # Both damage and defense use the same responsive card renderer. Exercise
 # actual card width rather than viewport width, including two long values,
 # a full-width formula, and a comparison. Rendering a presentation fixture
 # here tests layout only, not any calculation formula.
 layout=page.evaluate('''async()=>{
  const {paintCalculationReport}=await import('./views/calculation.js');
  const pane=document.createElement('div');pane.className='panel-body';pane.dataset.tab='damage';
  const report=document.createElement('div');report.className='results-text';pane.append(report);
  document.body.append(pane);
  const row=(label,value,opts={})=>({kind:'row',label,value,text:label+': '+value,...opts});
  const rows=[{kind:'heading',label:'基礎攻擊數值',variant:'detail',text:'基礎攻擊數值'},
   row('前MATK','1,417'),row('後MATK','1,869'),row('武器MATK','210'),row('裝備MATK+魔力','3,487'),
   row('技能公式','(350+650*10)*264/100',{wide:true}),
   row('總傷害','1,157,596,454',{emphasis:true}),
   row('單次傷害','1,157,596,454',{comparison:{before:'1,157,596,454',after:'1,312,179,435',detail:'(+13.35%)'}})];
  paintCalculationReport(report,rows,'ui');
  const measure=width=>{
   pane.style.width=width+'px';const card=report.querySelector('.calculation-visual-card');
   const grid=card.querySelector('.calculation-visual-grid'),items=[...grid.children];
   const rect=e=>{const r=e.getBoundingClientRect();return {x:r.x,y:r.y,w:r.width};};
   return {columns:getComputedStyle(grid).gridTemplateColumns.split(/\\s+/).length,
    rows:items.map(rect),grid:rect(grid),overflow:grid.scrollWidth-grid.clientWidth};
  };
  try{return [measure(350),measure(520),measure(900)];}finally{pane.remove();}
 }''')
 narrow,medium,wide=layout
 assert narrow['columns']==1,narrow
 assert narrow['rows'][0]['y']<narrow['rows'][1]['y'],narrow
 for size in [medium,wide]:
  assert size['columns']==2,size
  assert abs(size['rows'][0]['y']-size['rows'][1]['y'])<2,size
  assert size['rows'][0]['x']<size['rows'][1]['x'],size
  assert all(abs(x['w']-size['grid']['w'])<2 for x in size['rows'][4:]),size
  assert size['overflow']<=1,size
 # A long native option must not flow below its fixed-height closed control.
 picker=page.evaluate("""()=>{
  const select=document.createElement('select');select.style.cssText='width:145px;height:26px;min-height:26px';
  select.add(new Option('念力連擊攻擊 #5460 Lv.10','5460'));document.body.append(select);
  try{
   const style=getComputedStyle(select);
   return {whiteSpace:style.whiteSpace,overflow:style.overflowY,ellipsis:style.textOverflow,
    height:select.getBoundingClientRect().height,fullLabel:select.options[0].text};
  }finally{select.remove();}
 }""")
 assert picker['whiteSpace']=='nowrap' and picker['overflow']=='hidden' and picker['ellipsis']=='ellipsis',picker
 assert abs(picker['height']-26)<1 and picker['fullLabel'].endswith('Lv.10'),picker
 # The skill-tree shell uses the real DOM renderer. IPC is explicitly
 # mocked here because this Linux browser is not a Windows native window.
 skill=page.context.new_page()
 skill.expose_function('skillInvoke',lambda command,args: {
     'token':1,'scope':{'jobId':4255,'levels':[{'id':'1','level':9},{'id':'142','level':1},{'id':'681','level':1}]},
     'tree':{'groups':[['Magician']], 'nodes':[{'id':'6','code':'SM_BASH','name':'狂擊','maximum':10,'quest':False,'requires':[]}],
     'common_nodes':[{'id':'1','code':'NV_BASIC','name':'基本技能','maximum':9},{'id':'142','code':'NV_FIRSTAID','name':'緊急治療','maximum':1},{'id':'143','code':'NV_TRICKDEAD','name':'裝死','maximum':1}],
     'layout':[{'group':0,'index':4,'code':'SM_BASH'},{'group':0,'index':0,'code':'NV_BASIC'},{'group':0,'index':7,'code':'NV_FIRSTAID'},{'group':0,'index':14,'code':'NV_TRICKDEAD'}]},
     'descriptions':{'NV_BASIC':['基本技能說明'],'NV_FIRSTAID':['緊急治療說明'],'NV_TRICKDEAD':['初學者專用']},
     'extraDescriptions':{'681':['負重量技能說明']},'names':{'681':'負重量上升R'},
     'result':{'report':{'points':[{'maximum':49,'skill_cost':0,'used':0}],'violations':[]},'outside':[]}
 } if command=='skill_tree_window_context' else {})
 skill.add_init_script("globalThis.__TAURI__={core:{invoke:(c,a)=>window.skillInvoke(c,a??{})},event:{listen:async()=>()=>{}}};")
 skill.goto(f'http://127.0.0.1:{server.server_port}/skill-tree-window.html')
 expect(skill.locator('[data-common-skill-id]')).to_have_count(3)
 grid=skill.locator('.skill-tree-grid:visible').first
 wide=grid.bounding_box()['width']
 skill.set_viewport_size({'width':820,'height':900})
 narrow=grid.bounding_box()['width']
 assert wide>narrow+300,(wide,narrow)
 assert len(grid.evaluate('e=>getComputedStyle(e).gridTemplateColumns.split(/\s+/)'))==7
 skill.set_viewport_size({'width':1510,'height':900})
 for sid,row in [('1','1'),('142','2'),('143','3')]:
  assert skill.locator(f'[data-common-skill-id="{sid}"]').evaluate('e=>[e.style.gridColumn,e.style.gridRow]')==['1',row]
 expect(skill.locator('[data-common-skill-id="1"] output')).to_have_text('Lv 9/9')
 skill.locator('[data-common-skill-id="143"]').hover()
 expect(skill.get_by_text('初學者專用',exact=True)).to_be_visible()
 assert skill.locator('[data-common-skill-id="143"]').evaluate('e=>e.tagName')=='DIV'
 skill.locator('[data-stage-tab="extra"]').click()
 expect(skill.locator('.skill-tree-card:visible')).to_have_count(1)
 skill.locator('.skill-tree-card:visible').hover()
 expect(skill.get_by_text('負重量技能說明',exact=True)).to_be_visible()
 assert skill.locator('.skill-tree-card:visible').bounding_box()['height']<84
 print('PASS actual Core survival projection; common/extra skill layout and prepared tooltips',flush=True)
 b.close()
server.shutdown();p.terminate();p.wait(timeout=10)
