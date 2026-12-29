// Preserve the last actual result as presentation only while a different
// draft is evaluated. The active calculation entry remains strict: old data
// cannot authorize a trace, export, selection or another Core request.
export function pendingProjection(entry,key,project,draft){
 const previous=entry?.data?{data:entry.data,draft:entry.draft}:entry?.previous??null;
 return {key,project,draft,data:null,error:'',previous};
}
export function visualProjection(entry,key){
 if(!entry)return null;
 if(entry.key===key&&(entry.data||entry.error))
   return {...entry,pending:false};
 const last=entry.data?{data:entry.data,draft:entry.draft}:entry.previous;
 return {...entry,data:last?.data??null,draft:last?.draft??null,error:'',pending:true};
}
