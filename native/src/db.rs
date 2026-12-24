use anyhow::{ensure,Result};
use rusqlite::{Connection,params};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use std::path::Path;
use uuid::Uuid;

#[derive(Default,Serialize,Deserialize,Clone)]
pub struct Spot {
 pub id:String,pub title:String,pub target:String,pub note:String,pub project:String,
 pub position:String,pub created:f64,pub done:u8,pub pinned:u8
}
pub fn valid(t:&str)->bool{
 if t.trim()!=t || t.chars().any(char::is_control){return false}
 if t.starts_with("https://")||t.starts_with("http://"){
 return url::Url::parse(t).is_ok_and(|u|u.has_host() && u.username().is_empty() && u.password().is_none());
 }
 let p=Path::new(t);
 p.is_absolute() && t.as_bytes().get(1)==Some(&b':') && !t[2..].contains(':')
}
pub fn open(dir:&Path)->Result<Connection>{
 let path=dir.join("backhere.sqlite3");
 let db=Connection::open(&path)?;
 db.busy_timeout(std::time::Duration::from_secs(10))?;
 if path.metadata()?.len()>0 {
 let backups=dir.join("backups");std::fs::create_dir_all(&backups)?;
 let day=(crate::now()/86400.) as u64;
 let out=backups.join(format!("native-{day}.sqlite3"));
 if !out.try_exists()? {
 let tmp=out.with_extension("partial");
 db.backup(rusqlite::DatabaseName::Main,&tmp,None)?;
 std::fs::rename(tmp,out)?;
 for e in std::fs::read_dir(backups)?.flatten(){
 let name=e.file_name().to_string_lossy().to_string();
 if let Some(n)=name.strip_prefix("native-").and_then(|v|v.strip_suffix(".sqlite3")).and_then(|s|s.parse::<u64>().ok()){
 if n.saturating_add(7)<=day {let _=std::fs::remove_file(e.path());}
 }
 }
 }
 }
 db.execute_batch("PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS spots(id TEXT PRIMARY KEY,title TEXT NOT NULL,target TEXT NOT NULL,note TEXT NOT NULL,project TEXT NOT NULL,position TEXT NOT NULL,created REAL NOT NULL,done INTEGER NOT NULL,pinned INTEGER NOT NULL);
 CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS sessions(id TEXT PRIMARY KEY,name TEXT NOT NULL,created REAL NOT NULL,payload TEXT NOT NULL);")?;
 Ok(db)
}
pub fn list(db:&Connection)->Result<Vec<Spot>>{
 let mut stmt=db.prepare("SELECT id,title,target,note,project,position,created,done,pinned FROM spots ORDER BY pinned DESC,created DESC")?;
 let rows=stmt.query_map([],|r|Ok(Spot{id:r.get(0)?,title:r.get(1)?,target:r.get(2)?,note:r.get(3)?,project:r.get(4)?,position:r.get(5)?,created:r.get(6)?,done:r.get(7)?,pinned:r.get(8)?}))?;
 Ok(rows.collect::<rusqlite::Result<_>>()?)
}
pub fn save(db:&Connection,s:&Spot,import:bool)->Result<()>{
 ensure!(!s.title.trim().is_empty() && !s.note.trim().is_empty(),"Гарчиг болон дараагийн алхмаа бичнэ үү");
 ensure!(valid(&s.target),"Вэб хаяг эсвэл файлын бүтэн зам оруулна уу");
 for (v,max) in [(&s.title,160),(&s.project,80),(&s.target,2048),(&s.note,4000),(&s.position,160),(&s.id,100)]{
 ensure!(v.chars().count()<=max && !v.contains('\0'),"Талбарын утга хэт урт эсвэл буруу");
 }
 ensure!(s.done<=1 && s.pinned<=1 && (0.0..=8640000000000.).contains(&s.created));
 let (id,t)=if s.id.is_empty(){ensure!(!import);(Uuid::new_v4().to_string(),crate::now())}else{(s.id.clone(),s.created)};
 let op=if import{"IGNORE"}else{"REPLACE"};
 db.execute(&format!("INSERT OR {op} INTO spots(id,title,target,note,project,position,created,done,pinned) VALUES(?,?,?,?,?,?,?,?,?)"),params![id,s.title,s.target,s.note,s.project,s.position,t,s.done,s.pinned])?;
 Ok(())
}
pub fn sessions(db:&Connection)->Result<Vec<Value>>{
 let mut stmt=db.prepare("SELECT payload FROM sessions ORDER BY created DESC")?;
 let rows=stmt.query_map([],|r|r.get::<_,String>(0))?;
 rows.map(|s|Ok(serde_json::from_str(&s?)?)).collect()
}
pub fn export(db:&Connection,path:&Path)->Result<()>{
 ensure!(path.extension().is_some_and(|e|e.eq_ignore_ascii_case("json")));
 let tmp=path.with_extension(format!("{}.tmp",Uuid::new_v4()));
 std::fs::write(&tmp,serde_json::to_vec_pretty(&json!({"version":2,"items":list(db)?,"sessions":sessions(db)?}))?)?;
 std::fs::rename(tmp,path)?;
 Ok(())
}
pub fn insert_session(db:&Connection,s:&Value)->Result<()>{
 let data=s.to_string();
 ensure!(data.len()<=8000000 && s["version"]==1 && !s["name"].as_str().unwrap_or("").trim().is_empty());
 db.execute("INSERT OR IGNORE INTO sessions VALUES(?,?,?,?)",params![s["id"].as_str().unwrap(),s["name"].as_str().unwrap(),s["created"].as_f64().unwrap(),data])?;
 ensure!(db.query_row("SELECT count(*) FROM sessions",[],|r|r.get::<_,i32>(0))?<=200,"200 ажлын орчин хадгалах боломжтой");
 Ok(())
}
pub fn import(db:&mut Connection,path:&Path)->Result<()>{
 ensure!(path.metadata()?.len()<=10000000);
 let v:Value=serde_json::from_slice(&std::fs::read(path)?)?;
 ensure!(v["version"]==1||v["version"]==2);
 let items:Vec<Spot>=serde_json::from_value(v["items"].clone())?;
 ensure!(items.len()<=10000);
 let tx=db.transaction()?;
 for s in items {save(&tx,&s,true)?;}
 if v["version"]==2 && v.get("sessions").is_some(){
 let arr=v["sessions"].as_array().ok_or(anyhow::anyhow!("sessions"))?;
 ensure!(arr.len()<=200);
 for s in arr {
 let mut s=s.clone();
 ensure!(s["id"].as_str().is_some_and(|v|!v.is_empty()&&v.len()<=100) && s["created"].as_f64().is_some_and(|v|(0.0..=253402300799.).contains(&v)));
 for (k,n) in [("name",160),("note",4000),("machine",256)]{ensure!(s[k].as_str().is_some_and(|v|v.chars().count()<=n));}
 let windows=s["windows"].as_array_mut().ok_or(anyhow::anyhow!("windows"))?;
 ensure!(windows.len()<=256);
 for w in windows {
 ensure!(w.is_object());
 for k in ["hwnd","pid","started"] {w[k]=json!(0);}
 w["exe"]=json!("");
 }
 crate::win::validate(&s)?;
 insert_session(&tx,&s)?;
 }
 }
 tx.commit()?;Ok(())
}
#[test]fn legacy_roundtrip()->Result<()>{
 let dir=std::env::temp_dir().join(Uuid::new_v4().to_string());
 std::fs::create_dir_all(&dir)?;
 let mut db=open(&dir)?;
 let s=Spot{title:"Өглөө".into(),note:"Шалгах".into(),target:"https://example.com".into(),..Default::default()};
 save(&db,&s,false)?;
 let path=dir.join("backup.json");
 export(&db,&path)?;import(&mut db,&path)?;
 assert_eq!(list(&db)?.len(),1);
 db.execute("DELETE FROM spots",[])?;
 import(&mut db,&path)?;
 assert_eq!(list(&db)?[0].title,"Өглөө");
 drop(db);drop(open(&dir)?);std::fs::remove_dir_all(dir)?;Ok(())
}

pub fn browser(path:&Path)->Result<Value>{
 ensure!(path.metadata()?.len()<=10000000);
 let v:Value=serde_json::from_slice(&std::fs::read(path)?)?;
 ensure!(v["format"]=="backhere-browser" && v["version"]==1);
 let browser=v["browser"].as_str().unwrap_or("");
 ensure!(matches!(browser,"chrome.exe"|"msedge.exe"|"firefox.exe"|"brave.exe"|"opera.exe"|"vivaldi.exe"));
 let arr=v["windows"].as_array().ok_or(anyhow::anyhow!("windows"))?;
 ensure!(arr.len()<=64);
 let mut windows=vec![];
 for w in arr {
 if !w["incognito"].is_null() && w["incognito"]!=false{continue}
 let tabs=w["tabs"].as_array().ok_or(anyhow::anyhow!("tabs"))?;
 if tabs.is_empty(){continue}
 ensure!(tabs.len()<=200);
 let mut cleaned=vec![];
 for t in tabs{
 let url=t["url"].as_str().unwrap_or("");
 ensure!(url.len()<=4096 && url.starts_with("http") && valid(url));
 let title:String=t["title"].as_str().unwrap_or("").chars().take(512).collect();
 cleaned.push(json!({"title":title,"url":url,"active":t["active"]==true,"pinned":t["pinned"]==true}));
 }
 windows.push(json!({"id":Uuid::new_v4().to_string(),"title":browser,"exe":"","app":browser,"target":"","position":"","kind":"browser","show":1,"rect":[0,0,960,720],"hwnd":0,"pid":0,"started":0,"unsaved":false,"tabs":cleaned}));
 }
 ensure!(!windows.is_empty());
 Ok(json!({"id":Uuid::new_v4().to_string(),"name":format!("Browser · {browser}"),"note":"","machine":"","created":crate::now(),"version":1,"windows":windows,"warnings":[]}))
}
