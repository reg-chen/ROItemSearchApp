// Presentation-only completion from the existing native catalog.
// Placeholders are draft text; actual source must still pass native validation.
const fold=value=>String(value??'').normalize('NFKC').toLocaleLowerCase().replace(/\s+/g,'');
const match=(row,query)=>fold(row.search??row.label).includes(fold(query));
const mapped=arg=>arg?.kind==='choice'||arg?.kind==='variable';
const placeholder=arg=>arg.kind==='fixed'?String(arg.value):arg.kind==='number'?'n':arg.label||'變數';
const trimRange=(text,start,end)=>{
  while(start<end&&/\s/.test(text[start]))start++;
  while(end>start&&/\s/.test(text[end-1]))end--;
  return {start,end};
};
function ranges(text,start,end){
  let depth=0,from=start,out=[];
  for(let p=start;p<end;p++){
    if(text[p]==='(')depth++;
    else if(text[p]===')')depth--;
    else if(text[p]===','&&!depth){out.push(trimRange(text,from,p));from=p+1;}
  }
  out.push(trimRange(text,from,end));
  return out;
}
function closeParen(text,open,lineEnd){
  let depth=1;
  for(let p=open+1;p<lineEnd;p++){
    if(text[p]==='(')depth++;
    if(text[p]===')'&&!--depth)return p;
  }
  return lineEnd;
}
export function functionTemplate(def){
  return def.id+'('+def.args.map(placeholder).join(', ')+')';
}
function callContext(text,pos,catalog,lineStart,lineEnd){
  const defs=new Map((catalog.functions??[]).map(f=>[f.id,f]));
  const calls=[...text.slice(lineStart,pos).matchAll(/([A-Za-z_][A-Za-z0-9_]*)\s*\(/g)].reverse();
  for(const m of calls){
    const def=defs.get(m[1]),open=lineStart+m.index+m[0].length-1;
    if(!def)continue;
    const close=closeParen(text,open,lineEnd);
    if(pos>close)continue;
    const args=ranges(text,open+1,close);
    const index=args.findIndex((range,i)=>pos>= (i?args[i-1].end+1:open+1)&&pos<= (i===args.length-1?close:args[i+1].start-1));
    if(index>=0&&def.args[index])return {def,index,args,close,range:args[index]};
  }
  return null;
}
export function completionContext(text,start,end,catalog){
  if(!catalog)return null;
  const lineStart=text.lastIndexOf('\n',start-1)+1;
  const next=text.indexOf('\n',end),lineEnd=next<0?text.length:next;
  const line=text.slice(lineStart,lineEnd),selected=start!==end;
  const condition=line.match(/^\s*(?:if|elseif|elif)\s+/i);
  if(condition){
    const from=lineStart+condition[0].length;
    const then=line.match(/\s+then\b/),to=then?lineStart+then.index:lineEnd;
    if(start>=from&&end<=to){
      let depth=0,operator=null;
      for(let i=from;i<to;i++){
        if(text[i]==='(')depth++;
        else if(text[i]===')')depth--;
        else if(!depth){const op=text.slice(i,to).match(/^(?:>=|<=|==|~=|>|<)/);if(op){operator={start:i,end:i+op[0].length};break;}}
      }
      if(operator&&start>operator.end)return null;
      if(operator&&start>=operator.start)return {kind:'operator',range:operator,rows:(catalog.conditionOperators??[]).map(c=>({insert:c.value,label:c.value+' — '+c.label})).filter(c=>selected||match(c,text.slice(operator.start,start)))};
      const left=trimRange(text,from,operator?.start??to),value=text.slice(left.start,left.end);
      if(!operator&&(catalog.conditionValues??[]).some(c=>c.syntax===value)){
        return {kind:'operator',range:{start:left.end,end:left.end},rows:(catalog.conditionOperators??[]).map(c=>({insert:' '+c.value+' ',label:c.value+' — '+c.label}))};
      }
      const query=selected||value==='條件'?'':text.slice(left.start,start);
      return {kind:'condition',range:left,rows:(catalog.conditionValues??[]).map(c=>({insert:c.syntax,label:c.syntax+' — '+c.label,search:c.syntax+' '+c.label+' '+c.keywords})).filter(c=>match(c,query))};
    }
  }
  const call=callContext(text,start,catalog,lineStart,lineEnd);
  if(call&&end<=call.close){
    const arg=call.def.args[call.index];
    if(!mapped(arg))return null;
    const value=text.slice(call.range.start,call.range.end),query=selected||value===placeholder(arg)?'':text.slice(call.range.start,start);
    return {...call,kind:'arg',rows:(arg.choices??[]).map(c=>({insert:String(c.value),label:c.value+' = '+c.label})).filter(c=>match(c,query))};
  }
  const token=selected?text.slice(start,end):text.slice(lineStart,start).match(/[^\s,()[\]{};]+$/u)?.[0]??'';
  if(!token.trim())return null;
  const from=selected?start:start-token.length;
  const defs=(catalog.functions??[]).map(f=>({id:f.id,def:f,label:functionTemplate(f)+' — '+f.label,search:functionTemplate(f)+' '+f.label+' '+f.args.map(a=>a.label).join(' ')}));
  const control=(catalog.controlFlow??[]).map(c=>({id:c.id,control:true,label:c.template.split('\n')[0]+' — '+c.label}));
  if(control.some(c=>c.id==='elseif'))control.push({id:'elseif',control:true,label:'elif 條件 then — ELSEIF',search:'elif elseif'});
  return {kind:'function',range:{start:from,end},rows:[...defs,...control].filter(c=>match(c,token)).sort((a,b)=>a.label.localeCompare(b.label))};
}
export function applyCompletion(text,ctx,row){
  let {start,end}=ctx.range,insert=row.insert??'',selection=null;
  if(ctx.kind==='function'){
    if(row.control){
      const indent=text.slice(text.lastIndexOf('\n',start-1)+1,start).match(/^\s*/)[0];
      insert=row.id==='if'?'if 條件 then\n'+indent+'    \n'+indent+'end':row.id==='elseif'?'elseif 條件 then':row.id;
      if(insert.includes('條件'))selection={start:start+insert.indexOf('條件'),end:start+insert.indexOf('條件')+2};
    }else{
      const remainder=text.slice(end).match(/^[A-Za-z0-9_]*(?=\s*\()/);
      if(remainder){end+=remainder[0].length;insert=row.id;}
      else{
        insert=functionTemplate(row.def);
        const first=row.def.args.findIndex(mapped);
        if(first>=0){
          const offset=row.id.length+1+row.def.args.slice(0,first).reduce((n,a)=>n+placeholder(a).length+2,0);
          selection={start:start+offset,end:start+offset+placeholder(row.def.args[first]).length};
        }
      }
    }
  }else if(ctx.kind==='arg'&&ctx.args[ctx.index+1]){
    const delta=insert.length-(end-start),next=ctx.args[ctx.index+1];
    selection={start:next.start+delta,end:next.end+delta};
  }
  const value=text.slice(0,start)+insert+text.slice(end);
  return {value,...(selection??{start:start+insert.length,end:start+insert.length})};
}
export function argumentAt(text,pos,catalog){
  const lineStart=text.lastIndexOf('\n',pos-1)+1,next=text.indexOf('\n',pos);
  const call=callContext(text,pos,catalog,lineStart,next<0?text.length:next);
  return call&&call.def.args[call.index].kind!=='fixed'?call.range:null;
}
export function numericLineEnd(text,pos,catalog){
  const lineStart=text.lastIndexOf('\n',pos-1)+1,next=text.indexOf('\n',pos);
  const call=callContext(text,pos,catalog,lineStart,next<0?text.length:next);
  return call?.def.args[call.index].kind==='number'&&text[call.close]===')'&&!text.slice(pos,call.close).trim()?call.close+1:null;
}
