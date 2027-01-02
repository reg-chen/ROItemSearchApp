// One semantic color registry, used by preset validation, the editor, CSS
// generation and every renderer. Values here are defaults, not fixed overrides.
const field=(key,token,light=null,dark=light)=>Object.freeze({key,token,light,dark});
export const THEME_COLOR_GROUPS=Object.freeze([
 {id:'base',fields:[
  field('window','bg'),field('base','surface'),field('alternate','subtle'),
  field('button','button'),field('text','text'),field('muted','muted'),
  field('border','border'),field('highlight','accent'),field('highlighted','selected'),
  field('tooltip','tooltip'),field('light','edge'),field('shadow','shadow')
 ]},
 {id:'interaction',fields:[
  field('focus','focus'),field('accentSoft','accent-soft'),field('primaryText','primary-text'),
  field('hoverBackground','hover-background'),field('hoverText','hover-text'),field('hoverBorder','hover-border'),
  field('tooltipText','tooltip-text'),field('tooltipMuted','tooltip-muted'),
  field('warning','warning','#925500','#ffc26a'),
  field('negative','negative','#c52b2b','#ff8080'),
  field('positive','positive','#137c3c','#69d98b'),
  field('backdrop','backdrop','#000000'),
 ]},
 {id:'pools',fields:[
  field('hpFill','hp-fill'),field('spFill','sp-fill')
 ]},
 {id:'timing',fields:[
  field('castTime','cast-time','#22c55e'),field('globalDelay','global-delay','#22d3ee'),
  field('cooldown','cooldown','#94a3b8'),field('attackInterval','attack-interval','#f59e0b'),
  field('timelineMotion','timeline-motion','#add8e6','#add8e6')
 ]},
 {id:'chart',fields:[
  field('series1','series-1','#307cc9','#4b90e2'),
  field('series2','series-2','#1a9d69','#46a581'),
  field('series3','series-3','#a766ce','#aa73d0'),
  field('series4','series-4','#d56b3b','#d97d35'),
  field('series5','series-5','#b39d23','#d35a68'),
  field('series6','series-6','#36919e','#36919e'),
  field('series7','series-7','#b84e70','#b84e70'),
  field('series8','series-8','#7a879a','#7f8e9a')
 ]}
].map(group=>Object.freeze({...group,fields:Object.freeze(group.fields)})));
export const BASE_COLOR_FIELDS=Object.freeze(THEME_COLOR_GROUPS[0].fields.map(f=>f.key));
export const COLOR_FIELDS=Object.freeze(THEME_COLOR_GROUPS.flatMap(group=>group.fields.map(f=>f.key)));
export const CHART_SERIES=Object.freeze(THEME_COLOR_GROUPS.find(group=>group.id==='chart').fields.map(f=>'--'+f.token));
