// Cursor-first placement shared by native views. Keyboard focus falls back
// to the focused control; clamp independently against the actual viewport.
export function tooltipPosition({point,rect,width,height,viewportWidth,viewportHeight,gap=12,margin=8}){
 const x=Number.isFinite(point?.x)?point.x:rect.right;
 const y=Number.isFinite(point?.y)?point.y:rect.top;
 let left=x+gap;
 if(left+width>viewportWidth-margin)left=(point?x:rect.left)-width-gap;
 let top=y+(point?gap:0);
 if(top+height>viewportHeight-margin&&point)top=y-height-gap;
 return {
  left:Math.max(margin,Math.min(Math.max(margin,viewportWidth-width-margin),left)),
  top:Math.max(margin,Math.min(Math.max(margin,viewportHeight-height-margin),top))
 };
}
