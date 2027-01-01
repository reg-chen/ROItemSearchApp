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

// Two independent panels, one hover owner. Keep them adjacent, choose the
// direction from the same cursor-first placement, and stack on narrow screens.
export function pairedTooltipPosition({point,rect,width,height,secondaryWidth,secondaryHeight,viewportWidth,viewportHeight,gap=12,margin=8}){
 const spacing=8,availableWidth=Math.max(0,viewportWidth-2*margin),availableHeight=Math.max(0,viewportHeight-2*margin);
 const beside=width+spacing+secondaryWidth<=availableWidth;
 const combinedWidth=beside?width+spacing+secondaryWidth:Math.max(width,secondaryWidth);
 let primaryHeight=height,companionHeight=secondaryHeight;
 if(!beside&&height+spacing+secondaryHeight>availableHeight){
  const budget=Math.max(0,availableHeight-spacing);
  // Keep the smaller panel intact whenever possible, sharing the remainder.
  primaryHeight=Math.min(height,Math.max(budget/2,budget-secondaryHeight));
  companionHeight=Math.min(secondaryHeight,budget-primaryHeight);
 }
 const combinedHeight=beside?Math.max(height,secondaryHeight):primaryHeight+spacing+companionHeight;
 const {left,top}=tooltipPosition({point,rect,width:combinedWidth,height:combinedHeight,viewportWidth,viewportHeight,gap,margin});
 if(beside){
  const reverse=left+combinedWidth<=((point?.x)??rect.left);
  return {primary:{left:reverse?left+secondaryWidth+spacing:left,top,maxHeight:primaryHeight},
   secondary:{left:reverse?left:left+width+spacing,top,maxHeight:companionHeight}};
 }
 const reverse=top+combinedHeight<=((point?.y)??rect.top);
 return {primary:{left,top:reverse?top+companionHeight+spacing:top,maxHeight:primaryHeight},
  secondary:{left,top:reverse?top:top+primaryHeight+spacing,maxHeight:companionHeight}};
}
