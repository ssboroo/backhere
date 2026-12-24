//! Resume the same Windows processes. Never read or serialize process memory.
use super::*;
use serde_json::Value;
use std::sync::mpsc::{self,Receiver};
use windows_sys::Win32::{Foundation::*,UI::{WindowsAndMessaging::*,Input::KeyboardAndMouse::*},System::Threading::GetCurrentThreadId};
use std::ptr::null_mut;
pub struct Live{
 thread:u32,events:Receiver<u32>,windows:Vec<Value>,focus:usize,unavailable:Vec<u32>
}
impl Drop for Live{
 fn drop(&mut self){unsafe{PostThreadMessageW(self.thread,WM_QUIT,0,0);}}
}
impl Live{
 pub fn start(ctx:egui::Context)->Self{
 let(tx,events)=mpsc::channel();
 let(ready,rx)=mpsc::channel();
 std::thread::spawn(move||unsafe{
 let mut msg:MSG=std::mem::zeroed();
 PeekMessageW(&mut msg,null_mut(),0,0,PM_NOREMOVE);
 let mut inactive=Vec::new();
 for n in 8..=10{
 if RegisterHotKey(null_mut(),n,MOD_CONTROL|MOD_ALT|MOD_NOREPEAT,111+n as u32)==0{inactive.push(n as u32);}
 }
 let _=ready.send((GetCurrentThreadId(),inactive));
 while GetMessageW(&mut msg,null_mut(),0,0)>0{
 if msg.message==0x312{
 if tx.send(msg.wParam as u32).is_err(){break}
 ctx.request_repaint();
 }
 }
 for id in 8..=10{UnregisterHotKey(null_mut(),id);}
 });
 let(thread,unavailable)=rx.recv().unwrap_or((0,vec![8,9,10]));
 Self{thread,events,windows:vec![],focus:0,unavailable}
 }
 fn park(&mut self)->Result<String>{
 ensure!(self.windows.is_empty(),"Эхлээд Ctrl + Alt + F10 дарж өмнөх цонхнуудаа буцаана уу");
 self.focus=unsafe{GetForegroundWindow()} as usize;
 let list=win::current();
 for w in list{
 if w["show"]==2 || w["title"]=="Program Manager"{continue}
 if let Some(h)=win::same(&w){
 unsafe{
 if GetWindowLongW(h,GWL_STYLE) as u32 & WS_MINIMIZEBOX!=0 && ShowWindowAsync(h,SW_SHOWMINNOACTIVE)!=0{self.windows.push(w);}
 }
 }
 }
 ensure!(!self.windows.is_empty(),"Түр хураах цонх олдсонгүй");
 Ok(format!("{} цонх нээлттэй · Ctrl + Alt + F10 дарж буцна",self.windows.len()))
 }
 fn resume(&mut self)->Result<String>{
 let total=self.windows.len();
 ensure!(total>0,"Ctrl + Alt + F8 дарж эхлээд цонхоо түр хураана уу");
 let mut restored=0;
 let mut top=None;
 for w in self.windows.drain(..).rev(){
 if let Some(h)=win::same(&w){
 unsafe{
 if ShowWindowAsync(h,if w["show"]==3{SW_SHOWMAXIMIZED}else{SW_RESTORE})!=0{
 restored+=1;
 if h as usize==self.focus{top=Some(h);}
 }
 }
 }
 }
 if let Some(h)=top{unsafe{SetForegroundWindow(h);}}
 Ok(format!("{restored} / {total} цонх буцаалаа. Хаасан программыг шинээр нээгээгүй."))
 }
}
impl App{
 fn live_action(&mut self,n:u32)->Result<()>{
 if n!=10{self.access()?;}
 self.msg=match n{
 8=>self.live.park()?,
 10=>self.live.resume()?,
 9=>{
 ensure!(self.drafts.idle() && !self.ws.busy(),"Эхлээд нөөцлөлт дуусахыг хүлээнэ үү");
 let text:Vec<u16>="Windows одоогийн сессийг дискэнд хадгалж, компьютерийг унтраана. Дахин асаахад нээлттэй байсан программууд үргэлжилнэ. Энэ нь тусдаа нөөц биш. Үргэлжлүүлэх үү?".encode_utf16().chain(Some(0)).collect();
 let title:Vec<u16>="BackHere · Hibernate".encode_utf16().chain(Some(0)).collect();
 if unsafe{MessageBoxW(null_mut(),text.as_ptr(),title.as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION|MB_SETFOREGROUND)}!=IDYES{return Ok(())}
 recovery::daily(&self.db,&self.dir)?;
 win::hibernate()?;
 "Windows-д хүсэлт илгээлээ".into()
 },
 _=>return Ok(())
 };
 Ok(())
 }
 pub fn live_events(&mut self,ctx:&egui::Context){
 while let Ok(n)=self.live.events.try_recv(){
 if let Err(e)=self.live_action(n){
 self.msg=e.to_string();
 ctx.send_viewport_cmd(ViewportCommand::Visible(true));
 ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
 }
 }
 }
 pub fn live_panel(&mut self,ui:&mut egui::Ui)->Result<()>{
 ui.heading("Яг эндээс үргэлжлүүлэх");
 ui.label("Цонхыг түр хураахад программ, табууд ажилласан хэвээр байна. Түр хураасан цонхоо хааж болохгүй.");
 if self.live.windows.is_empty(){
 if self.allowed && primary(ui,"Түр хураах   Ctrl + Alt + F8"){self.live_action(8)?;}
 }else if primary(ui,&format!("{} цонх руу буцах   Ctrl + Alt + F10",self.live.windows.len())){self.live_action(10)?;}
 if self.allowed && ui.button("Сессээ хадгалаад унтраах   Ctrl + Alt + F9").clicked(){self.live_action(9)?;}
 for n in &self.live.unavailable{ui.colored_label(Color32::YELLOW,format!("Ctrl + Alt + F{n} ашиглагдаж байна. Дээрх товчийг ашиглана уу."));}
 ui.separator();
 Ok(())
 }
}
