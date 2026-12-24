use super::*;
use serde_json::Value;
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
pub struct Workspace{
 auto:bool,last:Instant,excluded:std::collections::HashSet<(String,String)>,
 worker:Option<std::thread::JoinHandle<Result<(Option<Value>,Vec<String>)>>>,
 stop:Arc<AtomicBool>,log:Vec<String>
}
fn confirm(text:&str)->bool{
 rfd::MessageDialog::new().set_title("BackHere").set_description(text)
 .set_buttons(rfd::MessageButtons::YesNo).show()==rfd::MessageDialogResult::Yes
}
impl Workspace{
 pub fn init(db:&Connection)->Self{
 Self{auto:db.query_row("SELECT value FROM settings WHERE key='auto_workspace'",[],|r|r.get::<_,String>(0)).unwrap_or_default()=="1",last:Instant::now(),excluded:Default::default(),worker:None,stop:Default::default(),log:vec![]}
 }
}
impl App{
 fn capture_all(&mut self,auto:bool)->Result<()>{
 self.access()?;
 ensure!(self.ws.worker.is_none(),"Ажиллаж байна");
 let name=if auto||self.name.trim().is_empty(){format!("{} {}",if auto{"Auto"}else{"Workspace"},now() as u64)}else{self.name.clone()};
 let id=self.id.clone();
 self.ws.stop=Default::default();
 let stop=self.ws.stop.clone();
 self.ws.worker=Some(std::thread::spawn(move||{
 let mut s=win::snapshot(&name,&id)?;
 if stop.load(Ordering::Relaxed){return Ok((None,vec!["Зогсоолоо".into()]))}
 s["automatic"]=auto.into();
 let log=s["warnings"].as_array().into_iter().flatten().filter_map(|v|v.as_str().map(str::to_owned)).collect();
 Ok((Some(s),log))
 }));
 Ok(())
 }
 pub fn poll(&mut self,ctx:&egui::Context)->Result<()>{
 if let Some(worker)=&self.ws.worker{
 ctx.request_repaint_after(Duration::from_millis(200));
 if worker.is_finished(){
 let (s,log)=self.ws.worker.take().unwrap().join().map_err(|_|anyhow::anyhow!("Ажиллагаа тасарлаа"))??;
 self.ws.log=log;
 if let Some(s)=s{
 self.access()?;
 recovery::remember(&mut self.db,&s)?;
 if s["automatic"]!=true{self.name.clear();self.msg=tr("saved").into();}
 self.reload()?;
 }
 }
 }else if self.allowed && self.ws.auto && self.ws.last.elapsed().as_secs()>=300{
 self.ws.last=Instant::now();self.capture_all(true)?;ctx.request_repaint();
 }
 Ok(())
 }
 pub fn backup_controls(&mut self,ui:&mut egui::Ui)->Result<()>{
 if ui.button(tr("backupNow")).clicked(){recovery::backup(&self.db,&self.dir)?;self.msg=tr("backupSaved").into();}
 if self.allowed && self.ws.worker.is_none() && ui.button(tr("restoreBackup")).clicked(){
 if let Some(file)=rfd::FileDialog::new().set_directory(self.dir.join("backups")).add_filter("SQLite",&["sqlite3","db"]).pick_file(){
 if confirm("Одоогийн өгөгдлийг нөөцлөөд сонгосон сангийн тэмдэглэл болон ажлын орчноор солих уу? Тохиргоо, лиценз хэвээр үлдэнэ."){
 self.access()?; recovery::restore(&mut self.db,&self.dir,&file)?;self.reload()?;self.msg="Нөөцөөс сэргээлээ".into();
 }
 }
 }
 Ok(())
 }
 pub fn spaces(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.heading(tr("sessions"));
 ui.label("Цонхны гарчиг, файл, вэб хаяг хадгалагдана. Хадгалаагүй өөрчлөлтийг сэргээхгүй.");
 if self.ws.worker.is_some(){
 ui.spinner();
 if ui.button(tr("stop")).clicked(){self.ws.stop.store(true,Ordering::Relaxed);}
 ui.ctx().request_repaint_after(Duration::from_millis(150));
 return Ok(())
 }
 if !self.ws.log.is_empty(){ui.collapsing("Үр дүн",|ui|{for line in &self.ws.log{ui.label(line);}});}
 if self.allowed{
 if ui.checkbox(&mut self.ws.auto,tr("autoWorkspace")).changed(){
 self.access()?;self.ws.last=Instant::now();
 self.db.execute("INSERT OR REPLACE INTO settings VALUES('auto_workspace',?)",[if self.ws.auto{"1"}else{"0"}])?;
 }
 ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Ажлын орчны нэр"));
 if primary(ui,tr("saveWorkspace")){self.capture_all(false)?;ui.ctx().request_repaint();return Ok(())}
 if ui.button(tr("importTabs")).clicked(){
 if let Some(path)=rfd::FileDialog::new().add_filter("JSON",&["json"]).pick_file(){
 self.access()?;recovery::remember(&mut self.db,&db::browser(&path)?)?;self.reload()?;
 }
 }
 if ui.button(tr("hibernate")).clicked() && confirm("Windows нээлттэй ажлыг дискэнд хадгалаад компьютерийг унтраана. Одоо ичээнд оруулах уу?"){
 self.access()?;win::hibernate()?;
 }
 }
 for i in 0..self.sessions.len(){
 let s=&self.sessions[i];
 let id=s["id"].as_str().unwrap_or("").to_owned();
 let n=s["windows"].as_array().map_or(0,Vec::len);
 ui.separator();
 ui.label(format!("{}   ·   {} цонх",s["name"].as_str().unwrap_or(""),n));
 let mut target=None;
 ui.push_id(&id,|ui|ui.collapsing(tr("details"),|ui|{
 for w in s["windows"].as_array().into_iter().flatten(){
 let key=(id.clone(),w["id"].as_str().unwrap_or("").to_string());
 let mut active=!self.ws.excluded.contains(&key);
 if ui.checkbox(&mut active,w["title"].as_str().unwrap_or("")).changed(){
 if active{self.ws.excluded.remove(&key);}else{self.ws.excluded.insert(key);}
 }
 if w["unsaved"]==true{ui.colored_label(Color32::YELLOW,tr("unsavedState"));}
 ui.weak(w["exe"].as_str().unwrap_or(""));
 if let Some(t)=w["target"].as_str().filter(|v|!v.is_empty()){
 if ui.button(t).clicked(){target=Some(t.to_owned());}
 }
 for tab in w["tabs"].as_array().into_iter().flatten(){
 if let Some(t)=tab["url"].as_str().filter(|u|u.starts_with("http")){
 if ui.button(t).clicked(){target=Some(t.to_owned());}
 }
 }
 }
 }));
 if !self.allowed{continue}
 if let Some(t)=target{self.access()?;win::launch(&t,"")?;}
 if ui.button("Энэ орчинд таб нэгтгэх").clicked(){
 if let Some(path)=rfd::FileDialog::new().add_filter("JSON",&["json"]).pick_file(){
 self.access()?;recovery::attach(&mut self.db,&self.sessions[i],&path)?;self.reload()?;break
 }
 }
 if ui.button(tr("restoreWorkspace")).clicked(){
 self.access()?;
 let s=&self.sessions[i];win::validate(s)?;
 let selected:Vec<_>=s["windows"].as_array().unwrap().iter().filter(|w|!self.ws.excluded.contains(&(id.clone(),w["id"].as_str().unwrap_or("").into()))).cloned().collect();
 ensure!(!selected.is_empty(),"Цонх сонгоно уу");
 let urls:usize=selected.iter().map(|w|w["tabs"].as_array().map_or(0,Vec::len)).sum();
 if confirm(&format!("{} цонх, {} таб сэргээх үү? Сонгосон файл, холбоос, хаалттай программ нээгдэж болно. Эх сурвалжид итгэж байвал үргэлжлүүлнэ үү.",selected.len(),urls)){
 let local=s["machine"]==self.id || std::env::var("COMPUTERNAME").is_ok_and(|v|s["machine"].as_str().is_some_and(|x|x.eq_ignore_ascii_case(&v)));
 self.ws.stop=Default::default();let stop=self.ws.stop.clone();
 let device=self.id.clone();
 self.ws.worker=Some(std::thread::spawn(move||{
 let mut log=vec![];
 let mut launched=std::collections::HashSet::new();
 for w in selected{
 if stop.load(Ordering::Relaxed){log.push("Зогсоолоо".into());break}
 let one=serde_json::json!({"machine":device,"windows":[w]});
 let result=if local && win::restore(&one,&device)?==1{"Байрлалыг сэргээлээ".into()}
 else{reopen_and_place(&w,local,&stop,&mut launched).unwrap_or_else(|e|e.to_string())};
 log.push(format!("{} · {}",w["title"],result));
 }
 Ok((None,log))
 }));
 ui.ctx().request_repaint();break
 }
 }
 if ui.button(if self.delete==id{"Устгахыг батлах"}else{tr("delete")}).clicked(){
 self.access()?;
 if self.delete==id{self.db.execute("DELETE FROM sessions WHERE id=?",[id])?;self.reload()?;break}
 self.delete=id;
 }
 }
 Ok(())
 }
}

fn reopen_and_place(w:&Value,local:bool,stop:&AtomicBool,launched:&mut std::collections::HashSet<String>)->Result<String>{
 let exe=w["exe"].as_str().unwrap_or_default().to_lowercase();
 let before=win::current();
 let app_only=w["target"]=="" && w["tabs"].as_array().is_none_or(|v|v.is_empty());
 if app_only {ensure!(!launched.contains(&exe),"Аль хэдийн нээгдсэн");}
 let report=win::reopen(w,local,stop)?;
 if app_only {launched.insert(exe.clone());}
 if exe.is_empty() || !local{return Ok(report)}
 for _ in 0..30{
 if stop.load(Ordering::Relaxed){break}
 std::thread::sleep(Duration::from_millis(200));
 for mut candidate in win::current(){
 if before.iter().any(|previous|previous["hwnd"]==candidate["hwnd"]){continue}
 if candidate["exe"].as_str().unwrap_or_default().to_lowercase()!=exe{continue}
 candidate["rect"]=w["rect"].clone();candidate["show"]=w["show"].clone();
 let fresh=serde_json::json!({"machine":"local","windows":[candidate]});
 if win::restore(&fresh,"local")?==1{return Ok(format!("{report} · Байрлалыг сэргээлээ"))}
 }
 }
 Ok(format!("{report} · Байрлалыг шалгана уу"))
}
