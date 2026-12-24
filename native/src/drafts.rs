use super::*;
use serde_json::Value;
use std::{process::{Command,Stdio},os::windows::process::CommandExt,thread};
#[derive(Default)]
pub struct Drafts{
 auto:bool,last:Option<Instant>,job:Option<thread::JoinHandle<Result<Value>>>,rows:Vec<Value>,status:String
}
impl Drafts{
 pub fn init(db:&Connection)->Self{
 Self{auto:db.query_row("SELECT value FROM settings WHERE key='office_drafts'",[],|r|r.get::<_,String>(0)).unwrap_or_default()=="1",..Default::default()}
 }
 pub fn idle(&self)->bool{self.job.is_none()}
 fn begin(&mut self,action:&'static str,export:Option<(String,PathBuf)>){
 self.last=Some(Instant::now());
 self.job=Some(thread::spawn(move||run(action,export)));
 }
}
fn run(action:&str,export:Option<(String,PathBuf)>)->Result<Value>{
 use std::io::Read;
 let root=std::env::var_os("SystemRoot").ok_or(anyhow::anyhow!("Windows"))?;
 let mut cmd=Command::new(PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
 cmd.args(["-NoLogo","-NoProfile","-NonInteractive","-Command",include_str!("drafts.ps1")])
 .creation_flags(0x08000000).env("BH_ACTION",action).env_remove("BH_RESTORE").env_remove("BH_FILE")
 .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
 if let Some((name,path))=export{cmd.env("BH_FILE",name).env("BH_RESTORE",path);}
 let mut child=cmd.spawn()?;
 let pipe=child.stdout.take().unwrap();
 let reader=thread::spawn(move||{let mut bytes=vec![];let _=pipe.take(4000000).read_to_end(&mut bytes);bytes});
 let start=Instant::now();
 loop{
 if let Some(status)=child.try_wait()?{ensure!(status.success(),"Office хуулбар үүсгэж чадсангүй. Сэргээхдээ шинэ файлын нэр сонгоно уу.");break}
 if start.elapsed()>Duration::from_secs(60){let _=child.kill();let _=child.wait();anyhow::bail!("Office хариу өгсөнгүй")}
 thread::sleep(Duration::from_millis(120));
 }
 let bytes=reader.join().map_err(|_|anyhow::anyhow!("Read"))?;
 Ok(serde_json::from_slice(bytes.strip_prefix(&[239,187,191]).unwrap_or(&bytes))?)
}
impl App{
 pub fn draft_tick(&mut self,ctx:&egui::Context){
 if self.drafts.job.as_ref().is_some_and(|j|j.is_finished()){
 let res=self.drafts.job.take().unwrap().join();
 match res{
 Ok(Ok(v)) if v.is_array()=>self.drafts.status="Шинэ файл үүслээ. Word XML файлыг Word дотроос нээнэ үү.".into(),
 Ok(Ok(v))=>{
 self.drafts.rows=v["rows"].as_array().cloned().unwrap_or_default();
 self.drafts.status=format!("Хамгаалсан баримт {} · Алдаа {}",v["count"],v["errors"]);
 }
 Ok(Err(e))=>self.drafts.status=e.to_string(),
 Err(_)=>self.drafts.status="Нөөцлөлт тасарлаа".into()
 }
 }
 if self.allowed && self.drafts.auto && self.drafts.idle() && self.drafts.last.is_none_or(|v|v.elapsed().as_secs()>=60){
 if self.access().is_ok(){self.drafts.begin("save",None);}
 }
 if !self.drafts.idle(){ctx.request_repaint_after(Duration::from_millis(500));}
 }
 pub fn draft_controls(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.heading("Word, Excel · Хадгалаагүй өөрчлөлт");
 ui.label("Нээлттэй, өөрчлөгдсөн баримтын сүүлийн 5 хуулбарыг Windows хэрэглэгчийн түлхүүрээр хамгаална. Excel түр файл үүсгэнэ. Нууц үгтэй болон зарим хамгаалалттай файл алгасагдана.");
 if self.allowed && ui.checkbox(&mut self.drafts.auto,"Минут тутамд хуулбарлах").changed(){
 self.db.execute("INSERT OR REPLACE INTO settings VALUES('office_drafts',?)",[if self.drafts.auto{"1"}else{"0"}])?;
 }
 ui.label(&self.drafts.status);
 if !self.drafts.idle(){ui.spinner();return Ok(())}
 if self.allowed && primary(ui,"Одоо хуулбарлах"){self.access()?;self.drafts.begin("save",None);ui.ctx().request_repaint();return Ok(())}
 if ui.button("Хадгалсан хувилбаруудыг харах").clicked(){self.drafts.begin("list",None);ui.ctx().request_repaint();return Ok(())}
 let mut export=None;
 for item in &self.drafts.rows{
 let ext=item["kind"].as_str().unwrap_or("");
 ui.separator();
 ui.strong(item["label"].as_str().unwrap_or(""));
 ui.label(format!("{}  {}",item["time"].as_str().unwrap_or(""),item["position"].as_str().unwrap_or("")));
 if ui.button("Шинэ файл болгон гаргах").clicked(){
 if let Some(path)=rfd::FileDialog::new().set_file_name(format!("Recovered-{}.{}",now() as u64,ext)).save_file(){
 ensure!(!path.try_exists()?,"Өөр нэр сонгоно уу");
 export=Some((item["file"].as_str().unwrap_or("").to_string(),path));
 }
 }
 }
 if export.is_some(){self.drafts.begin("restore",export);ui.ctx().request_repaint();}
 Ok(())
 }
}
