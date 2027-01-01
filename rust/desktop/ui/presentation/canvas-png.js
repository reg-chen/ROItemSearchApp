// Both report painters produce a bounded local raster; metadata is always
// embedded by native IO, never by the renderer.
export async function encodeCanvasPng(canvas){
 const blob=await new Promise(resolve=>canvas.toBlob(resolve,'image/png'));
 if(!blob||blob.size>16*1024*1024)throw Error('Failed to render bounded PNG');
 return await new Promise((resolve,reject)=>{
  const reader=new FileReader();reader.onerror=()=>reject(Error('Failed to encode PNG'));
  reader.onload=()=>resolve(String(reader.result).split(',')[1]);reader.readAsDataURL(blob);
 });
}
