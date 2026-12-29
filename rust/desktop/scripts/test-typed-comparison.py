"""Actual comparison renderer exercising a synthetic typed Core wire fixture."""
import argparse, functools, http.server, pathlib, threading
from playwright.sync_api import sync_playwright, expect

parser=argparse.ArgumentParser()
parser.add_argument("--chromium",required=True,type=pathlib.Path)
args=parser.parse_args()
root=pathlib.Path(__file__).resolve().parents[1]/"ui"
class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self,*args): pass
server=http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(Quiet,directory=str(root)))
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=str(args.chromium),headless=True,args=["--no-sandbox"])
        page=browser.new_page(viewport={"width":1180,"height":850})
        errors=[]
        page.on('pageerror',lambda error:errors.append(str(error)))
        page.goto(f"http://127.0.0.1:{server.server_port}/")
        page.evaluate("""async()=>{
          const {openAnalysisTool}=await import('/views/analysis-tools.js');
          const {newComparison,captureComparison}=await import('/state/analysis-drafts.js');
          const {newDraft}=await import('/state/workspace.js');
          const {translate}=await import('/presentation/strings.js');
          const el=(tag,props={},kids=[])=>{const n=document.createElement(tag);for(const [k,v] of Object.entries(props)){if(k==='text')n.textContent=v;else if(k==='class')n.className=v;else if(k.startsWith('on'))n.addEventListener(k.slice(2),v);else if(['checked','disabled','inert','open'].includes(k))n[k]=v;else n.setAttribute(k,v)}n.append(...kids);return n};
          const button=(text,onclick,disabled=false)=>el('button',{text,onclick,disabled});
          const a={id:1,nativeId:'one',name:'Baseline',draft:newDraft()},b={id:2,nativeId:'two',name:'Candidate',draft:newDraft()};
          const state=newComparison();captureComparison(state,a);captureComparison(state,b);
          const max={absolute:'1',relative_percent:1e-14,relative_status:'available'},min={absolute:'1',relative_percent:null,relative_status:'zero_baseline'};
          const base={minimum:'0',maximum:'9007199254740992'},current={minimum:'1',maximum:'9007199254740993'};
          const lane=(before,bonus,after)=>({before,bonus,unrounded:after,after});
          const stageDelta={absolute:1,relative_percent:null,relative_status:'not_applicable'};
          const segment={key:{label:'main',round:0,occurrence:0},
            baseline:{source:'catalog',input:{attack_element:0},skill_result:'10',hits:1,per_hit:base,total:base},
            current:{source:'catalog',input:{attack_element:0},skill_result:'10',hits:1,per_hit:current,total:current},
            per_hit:{minimum:min,maximum:max},total:{minimum:min,maximum:max},skill_result:{absolute:'0',relative_percent:0,relative_status:'available'},
            hits:{absolute:'0',relative_percent:0,relative_status:'available'},stages:[{
              key:{attack_kind:'physical',stage:'race',operation:'add_percent',occurrence:0},
              baseline:{max:lane(10,2,12),min:lane(0,0,0)},current:{max:lane(11,3,13),min:null},
              maximum:{before:stageDelta,bonus:stageDelta,unrounded:stageDelta,after:stageDelta},minimum:null
            }]};
          const result={schemaVersion:2,baseline:1,columns:[
            {entryId:1,complete:true,stats:['100'],hp:'9007199254740992',sp:'100',aspd:190,skills:[{skillId:'123',level:1,...base}],delta:null},
            {entryId:2,complete:true,stats:['100'],hp:'9007199254740993',sp:'100',aspd:190,skills:[{skillId:'123',level:1,...current},{skillId:'124',level:2,...base}],
             delta:{stats:['0'],hp:'1',sp:'0',aspd:{absolute:0,relative_percent:null,relative_status:'not_applicable'},damage:[{
               selection_index:0,baseline_skill:'123',baseline_level:1,current_skill:'123',current_level:1,totals:{baseline:base,current},minimum:min,maximum:max,segments:[segment]
             }],unpaired_damage:[{selection_index:1,baseline:null,current:['124',2]}]}}
          ],effects:[
            {id:'exact',label:'EXACT EFFECT',labelEn:'Exact effect',unit:'Percent',values:[{numerator:'90071992547409930',divisor:10},{numerator:'90071992547409931',divisor:10}],exactDeltas:[null,{numerator:'1',divisor:10}]},
            {id:'same',label:'UNCHANGED EFFECT',labelEn:'Unchanged effect',unit:'Flat',values:[{numerator:'10',divisor:1},{numerator:'10',divisor:1}],exactDeltas:[null,{numerator:'0',divisor:1}]}
          ]};
          const root=el('div');root.id='comparison-test';root.style.position='fixed';root.style.inset='0';document.body.append(root);
          openAnalysisTool('tool.compare',{projects:[a,b],active:1},a,{comparison:state},{element:el,t:(k,v)=>translate('zh-TW',k,v),button,hostContainer:root,adapter:{available:true,compare:async()=>result}});
        }""")
        root=page.locator("#comparison-test")
        text=root.locator(".analysis-table").last
        expect(text).to_contain_text("9,007,199,254,740,993")
        expect(text).to_contain_text("相對差異不適用（基準為 0）")
        expect(text).to_contain_text("1.000e-14%")
        expect(text).to_contain_text("9,007,199,254,740,993.1%")
        expect(text).to_contain_text("+0.1 百分點")
        expect(text).to_contain_text("未配對技能")
        expect(text).not_to_contain_text("UNCHANGED EFFECT")
        root.get_by_text("Candidate · 分段／乘區明細",exact=True).click()
        root.get_by_text("技能 1: #123 Lv.1 → #123 Lv.1",exact=True).click()
        root.get_by_text("主技能 · 第 0 輪 · 第 1 段",exact=True).click()
        root.get_by_text("乘區明細",exact=True).click()
        expect(root.locator(".analysis-table").last).to_contain_text("種族 · physical / add_percent #1")
        expect(root.locator(".analysis-table").last).to_contain_text("—")
        assert not errors, errors
        browser.close()
    print("PASS: exact integer and rational values, zero baseline, tiny percentages, unpaired skill and typed stage expansion")
finally:
    server.shutdown()
