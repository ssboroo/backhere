use crate::{db,win};
use anyhow::{Result,ensure};
use std::path::Path;
use rusqlite::{Connection,OpenFlags};
use serde_json::Value;
use uuid::Uuid;

pub fn backup(db:&Connection,dir:&Path)->Result<()>{
 let folder=dir.join("backups");
 std::fs::create_dir_all(&folder)?;
 let file=folder.join(format!("manual-{}.sqlite3",Uuid::new_v4()));
 let tmp=file.with_extension("tmp");
 db.backup(rusqlite::DatabaseName::Main,&tmp,None)?;
 verify(&readonly(&tmp)?)?;
 std::fs::rename(tmp,file)?;
 Ok(())
}
fn readonly(path:&Path)->Result<Connection>{
 let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY)?;
 db.execute_batch("PRAGMA trusted_schema=OFF;PRAGMA query_only=ON;")?;
 Ok(db)
}
fn verify(source:&Connection)->Result<()>{
 ensure!(source.query_row("PRAGMA integrity_check",[],|r|r.get::<_,String>(0))?=="ok","Нөөц файл гэмтсэн");
 ensure!(source.query_row("SELECT count(*) FROM spots",[],|r|r.get::<_,usize>(0))?<=10000);
 Ok(())
}
pub fn restore(db:&mut Connection,dir:&Path,path:&Path)->Result<()>{
 ensure!(path.metadata()?.len()<=100_000_000);
 let source=readonly(path)?;
 source.execute_batch("BEGIN")?;
 verify(&source)?;
 let rows=db::list(&source)?;
 let has=source.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='sessions')",[],|r|r.get::<_,bool>(0))?;
 let mut sessions=Vec::new();
 if has{
 ensure!(source.query_row("SELECT count(*) FROM sessions",[],|r|r.get::<_,usize>(0))?<=200);
 sessions=db::sessions(&source)?;
 for s in &mut sessions{
 win::validate(s)?;
 ensure!(s["version"]==1 && s["name"].as_str().is_some_and(|v|v.chars().count()<=160) && s["id"].as_str().is_some_and(|v|!v.is_empty()&&v.len()<=100) && s["created"].as_f64().is_some_and(|n|(0.0..=253402300799.).contains(&n)));
 for w in s["windows"].as_array_mut().unwrap(){
 for k in ["hwnd","started","pid"] {w[k]=0.into();}
 w["exe"]="".into();
 }
 }
 }
 drop(source);
 backup(db,dir)?;
 db::export(db,&dir.join("backups").join(format!("before-restore-{}.json",Uuid::new_v4())))?;
 let tx=db.transaction()?;
 tx.execute("DELETE FROM spots",[])?;
 for row in rows{db::save(&tx,&row,true)?;}
 if has{
 tx.execute("DELETE FROM sessions",[])?;
 for s in sessions{db::insert_session(&tx,&s)?;}
 }
 tx.commit()?;
 Ok(())
}
pub fn remember(db:&mut Connection,s:&Value)->Result<()>{
 let tx=db.transaction()?;
 if s["automatic"]==true {
 for old in db::sessions(&tx)?.iter().filter(|x|x["automatic"]==true).skip(19){
 tx.execute("DELETE FROM sessions WHERE id=?",[old["id"].as_str().unwrap_or("")])?;
 }
 }
 db::insert_session(&tx,s)?;
 tx.commit()?;Ok(())
}
pub fn attach(db:&mut Connection,s:&Value,path:&Path)->Result<()>{
 let tabs=db::browser(path)?;
 let mut copy=s.clone();
 let ws=copy["windows"].as_array_mut().ok_or(anyhow::anyhow!("windows"))?;
 let mut targets=tabs["windows"].as_array().unwrap().clone();
 let app=targets[0]["app"].as_str().unwrap().to_lowercase();
 let matches=|w:&Value|w["app"].as_str().unwrap_or("").eq_ignore_ascii_case(&app)||Path::new(w["exe"].as_str().unwrap_or("")).file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(&app));
 let old:Vec<_>=ws.iter().filter(|w|matches(w)).cloned().collect();
 ensure!(!old.is_empty(),"Энэ браузер сонгосон ажлын орчинд алга");
 ws.retain(|w|!matches(w));
 for (i,w) in targets.iter_mut().enumerate(){
 let prior=&old[i.min(old.len()-1)];
 for k in ["rect","show","exe","title"]{w[k]=prior[k].clone();}
 if i<old.len(){for k in ["hwnd","started","pid","id"]{w[k]=prior[k].clone();}}
 }
 ws.extend(targets);
 ensure!(ws.len()<=256);
 win::validate(&copy)?;
 let tx=db.transaction()?;
 tx.execute("DELETE FROM sessions WHERE id=?",[s["id"].as_str().unwrap_or("")])?;
 db::insert_session(&tx,&copy)?;tx.commit()?;Ok(())
}
#[test]fn rollback_and_retention()->Result<()>{
 let dir=std::env::temp_dir().join(Uuid::new_v4().to_string());
 std::fs::create_dir_all(&dir)?;
 let mut db=db::open(&dir)?;
 for i in 0..24{
 remember(&mut db,&serde_json::json!({"version":1,"automatic":i!=0,"created":i,"id":i.to_string(),"name":"Test","windows":[]}))?;
 }
 assert_eq!(db::sessions(&db)?.len(),21);
 let file=dir.join("test.sqlite3");
 db.backup(rusqlite::DatabaseName::Main,&file,None)?;
 db.execute_batch("DELETE FROM sessions; INSERT INTO settings VALUES('language','mn')")?;
 restore(&mut db,&dir,&file)?;
 assert_eq!(db::sessions(&db)?.len(),21);
 assert_eq!(db.query_row("SELECT value FROM settings",[],|r|r.get::<_,String>(0))?,"mn");
 Connection::open(&file)?.execute_batch("INSERT INTO spots VALUES('bad','','','','','',0,0,0)")?;
 assert!(restore(&mut db,&dir,&file).is_err());
 assert_eq!(db::sessions(&db)?.len(),21);
 drop(db);std::fs::remove_dir_all(dir)?;Ok(())
}

pub fn daily(db:&Connection,dir:&Path)->Result<()>{
 let folder=dir.join("backups");std::fs::create_dir_all(&folder)?;
 let day=(crate::now()/86400.) as u64;
 let file=folder.join(format!("native-{day}.sqlite3"));
 let tmp=file.with_extension("partial");
 db.backup(rusqlite::DatabaseName::Main,&tmp,None)?;
 verify(&readonly(&tmp)?)?;
 std::fs::rename(tmp,file)?;
 for entry in std::fs::read_dir(folder)?.flatten(){
 let name=entry.file_name().to_string_lossy().into_owned();
 if name.strip_prefix("native-").and_then(|v|v.strip_suffix(".sqlite3")).and_then(|v|v.parse::<u64>().ok()).is_some_and(|v|v.saturating_add(7)<=day){let _=std::fs::remove_file(entry.path());}
 }
 Ok(())
}
pub fn report(dir:&Path,category:&str){
 use std::io::Write;
 let log=dir.join("backhere.log");
 if log.metadata().is_ok_and(|m|m.len()>=500000){
 let _=std::fs::rename(dir.join("backhere.log.1"),dir.join("backhere.log.2"));
 let _=std::fs::rename(&log,dir.join("backhere.log.1"));
 }
 if let Ok(mut f)=std::fs::OpenOptions::new().append(true).create(true).open(log){
 let _=writeln!(f,"{}  {category}",crate::now() as u64);
 }
}
