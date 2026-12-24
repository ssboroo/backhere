'use strict';
const Session=(()=>{
const colors=['grey','blue','red','yellow','green','pink','purple','cyan','orange'];
const origins=['http://*/*','https://*/*'];
const safe=u=>{try{const url=new URL(u);return BackHereBrowser.http(u)&&!url.username&&!url.password;}catch{return false;}};
const num=(n,a,b)=>Number.isInteger(n)&&n>=a&&n<=b;
function normalize(input){
 const data=BackHereBrowser.normalize(input);
 const source=input.windows.filter(w=>!w.incognito&&w.tabs.length);
 data.windows.forEach((w,i)=>{
  const src=source[i];
  if(num(src.width,200,32768)&&num(src.height,100,32768)&&num(src.left,-100000,100000)&&num(src.top,-100000,100000)){
   Object.assign(w,{width:src.width,height:src.height,left:src.left,top:src.top});
  }
  w.state=['normal','maximized','minimized'].includes(src.state)?src.state:'normal';
  w.focused=src.focused===true;
  w.tabs.forEach((t,j)=>{
   if(!safe(t.url))throw Error('Нэвтрэх мэдээлэл агуулсан URL зөвшөөрөхгүй');
   const x=src.tabs[j];
   if(num(x.y,0,1e8)&&num(x.x,0,1e8))Object.assign(t,{x:x.x,y:x.y});
   if(!t.pinned&&num(x.group?.id,0,2147483647)){
    t.group={id:x.group.id,title:String(x.group.title||'').slice(0,120),
     color:colors.includes(x.group.color)?x.group.color:'grey',collapsed:x.group.collapsed===true};
   }
  });
 });
 return data;
}
async function scrollEnabled(){
 return await chrome.permissions.contains({permissions:['scripting'],origins});
}
async function capture(browser){
 const scroll=await scrollEnabled();
 const windows=[];
 for(const w of await chrome.windows.getAll({populate:true,windowTypes:['normal']})){
  if(w.incognito)continue;
  const tabs=[];
  const groups=new Map();
  for(const t of w.tabs||[]){
   if(!safe(t.url))continue;
   const item={url:t.url,title:t.title,active:t.active,pinned:t.pinned};
   if(t.groupId>=0&&chrome.tabGroups){
    if(!groups.has(t.groupId))groups.set(t.groupId,await chrome.tabGroups.get(t.groupId).catch(()=>null));
    item.group=groups.get(t.groupId);
   }
   if(scroll&&!t.discarded){
    try{
     const [r]=await chrome.scripting.executeScript({target:{tabId:t.id},func:()=>({x:Math.round(scrollX),y:Math.round(scrollY),href:location.href})});
     if(r.result.href===t.url)Object.assign(item,{x:r.result.x,y:r.result.y});
    }catch{}
   }
   tabs.push(item);
  }
  if(tabs.length)windows.push({tabs,width:w.width,height:w.height,left:w.left,top:w.top,state:w.state,focused:w.focused});
 }
 return normalize({format:'backhere-browser',version:1,browser,windows});
}
function same(w,s){
 return !w.incognito&&w.tabs.length===s.tabs.length&&w.tabs.every((t,i)=>t.url===s.tabs[i].url);
}
async function scrollToSaved(id,t){
 if(t.y===undefined)return;
 for(let i=0;i<30;i++){
  const current=await chrome.tabs.get(id);
  if(current.discarded)return;
  if(current.status==='complete'&&current.url===t.url){
   await chrome.scripting.executeScript({target:{tabId:id},func:(href,x,y)=>{
    if(location.href===href&&!scrollX&&!scrollY)window.scrollTo(x,y);
   },args:[t.url,t.x,t.y]});
   return;
  }
  await new Promise(r=>setTimeout(r,300));
 }
}
async function restore(input){
 const data=normalize(input);
 const existing=(await chrome.windows.getAll({populate:true,windowTypes:['normal']}))
  .filter(w=>!w.incognito).map(w=>({...w,tabs:w.tabs.filter(t=>safe(t.url))}));
 const scroll=await scrollEnabled();
 let focus,opened=0,reused=0,missed=0;
 const pending=[];
 for(const s of data.windows){
  const idx=existing.findIndex(w=>same(w,s));
  let win;
  if(idx!==-1){win=existing.splice(idx,1)[0];reused++;}
  else{
   win=await chrome.windows.create({url:s.tabs.map(t=>t.url),focused:false});
   opened++;
  }
  const tabs=win.tabs||await chrome.tabs.query({windowId:win.id});
  if(tabs.length!==s.tabs.length){missed++;continue;}
  const groups=new Map();
  for(const [i,t] of s.tabs.entries()){
   const id=tabs[i].id;
   if(tabs[i].pinned!==t.pinned)await chrome.tabs.update(id,{pinned:t.pinned});
   if(idx===-1&&scroll)pending.push(scrollToSaved(id,t).catch(()=>{missed++;}));
   if(idx===-1&&t.group){
    if(!groups.has(t.group.id))groups.set(t.group.id,{...t.group,ids:[]});
    groups.get(t.group.id).ids.push(id);
   }
  }
  const active=s.tabs.findIndex(t=>t.active);
  if(active>=0)await chrome.tabs.update(tabs[active].id,{active:true});
  for(const g of groups.values()){
   try{
    const gid=await chrome.tabs.group({tabIds:g.ids,createProperties:{windowId:win.id}});
    await chrome.tabGroups.update(gid,{title:g.title,color:g.color,collapsed:g.collapsed});
   }catch{missed++;}
  }
  try{
   if(s.width){
    await chrome.windows.update(win.id,{state:'normal'});
    await chrome.windows.update(win.id,{left:s.left,top:s.top,width:s.width,height:s.height});
   }
   if(s.state!=='normal')await chrome.windows.update(win.id,{state:s.state});
  }catch{missed++;}
  if(s.focused)focus=win.id;
 }
 await Promise.all(pending);
 if(focus)await chrome.windows.update(focus,{focused:true});
 return {opened,reused,missed};
}
return {normalize,safe,same,capture,restore,origins,scrollEnabled};
})();
if(typeof module!=='undefined')module.exports=Session;
