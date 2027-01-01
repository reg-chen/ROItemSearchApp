import {presets} from './skin-presets.js';
// Native windows begin hidden. Commit themed layout before asking the host to
// show them; a hidden WebView2 may throttle requestAnimationFrame.
export function afterFirstPaint(frame=globalThis.requestAnimationFrame,delay=globalThis.setTimeout,cancel=globalThis.clearTimeout){
  return new Promise(resolve=>{
    const timer=delay(resolve,250);
    if(typeof frame==='function')frame(()=>frame(()=>{cancel(timer);resolve();}));
  });
}
export function windowBackground(root=document.documentElement){
  const observed=getComputedStyle(root).getPropertyValue('--bg').trim();
  const color=/^#[0-9a-f]{6}$/i.test(observed)?observed:presets.find(s=>s.id==='fluent').light.window;
  return [1,3,5].map(offset=>parseInt(color.slice(offset,offset+2),16));
}
