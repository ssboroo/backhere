'use strict';
importScripts('model.js','session.js');
async function schedule(){
 const {auto}=await chrome.storage.local.get('auto');
 if(auto)await chrome.alarms.create('backhere',{periodInMinutes:1});
 else await chrome.alarms.clear('backhere');
}
chrome.runtime.onStartup.addListener(schedule);
chrome.runtime.onInstalled.addListener(schedule);
chrome.storage.onChanged.addListener((changes,area)=>{if(area==='local'&&changes.auto)schedule();});
let busy=false;
async function save(){
 if(busy)return;
 busy=true;
 try{
  const {auto,browser='chrome.exe',history=[]}=await chrome.storage.local.get(['auto','browser','history']);
  if(!auto)return;
  const data=await Session.capture(browser);
  if(!(await chrome.storage.local.get('auto')).auto)return;
  if(JSON.stringify(history[0]?.data)===JSON.stringify(data))return;
  const list=[{time:Date.now(),data},...history].slice(0,5);
  while(list.length>1&&new TextEncoder().encode(JSON.stringify(list)).length>8000000)list.pop();
  await chrome.storage.local.set({history:list,error:''});
 }catch(e){await chrome.storage.local.set({error:e.message});}
 finally{busy=false;}
}
chrome.alarms.onAlarm.addListener(a=>{if(a.name==='backhere')save();});
chrome.runtime.onMessage.addListener((msg,sender,reply)=>{
 if(sender.id!==chrome.runtime.id||msg.action!=='restore')return;
 if(busy){reply({error:'Түр хүлээнэ үү'});return;}
 busy=true;
 Session.restore(msg.data).then(reply).catch(e=>reply({error:e.message}))
 .finally(()=>{busy=false;});
 return true;
});
