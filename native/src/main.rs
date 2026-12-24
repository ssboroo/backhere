#![windows_subsystem="windows"]
mod auth;
fn now()->f64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64()}
mod db;
mod live;
mod drafts;
mod recovery;
mod workspace;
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
 live:live::Live,drafts:drafts::Drafts,
 ws:workspace::Workspace,oldest:bool,
 hotkey:String,active_key:String,tray:Option<tray_icon::TrayIcon>,hide:bool,exit:bool,background:bool,
 dir:PathBuf,db:Connection,id:String,license:String,allowed:bool,key:String,
 rows:Vec<Spot>,sessions:Vec<serde_json::Value>,page:usize,query:String,
 draft:Spot,editing:bool,msg:String,name:String,focus:bool,
 rx:win::Keys,theme:String,project:String,inspect:Option<Spot>,tick:Instant,delete:String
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
 win::listen(ctx.clone());
 let theme=db.query_row("SELECT value FROM settings WHERE key='theme'",[],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"dark".into()).to_lowercase();
 apply_theme(ctx,&theme);
 let rx=win::keys(ctx.clone(),&hotkey);
 Ok(Self{live:live::Live::start(ctx.clone()),drafts:drafts::Drafts::init(&db),project:String::new(),inspect:None,theme,ws:workspace::Workspace::init(&db),oldest:false,hotkey:hotkey.clone(),active_key:hotkey,tray,hide,exit:false,background:std::env::args().any(|s|s=="--background"),dir,db,id,allowed,license,rows,sessions,key:String::new(),query:String::new(),page:0,draft:Spot::default(),editing:false,msg:String::new(),name:String::new(),focus:false,rx,tick:Instant::now(),delete:String::new()})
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
 self.delete.clear();self.inspect=None;Ok(())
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
 self.access()?;db::save(&self.db,&self.draft,false)?;self.editing=false;self.page=self.draft.done as usize*2;self.project.clear();self.query.clear();self.reload()?;self.msg="Хадгаллаа".into();
 }
 if ui.button(tr("cancel")).clicked()||ui.input(|i|i.key_pressed(Key::Escape)){self.editing=false;self.msg.clear();}
 Ok(())
 }
 fn resume_page(&mut self,ui:&mut egui::Ui)->Result<()>{
 self.live_panel(ui)?;self.draft_controls(ui)
 }
 fn settings(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.label(tr("appearance"));
 ui.horizontal(|ui|->Result<()>{
 for mode in ["dark","light","system"]{
 if ui.selectable_label(self.theme==mode,tr(mode)).clicked(){
 self.db.execute("INSERT OR REPLACE INTO settings VALUES('theme',?)",[mode])?;
 self.theme=mode.into();apply_theme(ui.ctx(),mode);
 }
 }
 Ok(())
 }).inner?;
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
 if self.rx.thread==0 || win::shortcut(&self.hotkey)!=win::shortcut(&self.active_key){
 let pending=win::keys(ui.ctx().clone(),&self.hotkey);
 ensure!(pending.thread!=0,"{}",tr("hotkeyConflict"));
 self.db.execute("INSERT OR REPLACE INTO settings VALUES('hotkey',?)",[&self.hotkey])?;
 self.active_key=self.hotkey.clone();self.rx=pending;
 }
 self.msg=tr("saved").into();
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
 self.backup_controls(ui)?;
 if ui.button(tr("openData")).clicked(){win::launch(&self.dir.display().to_string(),"")?;}
 Ok(())
 }
 fn home(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.heading([tr("active"),tr("pinned"),tr("done")][self.page]);
 let response=ui.add_sized([ui.available_width(),36.],egui::TextEdit::singleline(&mut self.query).hint_text(tr("search")));
 if self.focus{response.request_focus();self.focus=false;}
 let q=self.query.to_lowercase();
 let projects:std::collections::BTreeSet<_>=self.rows.iter().map(|s|s.project.clone()).filter(|s|!s.is_empty()).collect();
 egui::ComboBox::from_id_salt("project").selected_text(if self.project.is_empty(){tr("projects")}else{&self.project}).show_ui(ui,|ui|{
 ui.selectable_value(&mut self.project,String::new(),tr("projects"));
 for p in projects{ui.selectable_value(&mut self.project,p.clone(),p);}
 });
 if ui.button(if self.oldest{tr("oldest")}else{tr("newest")}).clicked(){self.oldest=!self.oldest;}
 let mut count=0;
 for j in 0..self.rows.len(){
 let i=if self.oldest{self.rows.len()-1-j}else{j};
 let s=&self.rows[i];
 if !self.project.is_empty()&&s.project!=self.project{continue}
 if (self.page==0 && s.done!=0)||(self.page==1 && s.pinned==0)||(self.page==2 && s.done==0){continue}
 if !q.is_empty() && ![&s.title,&s.note,&s.project,&s.target,&s.position].iter().any(|v|v.to_lowercase().contains(&q)){continue}
 count+=1;
 let mut act=0;
 egui::Frame::new().fill(if ui.visuals().dark_mode{CARD}else{Color32::WHITE}).corner_radius(12).inner_margin(16).show(ui,|ui|{
 ui.set_min_width(ui.available_width());
 if !s.project.is_empty(){ui.colored_label(if ui.visuals().dark_mode{MINT}else{Color32::from_rgb(15,95,80)},&s.project);}
 if ui.add(egui::Label::new(RichText::new(&s.title).size(20.).strong()).sense(egui::Sense::click())).double_clicked() && self.allowed{act=1;}
 ui.label(&s.note);
 if ui.button(tr("details")).clicked(){self.inspect=Some(s.clone());}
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
 self.live_events(ctx);self.draft_tick(ctx);
 if let Err(e)=self.poll(ctx){self.msg=e.to_string();}
 ctx.request_repaint_after(Duration::from_secs(60));
 if self.tick.elapsed().as_secs()>=60{self.tick=Instant::now();if let Err(e)=recovery::daily(&self.db,&self.dir){recovery::report(&self.dir,"backup");self.msg=e.to_string();}if let Err(e)=self.access(){self.msg=e.to_string();}}
 while let Ok(event)=self.rx.rx.try_recv(){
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
 for(i,label)in [tr("active"),tr("pinned"),tr("done"),tr("sessions"),tr("settings"),"Сэргээх"].iter().enumerate(){
 if ui.selectable_label(self.page==i,*label).clicked(){self.project.clear();self.inspect=None;self.page=i;self.msg.clear();self.query.clear();self.delete.clear();}
 }
 });
 ui.separator();if ui.button("Сессээ хадгалах").clicked(){self.page=5;}ui.weak(&self.active_key);ui.colored_label(MINT,&self.license);ui.weak("0.9.0  /  Rust");
 });
 if let Some(s)=self.inspect.clone(){
 let mut open=true;
 let details=|ui:&mut egui::Ui|{
 ui.heading(&s.title);ui.label(&s.project);ui.separator();ui.strong(tr("nextStep"));ui.label(&s.note);ui.label(&s.target);ui.label(&s.position);
 if ui.button("Хаяг хуулах").clicked(){ui.ctx().copy_text(s.target.clone());}
 };
 if ctx.screen_rect().width()>1100.{
 egui::SidePanel::right("inspect").default_width(300.).show(ctx,|ui|{if ui.button("×").clicked(){open=false;}details(ui);});
 }else{egui::Window::new(tr("details")).open(&mut open).show(ctx,details);}
 if !open{self.inspect=None;}
 }
 egui::CentralPanel::default().show(ctx,|ui|{
 ui.add_space(18.);
 if !self.msg.is_empty(){ui.colored_label(Color32::LIGHT_YELLOW,&self.msg);}
 let result=egui::ScrollArea::vertical().id_salt((self.page,self.editing)).show(ui,|ui|{
 ui.spacing_mut().text_edit_width=ui.available_width();
 if self.editing{self.editor(ui)}else{match self.page{3=>self.spaces(ui),4=>self.settings(ui),5=>self.resume_page(ui),_=>self.home(ui)}}
 }).inner;
 if let Err(e)=result{recovery::report(&self.dir,"operation");self.msg=e.to_string();ctx.request_repaint();}
 });
 }
}
fn main(){
 if !win::single(){return}
 let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1080.,740.]).with_min_inner_size([800.,540.]),..Default::default()};
 if let Err(e)=eframe::run_native("BackHere",options,Box::new(|cc|Ok(Box::new(App::init(&cc.egui_ctx)?)))){
 rfd::MessageDialog::new().set_description(e.to_string()).show();
 }
}

impl Drop for App{
 fn drop(&mut self){if recovery::daily(&self.db,&self.dir).is_err(){recovery::report(&self.dir,"exit backup");}}
}
fn apply_theme(ctx:&egui::Context,mode:&str){
 ctx.set_theme(match mode{"light"=>egui::ThemePreference::Light,"system"=>egui::ThemePreference::System,_=>egui::ThemePreference::Dark});
}
