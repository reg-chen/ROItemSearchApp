const classic={bg:'#050e20',light:'#194370',card1:'#10233d',card2:'#09172a',card3:'#060f1e',head1:'#285388',head2:'#18375f',head3:'#0d203b',edge:'#376bab',accent:'#62d0ff',text:'#e2edf9',muted:'#b6d5ef',line:'#2b4564',stripe:'#182b42',hero1:'#f3fbff',hero2:'#a5cdec'};
const wide={bg:'#0b1320',light:'#142b42',card1:'#142234',card2:'#142234',edge:'#2b3c52',accent:'#6cc9ee',text:'#edf3fa',muted:'#b3c4d7',line:'#26394c',hero1:'#edf9ff',hero2:'#65c8f0',portrait:'#0b1320'};
const compact={bg:'#14171d',card1:'#1b1f28',edge:'#2d323d',chip:'#282f39',text:'#e5e8ee',muted:'#9da8b8',gold:'#f6bd41',green:'#80c99b',negative:'#ff998f',blue:'#83c7f0',purple:'#c0a1f2',line:'#303640',hero1:'#332a18',hero2:'#1b2028',heroEdge:'#71602f'};
const skills={bg:'#101722',panel:'#192331',card1:'#222e3f',learned:'#153d39',edge:'#3b4b5e',accent:'#55bba8',text:'#e5edf5',muted:'#b2c1d1',negative:'#ff998f'};
export const PNG_PALETTES=Object.freeze(Object.fromEntries(Object.entries({classic,compact,wide,skills}).map(([key,value])=>[key,Object.freeze(value)])));
export const PNG_STYLES=Object.freeze(Object.keys(PNG_PALETTES));
export function normalizePngPalettes(raw){
 if(raw==null)return {};
 if(typeof raw!=='object'||Array.isArray(raw))return null;
 const result={};
 for(const style of PNG_STYLES){
  if(!Object.hasOwn(raw,style))continue;
  const value=raw[style];
  if(!value||typeof value!=='object'||Array.isArray(value))return null;
  const fields=Object.keys(PNG_PALETTES[style]).filter(key=>Object.hasOwn(value,key));
  if(!fields.every(key=>typeof value[key]==='string'&&/^#[a-f0-9]{6}$/i.test(value[key])))return null;
  result[style]=Object.fromEntries(fields.map(key=>[key,value[key].toLowerCase()]));
 }
 return result;
}
export function resolvePngPalette(style,overrides={},skillDefaults=null){
 const defaults=PNG_PALETTES[style];
 if(!defaults)throw Error('Unknown PNG palette');
 return {...defaults,...(style==='skills'&&skillDefaults?skillDefaults:{}),...(normalizePngPalettes({[style]:overrides})?.[style]??{})};
}
export function reportPaintPalette(style,flat){
 if(style==='compact')return {...flat,card:flat.card1};
 if(style==='skills')return {...flat,card:flat.card1,border:flat.edge,active:flat.accent};
 return {...flat,editorial:style==='wide',card:style==='wide'?[flat.card1,flat.card2]:[flat.card1,flat.card2,flat.card3],head:[flat.head1,flat.head2,flat.head3],hero:[flat.hero1,flat.hero2]};
}

// The legacy skill-tree image follows the interface by default; the same
// semantic mapping is used for preview and export. Per-image overrides win.
export function skillPngDefaults(readToken){
 const fields={bg:'--bg',panel:'--surface',card1:'--subtle',learned:'--accent-soft',edge:'--border',accent:'--accent',text:'--text',muted:'--muted',negative:'--negative'};
 return Object.fromEntries(Object.entries(fields).map(([key,token])=>[key,readToken(token)||PNG_PALETTES.skills[key]]));
}
