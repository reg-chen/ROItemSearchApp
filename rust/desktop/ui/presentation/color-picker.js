// Local HSV picker, independent of native WebView color dialogs. Spectrum
// colors are color-space data, not fixed UI styling.
export const validHex=value=>typeof value==='string'&&/^#[0-9a-f]{6}$/i.test(value);
export function hexToHsv(hex){
 const [r,g,b]=[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16)/255);
 const max=Math.max(r,g,b),min=Math.min(r,g,b),delta=max-min;
 let h=0;if(delta)h=60*(max===r?(g-b)/delta:max===g?2+(b-r)/delta:4+(r-g)/delta);
 return {h:(h+360)%360,s:max?delta/max:0,v:max};
}
export function hsvToHex({h,s,v}){
 const c=v*s,x=c*(1-Math.abs((h/60)%2-1)),m=v-c;
 const rgb=[[c,x,0],[x,c,0],[0,c,x],[0,x,c],[x,0,c],[c,0,x]][Math.floor(((h%360)+360)%360/60)];
 return '#'+rgb.map(n=>Math.round((n+m)*255).toString(16).padStart(2,'0')).join('');
}
export function openColorPicker({element:el,button,t,label,value,onApply}){
 const dialog=el('dialog',{class:'skin-color-picker','aria-label':label});
 let hsv=hexToHsv(value),hex=value;
 const old=el('span',{class:'picker-color-sample',title:value}),next=el('span',{class:'picker-color-sample'});
 old.style.backgroundColor=value;
 const marker=el('span',{class:'picker-marker'}),square=el('div',{class:'picker-square','aria-hidden':'true'},[marker]);
 const input=el('input',{type:'text',maxlength:7,'aria-label':'HEX',spellcheck:'false',value});
 const controls={};
 function paint(){
  const pure=hsvToHex({h:hsv.h,s:1,v:1});
  square.style.backgroundColor=pure;
  marker.style.left=(hsv.s*100)+'%';marker.style.top=((1-hsv.v)*100)+'%';
  next.style.backgroundColor=hex;next.title=hex;
  input.value=hex;apply.disabled=false;
  for(const [key,n] of Object.entries(controls))n.value=String(Math.round(hsv[key]*(key==='h'?1:100)));
 }
 function update(){hex=hsvToHex(hsv);paint();}
 function range(key,label,max){
  const node=el('input',{type:'range',min:0,max,step:1,'aria-label':label,oninput:e=>{hsv[key]=Number(e.target.value)/(key==='h'?1:100);update();}});
  controls[key]=node;return el('label',{class:'picker-range'},[el('span',{text:label}),node]);
 }
 square.addEventListener('pointerdown',e=>{square.setPointerCapture(e.pointerId);position(e);});
 square.addEventListener('pointermove',e=>{if(square.hasPointerCapture(e.pointerId))position(e);});
 function position(e){const r=square.getBoundingClientRect(),clamp=x=>Math.max(0,Math.min(1,x));hsv.s=clamp((e.clientX-r.left)/r.width);hsv.v=1-clamp((e.clientY-r.top)/r.height);update();}
 input.addEventListener('input',()=>{const v=input.value.trim();if(!validHex(v)){apply.disabled=true;return;}hex=v.toLowerCase();hsv=hexToHsv(hex);paint();});
 const apply=button(t('skinColorApply'),()=>{if(!validHex(hex))return;onApply(hex);dialog.close();});
 dialog.append(el('h3',{text:label}),square,range('h',t('skinHue'),359),range('s',t('skinSaturation'),100),range('v',t('skinBrightness'),100),el('div',{class:'picker-hex'},[old,next,input]),el('div',{class:'skin-actions'},[button(t('cancel'),()=>dialog.close()),apply]));
 dialog.addEventListener('close',()=>dialog.remove(),{once:true});
 document.body.append(dialog);paint();dialog.showModal();
}
