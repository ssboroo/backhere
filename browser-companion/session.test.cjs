const assert=require('node:assert/strict');
global.BackHereBrowser=require('./model.js');
const session=require('./session.js');
const tab={url:'https://example.org/',active:true,pinned:false,group:{id:2,color:'blue',title:'Work'},x:10,y:1200};
const input={format:'backhere-browser',version:1,browser:'chrome.exe',windows:[
 {tabs:[tab],width:1280,height:720,left:40,top:60,focused:true},
 {tabs:[tab],incognito:true}
]};
const data=session.normalize(input);
assert.equal(data.windows.length,1);
assert.equal(data.windows[0].tabs[0].y,1200);
assert.equal(data.windows[0].tabs[0].group.title,'Work');
assert.equal(data.windows[0].width,1280);
assert(!session.safe('file:///C:/'));
assert(!session.safe('https://user:pass@example.org/'));
assert(!session.safe('javascript:1'));
let made=0,grouped=0;
const live={id:3,tabs:[{id:8,...tab}]};
global.chrome={windows:{getAll:async()=>[live],create:async()=>{made++;return live},update:async()=>{}},
 permissions:{contains:async()=>false},tabs:{update:async()=>{},group:async()=>4},tabGroups:{update:async()=>grouped++}};
(async()=>{
 assert.equal((await session.restore(data)).reused,1);
 assert.equal(made,0);
 data.windows[0].tabs[0].url='https://example.org/next';
 assert.equal((await session.restore(data)).opened,1);
 assert.equal(grouped,1);
 console.log('Window reuse, tab groups, geometry, scroll metadata and private window exclusion passed');
})().catch(e=>{console.error(e);process.exitCode=1});