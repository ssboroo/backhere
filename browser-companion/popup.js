'use strict';
const $=id=>document.getElementById(id);
const status=s=>$('status').textContent=s;
let saved=null,historyItems=[];
function select(data){
 saved=data;
 $('restore').disabled=!data;
 status(data?data.windows.length+' цонх · '+data.windows.reduce((n,w)=>n+w.tabs.length,0)+' таб':'Нөөц сонгоно уу');
}
async function init(){
 const prefs=await chrome.storage.local.get(['auto','browser','history','error']);
 $('browser').value=prefs.browser||(navigator.userAgent.includes('Edg/')?'msedge.exe':'chrome.exe');
 $('auto').checked=!!prefs.auto;
 $('scroll').checked=await Session.scrollEnabled();
 historyItems=prefs.history||[];
 $('history').replaceChildren(...historyItems.map((h,i)=>new Option(new Date(h.time).toLocaleString(),i)));
 select(historyItems[0]?.data);
 if(prefs.error)status(prefs.error);
}
$('history').onchange=()=>select(historyItems[$('history').value]?.data);
$('auto').onchange=async()=>{await chrome.storage.local.set({auto:$('auto').checked,browser:$('browser').value});status($('auto').checked?'Нэг минутын дараа хадгална':'Автомат хадгалалт зогслоо');};
$('browser').onchange=()=>chrome.storage.local.set({browser:$('browser').value});
$('scroll').onchange=async()=>{
 const grant={permissions:['scripting'],origins:Session.origins};
 try{if($('scroll').checked)await chrome.permissions.request(grant);else await chrome.permissions.remove(grant);}
 finally{$('scroll').checked=await Session.scrollEnabled();}
};
$('clear').onclick=async()=>{
 if(!confirm('Автомат хадгалалтыг зогсоож дотоод түүхийг устгах уу?'))return;
 await chrome.storage.local.set({auto:false,history:[],error:''});await init();
};
$('export').onclick=async()=>{
 try{
 const data=await Session.capture($('browser').value);
 const blob=new Blob([JSON.stringify(data)],{type:'application/json'});
 if(blob.size>5000000)throw Error('5 MB-аас их байна');
 const url=URL.createObjectURL(blob);
 try{await chrome.downloads.download({url,filename:'BackHere-'+Date.now()+'.json',saveAs:true});}
 finally{setTimeout(()=>URL.revokeObjectURL(url),60000);}
 }catch(e){status(e.message);}
};
$('file').onchange=async()=>{
 select(null);
 try{const f=$('file').files[0];if(!f)return;if(f.size>5000000)throw Error('5 MB-аас их байна');select(Session.normalize(JSON.parse(await f.text())));}
 catch(e){status(e.message);}
};
$('restore').onclick=async()=>{
 if(!saved||!confirm('Сонгосон цонх, табуудыг сэргээх үү? Зөвхөн итгэлтэй эх сурвалжийн нөөцийг нээнэ үү.'))return;
 $('restore').disabled=true;
 try{
 const result=await chrome.runtime.sendMessage({action:'restore',data:saved});
 if(result.error)throw Error(result.error);
 status('Шинээр нээсэн '+result.opened+' · Хэвээр ашигласан '+result.reused+' · Алдаа '+result.missed);
 }catch(e){status(e.message);}finally{$('restore').disabled=false;}
};
init().catch(e=>status(e.message));
