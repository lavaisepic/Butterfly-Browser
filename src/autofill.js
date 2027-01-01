((accent,theme)=>{
// Butterfly's own autofill: emails, usernames and phone numbers typed on this site.
const KEY='butterflyFill';
const load=()=>{try{const l=JSON.parse(localStorage.getItem(KEY));return Array.isArray(l)?l.filter(v=>typeof v==='string'):[]}catch{return[]}};
const save=l=>{try{localStorage.setItem(KEY,JSON.stringify(l.slice(0,5)))}catch{}};
const wanted=f=>f instanceof HTMLInputElement&&!f.readOnly&&!f.disabled&&['text','email','tel'].includes(f.type)&&!/one-time|cc-/.test(f.autocomplete)
  &&(f.type!=='text'||/user|email|tel/.test(f.autocomplete)||/user|email|login/i.test(f.name+' '+f.id));
let host=null,field=null;
const close=()=>{host?.remove();host=null;field=null};
const put=(f,v)=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(f,v);for(const t of ['input','change'])f.dispatchEvent(new Event(t,{bubbles:true}))};
// Built node by node: sites such as Google forbid writing HTML as text.
const open=f=>{
  close();
  const typed=f.value.toLowerCase(),list=load().filter(v=>v.toLowerCase().startsWith(typed)&&v.toLowerCase()!==typed);
  if(!list.length)return;
  field=f;
  host=document.createElement('div');
  const r=f.getBoundingClientRect();
  host.style.cssText=`all:initial;position:fixed;z-index:2147483647;left:${r.left}px;top:${r.bottom+4}px;width:${Math.max(r.width,220)}px;color-scheme:${theme}`;
  const root=host.attachShadow({mode:'closed'}),sheet=new CSSStyleSheet();
  sheet.replaceSync(`.box{padding:4px;border:1px solid light-dark(#19202b1f,#ffffff17);border-radius:12px;background:light-dark(#fff,#161a22);color:light-dark(#19202b,#e6ebf3);box-shadow:0 8px 18px #0000003c;font:13px/1.4 "Segoe UI",system-ui,sans-serif}
.row{display:flex;align-items:center;height:32px;border-radius:8px;cursor:pointer}
.row:hover{background:color-mix(in srgb,${accent} 20%,transparent)}
span{flex:1;padding:0 10px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
button{width:28px;height:28px;margin-right:2px;border:0;border-radius:8px;background:none;color:inherit;font-size:16px;cursor:pointer}`);
  root.adoptedStyleSheets=[sheet];
  const box=document.createElement('div');box.className='box';
  for(const value of list){
    const row=document.createElement('div'),name=document.createElement('span'),x=document.createElement('button');
    row.className='row';name.textContent=value;x.textContent='×';x.title='Forget';
    row.onmousedown=e=>{e.preventDefault();if(!e.isTrusted)return;close();put(f,value);f.blur();f.focus()};
    x.onmousedown=e=>{e.preventDefault();e.stopPropagation();if(!e.isTrusted)return;save(load().filter(v=>v!==value));open(f)};
    row.append(name,x);box.append(row);
  }
  root.append(box);
  document.documentElement.append(host);
};
const remember=f=>{const v=f.value.trim();if(wanted(f)&&v.length>2&&v.length<100)save([v,...load().filter(o=>o!==v)])};
addEventListener('focusin',e=>{if(wanted(e.target))open(e.target)},true);
addEventListener('click',e=>{if(wanted(e.target)&&!host)open(e.target)},true);
addEventListener('input',e=>{if(e.isTrusted&&wanted(e.target))open(e.target)},true);
addEventListener('change',e=>{if(e.isTrusted&&wanted(e.target))remember(e.target)},true);
addEventListener('keydown',e=>{if(e.key==='Enter'&&e.isTrusted&&wanted(e.target))remember(e.target);if(['Enter','Escape','Tab'].includes(e.key))close()},true);
addEventListener('focusout',e=>{if(e.target===field)close()},true);
addEventListener('scroll',close,true);
addEventListener('resize',close);
})
