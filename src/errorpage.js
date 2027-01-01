((status,url,theme,accent,css)=>{
// Only ever replaces the engine's own error page. Certificate warnings (1-5) are left alone.
if(location.protocol!=='chrome-error:'||(status>=1&&status<=5))return;
const code=((document.body.innerText.match(/\b(ERR_[A-Z_]+|HTTP ERROR \d+)\b/)||[])[0])||'';
let host=url;try{host=new URL(url).hostname||url}catch{}
const [title,note]=status===11||!navigator.onLine?["You're offline","Check your connection. This page reloads by itself once you're back online."]
  :status===13?["Can't find this site",host+' has no address. Check the spelling.']
  :status===7?['This site took too long',host+" didn't answer in time."]
  :status===6||status===12?["Can't reach this site",host+' refused the connection or is down.']
  :status===9||status===10?['The connection was interrupted','Try loading the page again.']
  :["This page didn't load",host+' could not be shown.'];
const sheet=new CSSStyleSheet();
sheet.replaceSync(css+`:root{--accent:${accent};color-scheme:${theme}}
body{display:flex;align-items:center;justify-content:center;min-height:100vh;padding:24px}
main{width:100%;max-width:440px;animation:rise .24s cubic-bezier(.16,1,.3,1)}
@keyframes rise{from{opacity:0;transform:translateY(8px)}}
.mark{display:flex;align-items:center;justify-content:center;width:64px;height:64px;border-radius:var(--r-lg);background:var(--tint);color:var(--accent)}
.mark svg{width:34px;height:34px}
h1{margin:20px 0 6px}
p{margin:0 0 20px;color:var(--muted);font-size:14px}
.acts{display:flex;align-items:center;gap:8px}
.acts small{margin-left:auto}`);
document.querySelectorAll('style,link[rel=stylesheet]').forEach(e=>e.remove());
document.adoptedStyleSheets=[sheet];
for(const e of [document.documentElement,document.body])for(const a of [...e.attributes])e.removeAttribute(a.name);
const make=(tag,cls,text)=>{const e=document.createElement(tag);if(cls)e.className=cls;if(text)e.textContent=text;return e};
const ns='http://www.w3.org/2000/svg',icon=document.createElementNS(ns,'svg'),path=document.createElementNS(ns,'path');
icon.setAttribute('viewBox','0 0 24 24');
path.setAttribute('d','M7 12l5 5-1.5 1.5a3.5 3.5 0 0 1-5-5zM5.5 18.5L3 21M17 12l-5-5 1.5-1.5a3.5 3.5 0 0 1 5 5zM18.5 5.5L21 3M9 11l2-2M13 15l2-2');
icon.append(path);
const mark=make('div','mark'),main=make('main'),acts=make('div','acts');
mark.append(icon);
const again=make('button','btn primary','Try again'),back=make('button','btn','Go back');
again.onclick=()=>location.reload();
back.onclick=()=>history.back();
back.disabled=history.length<2;
acts.append(again,back,make('small','',code));
main.append(mark,make('h1','',title),make('p','',note),acts);
document.body.replaceChildren(main);
document.title=host;
addEventListener('online',()=>location.reload(),{once:true});
})
