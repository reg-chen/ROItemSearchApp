"""Real Chromium renderer + portable Rust native IPC. OS dialog/WebView2 acceptance is separate."""
import argparse, functools, http.server, json, pathlib, subprocess, tempfile, threading
from playwright.sync_api import sync_playwright, expect

root=pathlib.Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('harness',type=pathlib.Path)
parser.add_argument('--chromium',required=True,type=pathlib.Path)
args=parser.parse_args()
with tempfile.TemporaryDirectory(prefix='ro-live-ui-') as folder:
    temp=pathlib.Path(folder)
    source=root/'rust/fixtures/real_builds/case-001.json'
    original=source.read_bytes()
    p=subprocess.Popen([str(args.harness.resolve()),str(root/'data'),str(source),str(temp/'saved.json'),str(temp/'preset.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,bufsize=1)
    server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(http.server.SimpleHTTPRequestHandler,directory=str(root/'rust/desktop/ui')))
    threading.Thread(target=server.serve_forever,daemon=True).start()
    calls=[]
    def invoke(command,arguments):
        if command=='main_window_ready':return None
        p.stdin.write(json.dumps({'command':command,'args':arguments},ensure_ascii=False)+'\n');p.stdin.flush()
        raw=p.stdout.readline()
        if not raw:raise RuntimeError('Rust IPC failed')
        response=json.loads(raw);calls.append((command,arguments,response))
        if 'error' in response:raise RuntimeError(response['error'])
        return response['ok']
    def latest(page,command,predicate=lambda x:True):
        for _ in range(300):
            result=next((r['ok'] for c,a,r in reversed(calls) if c==command and r.get('ok') is not None and predicate(r['ok'])),None)
            if result is not None:return result
            page.wait_for_timeout(100)
        raise AssertionError(f'no successful {command}')
    try:
        with sync_playwright() as pw:
            browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=['--no-sandbox'])
            page=browser.new_context(viewport={'width':1510,'height':900},color_scheme='dark').new_page()
            errors=[]
            page.on('pageerror',lambda e:errors.append(str(e)))
            page.expose_function('rustInvoke',invoke)
            page.add_init_script("globalThis.__TAURI__={core:{invoke:(command,args)=>window.rustInvoke(command,args??{})},event:{listen:async()=>()=>{}}};")
            page.goto(f'http://127.0.0.1:{server.server_port}/')
            latest(page,'project_new')
            page.locator('#workspace:not([inert])').wait_for(timeout=60000)
            page.keyboard.press('Control+o')
            opened=latest(page,'project_open')
            page.locator('#tab-damage').click(timeout=60000)
            data=latest(page,'character_stats',lambda r:bool(r.get('calculation',{}).get('damage')))
            damage=data['calculation']['damage']
            assert int(damage['totalMax'])>0
            expect(page.locator('#calculation-damage')).to_contain_text('總傷害:',timeout=60000)
            text=page.locator('#calculation-damage').inner_text()
            page.locator('#calculation-damage').click()
            page.keyboard.press('Control+A')
            assert page.evaluate('document.getSelection().toString()') == text
            page.keyboard.press('ArrowRight')
            assert f"{int(damage['totalMax']):,}" in text, text[:300]
            assert page.locator('#calculation-hits').input_value()==str(damage['segments'][0]['hits'])
            page.locator('#tab-defense').click()
            expect(page.locator('#calculation-defense')).to_contain_text('全段(近)減免後傷害',timeout=60000)
            assert data['calculation']['defense'] is not None
            # Real exported data from the same source draft; chooser emulated only.
            page.locator('#toolbar summary',has_text='檔案').click()
            page.locator('#toolbar button',has_text='另存 ROC').click(timeout=60000)
            latest(page,'project_export_roc')
            assert (temp/'saved.roc').is_file()
            # Baseline and comparison controls go through the actual shared facade.
            page.locator('#tab-damage').click()
            page.on('dialog', lambda dialog: dialog.accept())
            page.get_by_role('button',name='儲存比對基準',exact=True).click(timeout=60000)
            page.get_by_role('button',name='手動執行比對',exact=True).click(timeout=60000)
            compare=latest(page,'project_compare')
            assert len(compare['columns'])==2
            assert compare['columns'][0]['skills'][0]['maximum']==damage['totalMax']
            assert compare['columns'][1]['skills'][0]['maximum']==damage['totalMax']
            page.get_by_role('button',name='計算歷程顯示',exact=True).click(timeout=60000)
            trace=page.get_by_role('dialog',name='計算歷程顯示')
            expect(trace.locator('table tbody tr').first).to_be_visible()
            trace.get_by_role('button',name='關閉',exact=True).click()
            page.get_by_role('button',name='開啟多技能連段視窗…',exact=True).click()
            rotation_dialog=page.get_by_role('dialog',name='多技能連段')
            rotation_dialog.get_by_role('button',name='同步角色設定',exact=True).click()
            rotation_dialog.get_by_role('button',name='加入目前技能',exact=True).click()
            rotation_dialog.get_by_role('button',name='計算',exact=True).click(timeout=60000)
            rotation=latest(page,'project_rotation')
            assert rotation['events'] and rotation['totalDamage']>0
            expect(rotation_dialog.locator('.rotation-event').first).to_be_visible()
            assert source.read_bytes()==original
            assert not errors,errors
            print('PASS: native-source damage/defense, exact displayed damage, ROC write, baseline compare, Core trace, rotation timeline; source unchanged',flush=True)
            browser.close()
    finally:
        p.terminate();server.shutdown()
