// Original outline shapes from frozen ItemSearchApp.py _NEXT_ICON_PATHS; food adds a matching local symbol.
export const WORKSPACE_ICONS = Object.freeze({
  "character": [
    [
      "circle",
      {
        "cx": "12",
        "cy": "8",
        "r": "4"
      }
    ],
    [
      "path",
      {
        "d": "M4 21v-2a8 8 0 0 1 16 0v2"
      }
    ]
  ],
  "equipment": [
    [
      "path",
      {
        "d": "M12 2 20 5v6c0 5-3.4 8.5-8 11-4.6-2.5-8-6-8-11V5Z"
      }
    ],
    [
      "path",
      {
        "d": "m9 12 2 2 4-4"
      }
    ]
  ],
  "buff": [
    [
      "path",
      {
        "d": "m12 2 1.7 6.3L20 10l-6.3 1.7L12 18l-1.7-6.3L4 10l6.3-1.7Z"
      }
    ],
    [
      "path",
      {
        "d": "m19 17 .7 2.3L22 20l-2.3.7L19 23l-.7-2.3L16 20l2.3-.7Z"
      }
    ]
  ],
  "npc": [
    ["circle", {"cx":"9","cy":"8","r":"3.5"}],
    ["path", {"d":"M3 21v-2a6 6 0 0 1 12 0v2M15 3h6v7h-3l-3 3z"}]
  ],
  "food": [
    ["path", {"d": "M4 3v7a3 3 0 0 0 6 0V3M7 3v18M17 3c-2 2-3 5-3 8h4M18 3v18"}]
  ],
  "search": [
    [
      "circle",
      {
        "cx": "10.8",
        "cy": "10.8",
        "r": "7.2"
      }
    ],
    [
      "path",
      {
        "d": "m16 16 5 5"
      }
    ]
  ],
  "function": [
    [
      "path",
      {
        "d": "M5 5h6M8 5c-1 4-1 10-4 14M5 13h7M15 6l6 6-6 6M20 6l-6 6 6 6"
      }
    ]
  ],
  "effect": [
    [
      "path",
      {
        "d": "m12 3 2.8 6.2L21 12l-6.2 2.8L12 21l-2.8-6.2L3 12l6.2-2.8Z"
      }
    ]
  ],
  "combo": [
    [
      "rect",
      {
        "x": "3",
        "y": "4",
        "width": "8",
        "height": "8",
        "rx": "2"
      }
    ],
    [
      "rect",
      {
        "x": "13",
        "y": "12",
        "width": "8",
        "height": "8",
        "rx": "2"
      }
    ],
    [
      "path",
      {
        "d": "m11 8 3 3"
      }
    ]
  ],
  "total": [
    [
      "path",
      {
        "d": "M5 4h14v16H5zM8 9h8M8 13h8M8 17h5"
      }
    ]
  ],
  "damage": [
    [
      "path",
      {
        "d": "m4 20 16-16M14 4l6 6M3 14l7 7M5 12l7 7"
      }
    ]
  ],
  "defense": [
    [
      "path",
      {
        "d": "M12 2 20 5v6c0 5-3.4 8.5-8 11-4.6-2.5-8-6-8-11V5Z"
      }
    ],
    [
      "path",
      {
        "d": "M8 12h8"
      }
    ]
  ],
  "compare": [
    [
      "rect",
      {
        "x": "3",
        "y": "4",
        "width": "7",
        "height": "16",
        "rx": "1"
      }
    ],
    [
      "rect",
      {
        "x": "14",
        "y": "4",
        "width": "7",
        "height": "16",
        "rx": "1"
      }
    ],
    [
      "path",
      {
        "d": "M6 9h2m9 4h2"
      }
    ]
  ]
});
export const TAB_ICONS=Object.freeze({character:'character',equipment:'equipment',buff:'buff',triggers:'damage',search:'search',function:'function',current_effect:'effect',set_effect:'combo',total_effect:'total',damage:'damage',defense:'defense'});
export const BUFF_CATEGORY_ICONS=Object.freeze({skill:"buff",food:"food",npc:"npc"});
export function workspaceIcon(key,doc=globalThis.document){
 const ns='http://www.w3.org/2000/svg',shapes=WORKSPACE_ICONS[key];
 if(!shapes)return null;
 const node=doc.createElementNS(ns,'svg');
 for(const [name,value] of Object.entries({viewBox:'0 0 24 24',width:'15',height:'15',fill:'none',stroke:'currentColor','stroke-width':'1.8','stroke-linecap':'round','stroke-linejoin':'round','aria-hidden':'true',focusable:'false',class:'workspace-icon'}))node.setAttribute(name,value);
 for(const [tag,attrs] of shapes){
   const el=doc.createElementNS(ns,tag);
   for(const [name,value] of Object.entries(attrs))el.setAttribute(name,value);
   node.append(el);
 }
 return node;
}
export function addWorkspaceIcon(button,key,doc=globalThis.document){
 const icon=workspaceIcon(key,doc);if(icon){button.classList.add('with-workspace-icon');button.prepend(icon);}return button;
}
