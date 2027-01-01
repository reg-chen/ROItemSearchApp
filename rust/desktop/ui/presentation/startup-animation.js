// Out-of-flow wait layer. The host's real readiness/cancellation is the
// authority; a presentation effect never owns the operation.
export function createWaitAnimation({
  document:doc=globalThis.document,
  delay=globalThis.setTimeout,
  cancel=globalThis.clearTimeout,
  reducedMotion=()=>globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches??false,
  mount=()=>doc.body,
  scoped=false,
  showAfter=0,
  failOpenAfter=null
}={}){
  let phase='idle',layer=null,timeout=null,cleanup=null,pending=null;
  function remove(){
    if(phase!=='revealing')return;
    phase='done';
    if(cleanup!==null)cancel(cleanup);
    cleanup=null;
    layer?.remove();layer=null;
  }
  function finish(){
    if(phase==='pending'){cancel(pending);pending=null;phase='done';return;}
    if(phase!=='waiting')return;
    phase='revealing';
    if(timeout!==null)cancel(timeout);timeout=null;
    if(reducedMotion()){remove();return;}
    layer.addEventListener('transitionend',event=>{
      if(event.target===layer&&event.propertyName==='opacity')remove();
    });
    layer.classList.add('startup-reveal');
    // Also clean up when a hidden/minimized webview suppresses transitionend.
    cleanup=delay(remove,260);
  }
  function show(){
    if(phase!=='pending')return;
    pending=null;phase='waiting';
    layer=doc.createElement('div');
    layer.className='startup-animation'+(scoped?' scoped-wait-animation':'');
    layer.setAttribute('aria-hidden','true');
    mount().append(layer);
    if(failOpenAfter!==null)timeout=delay(finish,failOpenAfter);
  }
  function start(){
    if(phase!=='idle')return;
    phase='pending';
    if(showAfter>0)pending=delay(show,showAfter);
    else show();
  }
  return {start,finish};
}

// Only startup needs a fail-open timeout. An explicitly cancellable trial
// instead keeps its waiting state until the actual worker has stopped.
export function createStartupAnimation(options={}){
  return createWaitAnimation({...options,failOpenAfter:15000});
}
