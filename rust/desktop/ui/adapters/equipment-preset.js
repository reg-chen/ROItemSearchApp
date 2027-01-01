import {normalizeEquipmentProjection,exportEquipmentProjection} from '../state/equipment-preset.js';

// Transport operates on raw UTF-8 JSON text, not JSON.parse in the browser;
// the native host calls core::io::equipment_json with a real catalog and placement policy.
export const unavailableEquipmentTransport=Object.freeze({available:false});
export function createEquipmentTransport(transport){
  if(transport&&typeof transport.open==='function'&&typeof transport.save==='function')return Object.freeze({
    available:true,
    open:async (slot,player)=>{
      const result=await transport.open(slot,player);
      return result===null?null:{slot,...normalizeEquipmentProjection(slot,result)};
    },
    save:async(slot,piece,player)=>transport.save(slot,exportEquipmentProjection(slot,piece),player)
  });
  if(!transport||typeof transport.decode!=='function'||typeof transport.encode!=='function')
    throw new TypeError('Equipment transport is incomplete');
  return Object.freeze({
    available:true,
    decode:async(slot,text)=>({slot,...normalizeEquipmentProjection(slot,await transport.decode({slot,text}))}),
    encode:async(slot,piece)=>{
      const projection=exportEquipmentProjection(slot,piece);
      const text=await transport.encode({slot,piece:projection});
      if(typeof text!=='string'||!text.trim())throw new TypeError('Equipment encoder returned no JSON');
      return text;
    }
  });
}
