#![windows_subsystem="windows"]
mod auth;
fn now()->f64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64()}
mod db;
mod lang;
mod tray;
use lang::tr;
mod win;
use db::Spot;
use anyhow::{ensure,Result};
use eframe::egui::{self,Color32,RichText,Key,ViewportCommand};
use std::{path::PathBuf,time::{Instant,Duration}};
use rusqlite::Connection;
const MINT:Color32=Color32::from_rgb(94,230,193);
const INK:Color32=Color32::from_rgb(13,21,35);
const CARD:Color32=Color32::from_rgb(25,39,58);
struct App{
 hotkey:String,active_key:String,tray:Option<tray_icon::TrayIcon>,hide:bool,exit:bool,background:bool,
 dir:PathBuf,db:Connection,id:String,license:String,allowed:bool,key:String,
 rows:Vec<Spot>,sessions:Vec<serde_json::Value>,page:usize,query:String,
 draft:Spot,editing:bool,msg:String,name:String,focus:bool,
 rx:std::sync::mpsc::Receiver<Option<(String,String,String)>>,tick:Instant,delete:String
}
impl App{
 fn init(ctx:&egui::Context)->Result<Self>{
 let dir=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(anyhow::anyhow!("LOCALAPPDATA"))?).join("BackHere");
 std::fs::create_dir_all(&dir)?;
 let db=db::open(&dir)?;
 let id=auth::device()?;
 lang::set(db.query_row("SELECT value FROM settings WHERE key='language'",[],|r|r.get(0)).unwrap_or_else(|_|"mn".into()));
 let (allowed,license)=auth::check(&dir,&id,None).unwrap_or_else(|e|(false,e.to_string()));
 let mut visuals=egui::Visuals::dark();
 visuals.panel_fill=INK;visuals.window_fill=CARD;
 visuals.selection.bg_fill=Color32::from_rgb(22,97,91);
 visuals.widgets.inactive.bg_fill=CARD;
 visuals.override_text_color=Some(Color32::from_rgb(226,235,248));
 ctx.set_visuals(visuals);
 ctx.style_mut(|s|{
 s.spacing.item_spacing=egui::vec2(10.,10.);
 s.spacing.button_padding=egui::vec2(13.,8.);
 for f in s.text_styles.values_mut(){f.size+=2.;}
 });
 let rows=db::list(&db)?;
 let sessions=db::sessions(&db)?;
 let tray=tray::create(ctx.clone()).ok();
 let hide=db.query_row("SELECT value FROM settings WHERE key='close_tray'",[],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"0".into())=="1";
 let hotkey=db.query_row("SELECT value FROM settings WHERE key='hotkey'",[],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Ctrl+Alt+B".into());
 let rx=win::keys(ctx.clone(),&hotkey);
 Ok(Self{hotkey:hotkey.clone(),active_key:hotkey,tray,hide,exit:false,background:std::env::args().any(|s|s=="--background"),dir,db,id,allowed,license,rows,sessions,key:String::new(),query:String::new(),page:0,draft:Spot::default(),editing:false,msg:String::new(),name:String::new(),focus:false,rx,tick:Instant::now(),delete:String::new()})
 }
 fn access(&mut self)->Result<()>{
 self.allowed=false;
 (self.allowed,self.license)=auth::check(&self.dir,&self.id,None)?;
 ensure!(self.allowed,"Лицензээ шалгана уу");
 Ok(())
 }
 fn reload(&mut self)->Result<()>{
 self.rows=db::list(&self.db)?;
 self.sessions=db::sessions(&self.db)?;
 self.delete.clear();Ok(())
 }
 fn new_spot(&mut self,title:String){
 if self.editing || !self.allowed{return}
 self.draft=Spot{title:title.chars().take(160).collect(),..Default::default()};
 self.editing=true;self.msg.clear();
 }
 fn editor(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.heading(if self.draft.id.is_empty(){tr("new")}else{tr("edit")});
 ui.label(tr("title"));ui.text_edit_singleline(&mut self.draft.title);
 ui.label(tr("target"));
 ui.horizontal(|ui|{
 ui.add_sized([ui.available_width()-160.,32.],egui::TextEdit::singleline(&mut self.draft.target));
 if ui.button("Файл").clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){self.draft.target=p.display().to_string();}}
 if ui.button("Хавтас").clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){self.draft.target=p.display().to_string();}}
 });
 ui.label(tr("project"));ui.text_edit_singleline(&mut self.draft.project);
 ui.label(tr("position"));ui.text_edit_singleline(&mut self.draft.position);
 ui.label(tr("note"));
 ui.add(egui::TextEdit::multiline(&mut self.draft.note).desired_width(f32::INFINITY).desired_rows(4));
 if primary(ui,tr("save")) || ui.input(|i|i.modifiers.ctrl&&i.key_pressed(Key::Enter)){
 self.access()?;db::save(&self.db,&self.draft,false)?;self.editing=false;self.page=self.draft.done as usize*2;self.query.clear();self.reload()?;self.msg="Хадгаллаа".into();
 }
 if ui.button(tr("cancel")).clicked()||ui.input(|i|i.key_pressed(Key::Escape)){self.editing=false;self.msg.clear();}
 Ok(())
 }
 fn settings(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.horizontal_wrapped(|ui|{
 ui.label("Хэл / Language");
 for code in lang::languages(){
 if ui.small_button(code.to_uppercase()).clicked(){
 if self.db.execute("INSERT OR REPLACE INTO settings VALUES('language',?)",[code]).is_ok(){lang::set(code.clone());}
 }
 }
 });
 if self.tray.is_some() && ui.checkbox(&mut self.hide,tr("closeTray")).changed(){
 self.db.execute("INSERT OR REPLACE INTO settings VALUES('close_tray',?)",[if self.hide{"1"}else{"0"}])?;
 }
 ui.horizontal(|ui|->Result<()>{
 ui.label(tr("startup"));
 if ui.button("Асаах").clicked(){self.access()?;tray::startup(true)?;self.msg="Автоматаар асна".into();}
 if ui.button("Унтраах").clicked(){tray::startup(false)?;self.msg="Унтраалаа".into();}
 Ok(())
 }).inner?;
 ui.label(tr("shortcutLabel"));
 ui.text_edit_singleline(&mut self.hotkey);
 if ui.button(tr("save")).clicked(){
 self.access()?;ensure!(win::shortcut(&self.hotkey).is_some(),"Ctrl+Alt+B");
 self.db.execute("INSERT OR REPLACE INTO settings VALUES('hotkey',?)",[&self.hotkey])?;
 self.msg="Дахин нээхэд үйлчилнэ".into();
 }
 ui.heading(tr("license"));ui.label(&self.license);
 ui.horizontal(|ui|{ui.label(&self.id);if ui.button(tr("copyDevice")).clicked(){ui.ctx().copy_text(self.id.clone());}});
 ui.add(egui::TextEdit::singleline(&mut self.key).password(true).hint_text("BH1…"));
 if primary(ui,tr("activateLicense")){
 (self.allowed,self.license)=auth::check(&self.dir,&self.id,Some(&self.key))?;self.key.clear();self.msg="Лиценз идэвхжлээ".into();
 }
 ui.separator();ui.heading("Өгөгдөл");
 ui.label("Нөөц файлд тэмдэглэл, хаяг, цонхны нэр ил бичигдэнэ.");
 if ui.button(tr("export")).clicked(){
 if let Some(p)=rfd::FileDialog::new().set_file_name("BackHere.json").save_file(){
 db::export(&self.db,&p)?;self.msg="Нөөц хадгаллаа".into();}
 }
 if self.allowed && ui.button(tr("import")).clicked(){
 if let Some(p)=rfd::FileDialog::new().add_filter("JSON",&["json"]).pick_file(){
 self.access()?;db::import(&mut self.db,&p)?;self.reload()?;self.msg="Нөөцийг нэгтгэлээ".into();}
 }
 if ui.button(tr("openData")).clicked(){win::launch(&self.dir.display().to_string(),"")?;}
 Ok(())
 }
 fn spaces(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.heading(tr("sessions"));
 ui.label("Нээлттэй цонхны гарчиг болон байрлалыг хадгална. Хаасан программыг дахин нээхгүй.");
 ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Ажлын орчны нэр"));
 if self.allowed && primary(ui,tr("saveWorkspace")){
 self.access()?;
 let snap=win::snapshot(&self.name,&self.id)?;
 let tx=self.db.transaction()?;db::insert_session(&tx,&snap)?;tx.commit()?;
 self.name.clear();self.reload()?;
 }
 if self.allowed && ui.button(tr("importTabs")).clicked(){
 if let Some(path)=rfd::FileDialog::new().add_filter("JSON",&["json"]).pick_file(){
 self.access()?;
 let s=db::browser(&path)?;
 let tx=self.db.transaction()?;db::insert_session(&tx,&s)?;tx.commit()?;self.reload()?;
 }
 }
 for i in 0..self.sessions.len(){
 let s=&self.sessions[i];
 let id=s["id"].as_str().unwrap_or("").to_owned();
 let n=s["windows"].as_array().map_or(0,Vec::len);
 ui.separator();
 ui.label(format!("{}   ·   {} цонх",s["name"].as_str().unwrap_or(""),n));
 if !self.allowed {continue}
 let mut target=None;
 ui.push_id(i,|ui|ui.collapsing(tr("details"),|ui|{
 for w in s["windows"].as_array().into_iter().flatten(){
 ui.label(w["title"].as_str().unwrap_or(""));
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
 if let Some(t)=target{self.access()?;win::launch(&t,"")?;}
 if ui.button(tr("restoreWorkspace")).clicked(){
 self.access()?;let count=win::restore(&self.sessions[i],&self.id)?;
 self.msg=format!("{count} / {n} цонх танигдлаа");
 }
 if ui.button(if self.delete==id{"Устгахыг батлах"}else{tr("delete")}).clicked(){
 self.access()?;
 if self.delete==id{self.db.execute("DELETE FROM sessions WHERE id=?",[id])?;self.reload()?;break}
 self.delete=id;
 }
 }
 Ok(())
 }
 fn home(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.heading([tr("active"),tr("pinned"),tr("done")][self.page]);
 let response=ui.add_sized([ui.available_width(),36.],egui::TextEdit::singleline(&mut self.query).hint_text(tr("search")));
 if self.focus{response.request_focus();self.focus=false;}
 let q=self.query.to_lowercase();
 let mut count=0;
 for i in 0..self.rows.len(){
 let s=&self.rows[i];
 if (self.page==0 && s.done!=0)||(self.page==1 && s.pinned==0)||(self.page==2 && s.done==0){continue}
 if !q.is_empty() && ![&s.title,&s.note,&s.project,&s.target,&s.position].iter().any(|v|v.to_lowercase().contains(&q)){continue}
 count+=1;
 let mut act=0;
 egui::Frame::new().fill(CARD).corner_radius(12).inner_margin(16).show(ui,|ui|{
 ui.set_min_width(ui.available_width());
 if !s.project.is_empty(){ui.colored_label(MINT,&s.project);}
 ui.label(RichText::new(&s.title).size(20.).strong());
 ui.label(&s.note);
 ui.weak(format!("{}   {}",s.target,s.position));
 if self.allowed{ui.horizontal_wrapped(|ui|{
 if primary(ui,tr("resume")){act=1}
 if ui.button(tr("edit")).clicked(){act=2}
 if ui.button(if s.pinned==1{tr("unpin")}else{tr("pin")}).clicked(){act=3}
 if ui.button(if s.done==1{tr("restore")}else{tr("complete")}).clicked(){act=4}
 if s.done==1 && ui.button(if self.delete==s.id{"Устгахыг батлах"}else{tr("delete")}).clicked(){act=5}
 });}
 });
 if act==0{continue}
 let mut s=s.clone();self.access()?;
 match act{
 1=>win::launch(&s.target,&s.position)?,
 2=>{self.draft=s;self.editing=true;},
 3|4=>{if act==3{s.pinned^=1}else{s.done^=1}db::save(&self.db,&s,false)?;self.reload()?;}
 _=>{if self.delete==s.id{self.db.execute("DELETE FROM spots WHERE id=? AND done=1",[s.id])?;self.reload()?;}else{self.delete=s.id;}}
 }
 break
 }
 if count==0{ui.add_space(48.);ui.heading(if q.is_empty(){tr("empty")}else{tr("noResults")});ui.label("Ctrl + N дарж дараагийн алхмаа тэмдэглээрэй.");}
 Ok(())
 }
}
fn primary(ui:&mut egui::Ui,text:&str)->bool{ui.add(egui::Button::new(RichText::new(text).color(INK).strong()).fill(MINT)).clicked()}
impl eframe::App for App{
 fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
 if self.tray.is_some(){
 if self.background{self.background=false;ctx.send_viewport_cmd(ViewportCommand::Visible(false));}
 if !self.exit && self.hide && ctx.input(|i|i.viewport().close_requested()){
 ctx.send_viewport_cmd(ViewportCommand::CancelClose);ctx.send_viewport_cmd(ViewportCommand::Visible(false));
 }
 if let Some(action)=ctx.data_mut(|d|d.remove_temp::<String>(egui::Id::new("tray-event"))){
 if action=="exit"{self.exit=true;ctx.send_viewport_cmd(ViewportCommand::Close);}
 else{ctx.send_viewport_cmd(ViewportCommand::Visible(true));ctx.send_viewport_cmd(ViewportCommand::Minimized(false));ctx.send_viewport_cmd(ViewportCommand::Focus);
 if action=="new"{self.new_spot(String::new());}}
 }
 }
 ctx.request_repaint_after(Duration::from_secs(60));
 if self.tick.elapsed().as_secs()>=60{self.tick=Instant::now();if let Err(e)=self.access(){self.msg=e.to_string();}}
 while let Ok(event)=self.rx.try_recv(){
 if let Some((title,target,pos))=event{
 ctx.send_viewport_cmd(ViewportCommand::Visible(true));ctx.send_viewport_cmd(ViewportCommand::Minimized(false));ctx.send_viewport_cmd(ViewportCommand::Focus);if !self.editing && self.allowed{self.new_spot(title);self.draft.target=target;self.draft.position=pos;}
 }else{self.msg=tr("hotkeyConflict").into();}
 }
 if ctx.input(|i|i.modifiers.ctrl&&i.key_pressed(Key::N)){self.new_spot(String::new());}
 if ctx.input(|i|i.modifiers.ctrl&&i.key_pressed(Key::F)) && !self.editing{self.page=0;self.focus=true;}
 egui::SidePanel::left("nav").exact_width(218.).resizable(false).show(ctx,|ui|{
 ui.add_space(24.);ui.label(RichText::new("  BackHere").color(MINT).size(29.).strong());
 ui.add_space(16.);
 if self.allowed && primary(ui,tr("new")){self.new_spot(String::new());}
 ui.add_space(12.);
 ui.add_enabled_ui(!self.editing,|ui|{
 for(i,label)in [tr("active"),tr("pinned"),tr("done"),tr("sessions"),tr("settings")].iter().enumerate(){
 if ui.selectable_label(self.page==i,*label).clicked(){self.page=i;self.msg.clear();self.query.clear();self.delete.clear();}
 }
 });
 ui.separator();ui.weak(&self.active_key);ui.colored_label(MINT,&self.license);ui.weak("0.7.0  /  Rust");
 });
 egui::CentralPanel::default().show(ctx,|ui|{
 ui.add_space(18.);
 if !self.msg.is_empty(){ui.colored_label(Color32::LIGHT_YELLOW,&self.msg);}
 let result=egui::ScrollArea::vertical().id_salt((self.page,self.editing)).show(ui,|ui|{
 ui.spacing_mut().text_edit_width=ui.available_width();
 if self.editing{self.editor(ui)}else{match self.page{3=>self.spaces(ui),4=>self.settings(ui),_=>self.home(ui)}}
 }).inner;
 if let Err(e)=result{self.msg=e.to_string();ctx.request_repaint();}
 });
 }
}
fn main(){
 if !win::single(){rfd::MessageDialog::new().set_description("BackHere нээлттэй байна. Өмнөх хувилбарыг хаана уу.").show();return}
 let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1080.,740.]).with_min_inner_size([800.,540.]),..Default::default()};
 if let Err(e)=eframe::run_native("BackHere",options,Box::new(|cc|Ok(Box::new(App::init(&cc.egui_ctx)?)))){
 rfd::MessageDialog::new().set_description(e.to_string()).show();
 }
}
