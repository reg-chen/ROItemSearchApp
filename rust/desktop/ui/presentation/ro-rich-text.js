import {mixHex,readableRichColor} from '../state/theme-model.js';

// RO item descriptions are plain text with a small set of formatting markers.
// Never parse them as HTML: user/official strings are untrusted display data.
//
// ^000000 ends explicit color (inherits the current theme), matching the
// original enchant viewer. A physical line break also ends explicit color,
// as each iteminfo line has its own color scope. <br> is a soft line break.
// Client-side navigation, tip box and URL records carry a display label and
// a game-client-only INFO payload. Strip only complete recognized records;
// the label remains plain styled text, never a link or executable markup.
const gameLink = /<(NAVI|TIPBOX|URL)>([^<\r\n]*)<INFO>[^<\r\n]*<\/INFO><\/\1>/gi;
const marker = /\^[0-9a-fA-F]{6}|<[^>\r\n]*>|\r\n|\r|\n/g;

export function parseRoRichText(value) {
  const source = (Array.isArray(value) ? value.map(v => String(v ?? '')).join('\n') : String(value ?? '')).replace(gameLink,(_record,_tag,label)=>label);
  const runs = [];
  let bold = 0, italic = 0, color = null, cursor = 0;
  function append(text) {
    if (!text) return;
    const style = {bold:bold > 0, italic:italic > 0, color};
    const previous = runs.at(-1);
    if (previous?.kind === 'text' && previous.bold === style.bold && previous.italic === style.italic && previous.color === color) {
      previous.text += text;
    } else {
      runs.push({kind:'text',text,...style});
    }
  }
  for (const match of source.matchAll(marker)) {
    append(source.slice(cursor,match.index));
    const token = match[0], lower = token.toLowerCase();
    cursor = match.index + token.length;
    if (lower[0] === '^') {
      color = lower === '^000000' ? null : '#' + lower.slice(1);
    } else if (lower === '<b>') {
      bold++;
    } else if (lower === '<i>') {
      italic++;
    } else if (lower === '</b>') {
      if (bold) bold--; else append(token);
    } else if (lower === '</i>') {
      if (italic) italic--; else append(token);
    } else if (/^<br\s*\/?\s*>$/i.test(token)) {
      runs.push({kind:'break'});
    } else if (/^[\r\n]+$/.test(token)) {
      runs.push({kind:'break'});
      color = null;
    } else {
      // Unknown tags, even those with plausible HTML attributes, remain text.
      append(token);
    }
  }
  append(source.slice(cursor));
  return runs;
}

// Surface is explicit because fragments are prepared off-DOM (notably skill
// hover cards), and query rows may have a different selection background.
const palettes=new WeakMap();
function displayColor(doc,source,surface){
  const theme=palettes.get(doc);
  if(!theme)return source;
  const {palette,cache}=theme,key=surface+":"+source;
  if(cache.has(key))return cache.get(key);
  const backdrop=surface==='selected'?(palette.accentSoft??mixHex(palette.base,palette.highlight,.15)):palette[surface]??palette.base;
  const color=readableRichColor(backdrop,source);
  // Repeated item/skill markers are common; bound the per-theme cache.
  if(cache.size<512)cache.set(key,color);
  return color;
}
export function refreshRoRichTextColors(root){
  const doc=root.ownerDocument??root;
  for(const span of root.querySelectorAll('[data-ro-color]')){
    span.style.color=displayColor(doc,span.dataset.roColor,span.dataset.roSurface);
  }
}
export function setRoRichTextPalette(doc,palette){
  palettes.set(doc,{palette,cache:new Map()});
  refreshRoRichTextColors(doc);
}

// Materialize exclusively with text nodes and fixed, non-interactive elements.
// CSSOM assignment receives only a parser-produced, six-digit hex color.
export function roRichText(value, doc = document, surface = 'base') {
  const fragment = doc.createDocumentFragment();
  for (const run of parseRoRichText(value)) {
    if (run.kind === 'break') {
      fragment.append(doc.createElement('br'));
      continue;
    }
    let content = doc.createTextNode(run.text);
    if (run.italic) {
      const italic = doc.createElement('em');
      italic.append(content);
      content = italic;
    }
    if (run.bold) {
      const bold = doc.createElement('strong');
      bold.append(content);
      content = bold;
    }
    if (run.color !== null) {
      const span = doc.createElement('span');
      span.dataset.roColor = run.color;
      span.dataset.roSurface = surface;
      span.style.color = displayColor(doc,run.color,surface);
      span.append(content);
      content = span;
    }
    fragment.append(content);
  }
  return fragment;
}

export function renderRoRichText(target, value) {
  target.replaceChildren(roRichText(value, target.ownerDocument));
  return target;
}
