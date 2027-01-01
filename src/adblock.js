(()=>{
const site=/(^|\.)youtube\.com$/.test(location.hostname)?'youtube':/(^|\.)chess\.com$/.test(location.hostname)?'chess':'';
if(site==='youtube'){
const prune=o=>{if(o&&typeof o==='object')for(const k of ['adPlacements','playerAds','adSlots']){delete o[k];if(o.playerResponse)delete o.playerResponse[k]}return o};
const parse=JSON.parse;JSON.parse=function(){return prune(parse.apply(this,arguments))};
const json=Response.prototype.json;Response.prototype.json=function(){return json.apply(this,arguments).then(prune)};
let first;Object.defineProperty(window,'ytInitialPlayerResponse',{configurable:true,get:()=>first,set:v=>{first=prune(v)}})}

// Boxes that only ever hold ads.
const ads=['.adsbygoogle','[id^="google_ads_"]','[id^="div-gpt-ad"]','[data-ad-slot]','[data-ad-unit]','[data-ad-name]','.ad-slot','.ad-unit','.ad-wrapper','.ad-container','.ad_container','#ad_container','#ad-container','.ad-banner','.ad-leaderboard','.ad-sidebar','.ad-rail','.ad-placeholder','.banner-ad','.leaderboard-ad','.sidebar-ad','.side-ad','.top-ad','.bottom-ad','.sticky-ad','.native-ad','.dfp-ad','.taboola-ad','.OUTBRAIN','[id^="taboola-"]','iframe[src*="doubleclick.net"]','iframe[src*="googlesyndication.com"]'];
if(site==='youtube')ads.push('ytd-ad-slot-renderer','#masthead-ad','ytd-rich-item-renderer:has(ytd-ad-slot-renderer)');
if(site==='chess')ads.push('#board-layout-ad','.board-layout-ad','#medium-rectangle-atf-ad','.medium-rectangle-ad-slot','.medium-rectangle-ad-component','.medium-rectangle-btf-ad-wrapper','.short-sidebar-ad-component','.leaderboard-atf-ad-wrapper','.leaderboard-btf-ad-wrapper','.game-over-ad-component');
const any=ads.join(','),HIDDEN='data-rusty-empty';

// Is there anything in here besides ads and their labels?
const label=/^\s*(advertisement|advertising|ads?|sponsored|remove ads|hide ads|go ad[- ]free)?\s*$/i;
const useful=node=>{
  if(node.nodeType===3)return !label.test(node.data);
  if(node.nodeType!==1||/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|LINK|META|BR)$/.test(node.tagName)||node.matches(any))return false;
  if(getComputedStyle(node).display==='none'&&!node.hasAttribute(HIDDEN))return false;
  if((node.tagName==='BUTTON'||node.tagName==='A')&&label.test(node.textContent)&&node.textContent.trim())return false;
  if(node.shadowRoot||/^(IMG|VIDEO|AUDIO|CANVAS|IFRAME|INPUT|SELECT|TEXTAREA|SVG|BUTTON|OBJECT|EMBED)$/i.test(node.tagName)||(node.tagName.includes('-')&&!node.firstChild))return true;
  return [...node.childNodes].some(useful);
};
// Space can also be held open for an ad that never arrives. These hand it back, on any site.
const changed=[];
const set=(e,p,v)=>{changed.push([e,p,e.style.getPropertyValue(p),e.style.getPropertyPriority(p)]);e.style.setProperty(p,v,'important')};
const undo=()=>{while(changed.length){const [e,p,v,i]=changed.pop();e.style.setProperty(p,v,i)}};
const adName=/(^|[-_ ])(ads?|advert|advertisement|adslot|adunit|skyscraper)($|[-_ ])/i;
// Empty boxes that are only named like ads.
const named=()=>[...document.querySelectorAll('[id*=ad i],[class*=ad i],[class*=skyscraper i]')].filter(e=>{
  if(!adName.test(e.id+' '+(e.getAttribute('class')||''))||e.matches('body,html,main,img,video,canvas,iframe,input,button,select,textarea,a,svg'))return false;
  const r=e.getBoundingClientRect();
  return r.width>=120&&r.height>=90&&![...e.childNodes].some(useful);
});
// A wide one-sided padding or a last grid column with nothing in it. Nothing gets resized: the page
// is centered in the space that was being held for the ad.
const reclaim=()=>{
  if(window!==top||document.fullscreenElement||innerWidth<900)return;
  for(const box of document.querySelectorAll('body,body>*,body>*>*,body>*>*>*,body>*>*>*>*')){
    const r=box.getBoundingClientRect();
    if(r.width<innerWidth*.6||r.height<innerHeight*.6)continue;
    const s=getComputedStyle(box),left=parseFloat(s.paddingLeft),right=parseFloat(s.paddingRight);
    const x=r.right-right/2;
    if(right-left>=120&&right<=450&&x<innerWidth&&[.3,.55,.8].every(f=>{const hit=document.elementFromPoint(x,innerHeight*f);return !hit||hit.contains(box)})){const half=(left+right)/2+'px';set(box,'padding-left',half);set(box,'padding-right',half);continue}
    if(!s.display.endsWith('grid'))continue;
    const cols=s.gridTemplateColumns.split(' ').map(parseFloat),last=cols[cols.length-1],wide=Math.max(...cols);
    if(cols.length<2||cols.length>3||!cols.every(n=>n>=0)||last<120||last>450||wide<last*1.5)continue;
    const edge=r.right-right-last;
    const used=[...box.children].some(c=>{const q=c.getBoundingClientRect(),p=getComputedStyle(c).position;return q.width&&q.height&&p!=='absolute'&&p!=='fixed'&&q.right>edge+4});
    if(!used){set(box,'grid-template-columns',cols.slice(0,-1).map(n=>n+'px').join(' '));set(box,'justify-content','center')}
  }
};
// chess.com sizes its board by the window's height, so hiding its ad leaves a gap on the right.
// Center the board and the panel beside it in the window, both at their own size.
const shift=()=>{
  if(site!=='chess'||window!==top||document.fullscreenElement||innerWidth<900)return;
  const panel=document.querySelector('#board-layout-sidebar,.board-layout-sidebar');
  const board=document.querySelector('wc-chess-board,chess-board')||document.querySelector('#board-layout-chessboard,.board-layout-chessboard');
  if(!panel||!board)return;
  const r=panel.getBoundingClientRect(),b=board.getBoundingClientRect(),width=document.documentElement.clientWidth;
  if(!r.width||r.left<innerWidth*.35||r.top>innerHeight/2)return;
  let both=panel.parentElement;
  while(both&&!both.contains(board))both=both.parentElement;
  if(!both)return;
  // The space starts after the menu down the left side, if there is one.
  let start=0;
  for(const nav of document.querySelectorAll('nav,#sb,.nav-component,.sidebar')){
    const q=nav.getBoundingClientRect();
    if(q.left<=1&&q.width<width*.3&&q.height>innerHeight*.6)start=Math.max(start,q.right);
  }
  if(!start)start=both.getBoundingClientRect().left+(parseFloat(getComputedStyle(both).paddingLeft)||0);
  // Half the difference between the two sides, so they end up equal.
  const move=(width-r.right-(b.left-start))/2;
  if(move<30)return;
  // Only the boxes holding the board or the panel. Moving wide ones as well pushed them off the window.
  for(const box of both.children){
    if(!box.contains(board)&&!box.contains(panel))continue;
    const p=getComputedStyle(box).position;
    if(p!=='static'&&p!=='relative')continue;
    set(box,'position','relative');set(box,'left',move+'px');
  }
};

// Also hide the frames left standing around an ad, so no empty bar remains. Rechecked as the page fills in.
const sweep=()=>{
  undo();
  document.querySelectorAll('['+HIDDEN+']').forEach(e=>e.removeAttribute(HIDDEN));
  const empty=named();
  empty.forEach(e=>e.setAttribute(HIDDEN,''));
  for(const ad of [...document.querySelectorAll(any),...empty]){
    let box=ad.parentElement;
    while(box&&!/^(BODY|HTML|MAIN|ARTICLE)$/.test(box.tagName)&&![...box.childNodes].some(useful)){
      box.setAttribute(HIDDEN,'');
      box=box.parentElement;
    }
  }
  for(const b of document.querySelectorAll('a,button'))if(/^\s*(remove ads|hide ads|go ad[- ]free)\s*$/i.test(b.textContent))b.setAttribute(HIDDEN,'');
  // Moving things must never add a sideways scroll bar that wasn't there before.
  const page=document.documentElement,scrolled=page.scrollWidth>page.clientWidth;
  reclaim();
  shift();
  if(!scrolled&&page.scrollWidth>page.clientWidth)set(page,'overflow-x','clip');
};
addEventListener('DOMContentLoaded',()=>{
  const sheet=new CSSStyleSheet();
  for(const s of [...ads,'['+HIDDEN+']'])try{sheet.insertRule(s+'{display:none!important}')}catch{}
  document.adoptedStyleSheets=[...document.adoptedStyleSheets,sheet];
  let waiting=false;
  // A playing video redraws its clock constantly, so look far less often meanwhile.
  const busy=()=>[...document.querySelectorAll('video')].some(v=>!v.paused&&!v.ended);
  const later=()=>{if(waiting)return;waiting=true;setTimeout(()=>{waiting=false;sweep()},busy()?5000:700)};
  new MutationObserver(later).observe(document.body||document.documentElement,{childList:true,subtree:true});
  later();
  addEventListener('load',later);addEventListener('resize',later);document.addEventListener('fullscreenchange',later);
  if(site==='youtube')setInterval(()=>{const v=document.querySelector('.ad-showing video');if(v&&isFinite(v.duration))v.currentTime=v.duration;document.querySelector('.ytp-skip-ad-button,.ytp-ad-skip-button,.ytp-ad-skip-button-modern')?.click()},100);
});
})();
