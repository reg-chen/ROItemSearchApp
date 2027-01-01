// A native QCompleter popup is outside its QTextEdit viewport. The WebView
// equivalent must likewise escape the workspace's clipped, scrollable panes.
export function completionPopupGeometry(anchor,editor,viewport,height,width){
  const spaceBelow=viewport.height-anchor.bottom,spaceAbove=anchor.top;
  const above=spaceBelow<height&&spaceAbove>spaceBelow;
  const available=Math.max(0,above?spaceAbove:spaceBelow);
  const maxHeight=Math.min(height,available);
  const left=Math.max(0,Math.min(anchor.left,viewport.width-width));
  return {left,top:above?Math.max(0,anchor.top-maxHeight):anchor.bottom,maxHeight,
    visible:maxHeight>0&&anchor.bottom>=editor.top&&anchor.top<=editor.bottom&&editor.bottom>0&&editor.top<viewport.height};
}

// Textareas don't expose their caret rectangle. Mirror their text metrics in
// an inert hidden div and measure the current character; no Lua is executed.
export function textareaCaretRect(source){
  const rect=source.getBoundingClientRect(),style=getComputedStyle(source);
  const mirror=document.createElement('div'),marker=document.createElement('span');
  Object.assign(mirror.style,{position:'fixed',visibility:'hidden',pointerEvents:'none',left:rect.left+'px',top:rect.top+'px',width:rect.width+'px',height:'auto',boxSizing:'border-box',overflow:'hidden',whiteSpace:style.whiteSpace,overflowWrap:style.overflowWrap});
  for(const name of ['font','fontFamily','fontSize','fontWeight','fontStyle','letterSpacing','lineHeight','textIndent','textAlign','tabSize','padding','borderWidth','borderStyle','wordBreak'])mirror.style[name]=style[name];
  mirror.style.width=(source.clientWidth+parseFloat(style.borderLeftWidth)+parseFloat(style.borderRightWidth))+'px';
  mirror.textContent=source.value.slice(0,source.selectionEnd);
  marker.textContent=source.value.slice(source.selectionEnd,source.selectionEnd+1)||'\u200b';
  mirror.append(marker,document.createTextNode(source.value.slice(source.selectionEnd+1)));
  document.body.append(mirror);
  const raw=marker.getBoundingClientRect();
  mirror.remove();
  const lineHeight=parseFloat(style.lineHeight)||parseFloat(style.fontSize)*1.2||16;
  const top=raw.top-source.scrollTop;
  return {left:Math.max(rect.left,Math.min(rect.right,raw.left-source.scrollLeft)),top,bottom:top+lineHeight};
}
