import argparse, functools, http.server, pathlib, threading
from playwright.sync_api import sync_playwright
parser=argparse.ArgumentParser(description='Actual report theme and plain-text selection regression')
parser.add_argument('--chromium',type=pathlib.Path,required=True)
args=parser.parse_args()
ui=pathlib.Path(__file__).resolve().parents[1] / 'ui'
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(ui)))
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
 with sync_playwright() as pw:
  browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=['--no-sandbox'])
  page=browser.new_page();page.goto(f'http://127.0.0.1:{server.server_port}/')
  data=page.evaluate(r"""async()=>{const {paintCalculationText}=await import('/views/calculation.js');const n=document.createElement('div');n.className='native-textbox results-text';document.body.append(n);const text='角色防禦\nDEF: 216 + 1586\nMDEF: 282 + 135';paintCalculationText(n,text);const colors=[];for(const theme of ['light','dark']){const mode=document.querySelectorAll('#toolbar .toolbar-end select')[1];mode.value=theme;mode.dispatchEvent(new Event('change',{bubbles:true}));colors.push([...n.children].map(e=>getComputedStyle(e).color));}const range=document.createRange();range.selectNodeContents(n);const selection=getSelection();selection.removeAllRanges();selection.addRange(range);return {colors,selected:selection.toString(),text:n.textContent};}""")
  assert data['colors'][0][0]!=data['colors'][0][1] and data['colors'][1][0]!=data['colors'][1][1],data
  assert data['colors'][0][0]!=data['colors'][1][0],data
  assert data['selected']==data['text'],data
  print('PASS real report text color and selection',data['colors'])
  browser.close()
finally:server.shutdown()
