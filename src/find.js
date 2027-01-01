((q,step)=>{const H=CSS.highlights;H.delete('rf');H.delete('rc');if(!q){window.__rf=null;return[0,0]}
const needle=q.toLowerCase(),all=[],walk=document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT);
for(let n;n=walk.nextNode();){const p=n.parentElement;if(!p||!p.checkVisibility({visibilityProperty:true}))continue;
const t=n.data.toLowerCase();for(let i=t.indexOf(needle);i>=0&&all.length<2000;i=t.indexOf(needle,i+needle.length)){
const r=new Range();r.setStart(n,i);r.setEnd(n,i+needle.length);all.push(r)}}
if(!all.length)return[0,0];
const old=window.__rf,at=old&&old.q===q?(old.at+step+all.length)%all.length:0;window.__rf={q,at};
if(!window.__rfs){window.__rfs=new CSSStyleSheet();__rfs.replaceSync('::highlight(rf){background:#ffe27a;color:#000}::highlight(rc){background:#ff8a2a;color:#000}');document.adoptedStyleSheets=[...document.adoptedStyleSheets,__rfs]}
const now=all[at];H.set('rf',new Highlight(...all));const c=new Highlight(now);c.priority=1;H.set('rc',c);
now.startContainer.parentElement.scrollIntoView({block:'center'});return[at+1,all.length]})
