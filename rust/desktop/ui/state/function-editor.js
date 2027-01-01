// Editor text is draft-local presentation state, not a Core instruction engine.
export function createFunctionEditorSession(source=''){
  source=String(source??'');
  return {initialSource:source,source,functionId:null,args:[],keyword:'',revision:0};
}
export function syncFunctionEditorSession(session,source){
  source=String(source??'');
  if(session.initialSource!==source){
    session.initialSource=source;
    session.source=source;
    session.revision++;
  }
  return session;
}
export function selectedFunction(catalog,session){
  const functions=catalog?.functions??[];
  return functions.find(row=>row.id===session.functionId)??functions[0]??null;
}
export function chooseFunction(session,row){
  const id=row?.id??null;
  if(id===session.functionId&&session.args.length===(row?.args?.length??0))return;
  session.functionId=id;
  session.args=(row?.args??[]).map(arg=>({
    value:String(arg.value??arg.choices?.[0]?.value??arg.min??0),
    ...(arg.kind==='variable'?{variable:''}:{})
  }));
  session.keyword='';
  session.revision++;
}
export function updateFunctionArg(session,index,field,value){
  if(!session.args[index]||!['value','variable'].includes(field))return false;
  if(field==='variable'&&!Object.hasOwn(session.args[index],'variable'))return false;
  session.args[index][field]=String(value??'');
  session.revision++;
  return true;
}
export function updateFunctionText(session,source){
  session.source=String(source??'');
  session.revision++;
}
export function appendFunctionSource(session,source){
  if(typeof source!=='string'||!source.trim())return false;
  updateFunctionText(session,session.source.trim()?session.source+'\n'+source:source);
  return true;
}
export function functionRequest(session){
  return {id:session.functionId,args:session.args.map(arg=>({...arg}))};
}
export function matchingFunctionChoices(arg,needle){
  const query=String(needle??'').trim().toLocaleLowerCase();
  return (arg.choices??[]).filter(row=>!query||String(row.label).toLocaleLowerCase().includes(query)||String(row.value).toLocaleLowerCase().includes(query));
}
