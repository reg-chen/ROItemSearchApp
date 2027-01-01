// Native windows begin hidden. Commit themed layout before asking the host to
// show them; a hidden WebView2 may throttle requestAnimationFrame.
export function afterFirstPaint(frame=globalThis.requestAnimationFrame,delay=globalThis.setTimeout,cancel=globalThis.clearTimeout){
  return new Promise(resolve=>{
    const timer=delay(resolve,250);
    if(typeof frame==='function')frame(()=>frame(()=>{cancel(timer);resolve();}));
  });
}
export function windowBackground(root=document.documentElement){
  const color=getComputedStyle(root).getPropertyValue('--bg').trim();
  if(!/^#[0-9a-f]{6}$/i.test(color))return [243,243,243];
  return [1,3,5].map(offset=>parseInt(color.slice(offset,offset+2),16));
}
