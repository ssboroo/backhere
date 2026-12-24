use anyhow::{ensure,Result};
use windows_sys::Win32::{Foundation::*,System::Threading::*,UI::{Shell::ShellExecuteW,WindowsAndMessaging::*,Input::KeyboardAndMouse::*}};
use std::{ptr::{null,null_mut},path::Path,sync::mpsc::Receiver};
use serde_json::{Value,json};
use uuid::Uuid;
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
pub fn single()->bool{unsafe{
 let lock=CreateMutexW(null(),0,wide(r"Local\BackHere.Desktop.v1").as_ptr());
 if lock.is_null(){return false}
 if GetLastError()==ERROR_ALREADY_EXISTS{
 let signal=OpenEventW(EVENT_MODIFY_STATE,0,wide(r"Local\BackHere.Show.v1").as_ptr());
 if !signal.is_null(){SetEvent(signal);CloseHandle(signal);}
 return false
 }
 true
}}
pub fn launch(target:&str,pos:&str)->Result<()>{
 ensure!(crate::db::valid(target),"Хаяг буруу байна");
 let mut t=target.to_owned();
 if target.starts_with("http"){
 if !pos.is_empty() && pos.bytes().all(|c|c.is_ascii_digit()){t=format!("{}#page={pos}",target.split('#').next().unwrap());}
 }else{
 let p=Path::new(target);
 ensure!(p.is_dir() || (p.is_file() && allowed(p)),"Файл олдсонгүй эсвэл зөвшөөрөгдөөгүй төрөл");
 }
 unsafe{ensure!(ShellExecuteW(null_mut(),wide("open").as_ptr(),wide(&t).as_ptr(),null(),null(),SW_SHOWNORMAL) as isize>32,"Нээх боломжгүй");}
 Ok(())
}
fn allowed(p:&Path)->bool{
 matches!(p.extension().and_then(|e|e.to_str()).unwrap_or("").to_lowercase().as_str(),
 "txt"|"md"|"pdf"|"doc"|"docx"|"xls"|"xlsx"|"ppt"|"pptx"|"odt"|"csv"|"jpg"|"jpeg"|"png"|"webp"|"mp4"|"mp3"|"wav"|"rtf")
}
unsafe fn title(h:HWND)->String{
 let mut s=[0u16;513];let n=GetWindowTextW(h,s.as_mut_ptr(),513);
 String::from_utf16_lossy(&s[..n as usize])
}
pub fn shortcut(value:&str)->Option<(u32,u32)>{
 let mut keys:Vec<_>=value.split('+').map(|k|k.trim().to_ascii_uppercase()).collect();
 let last=keys.pop()?;
 if last.len()!=1 || !last.as_bytes()[0].is_ascii_alphanumeric() || keys.is_empty(){return None}
 let mut mask=MOD_NOREPEAT;
 for k in keys{mask|=match k.as_str(){"ALT"=>MOD_ALT,"CTRL"=>MOD_CONTROL,"SHIFT"=>MOD_SHIFT,_=>return None};}
 Some((mask,last.as_bytes()[0] as u32))
}
pub struct Keys{pub rx:Receiver<Option<(String,String,String)>>,pub thread:u32}
impl Drop for Keys{fn drop(&mut self){if self.thread!=0{unsafe{PostThreadMessageW(self.thread,WM_QUIT,0,0);}}}}
pub fn listen(ctx:eframe::egui::Context){
 std::thread::spawn(move||unsafe{
 let h=CreateEventW(null(),0,0,wide(r"Local\BackHere.Show.v1").as_ptr());
 if h.is_null(){return}
 while WaitForSingleObject(h,INFINITE)==WAIT_OBJECT_0{
 ctx.data_mut(|d|d.insert_temp(eframe::egui::Id::new("tray-event"),String::from("show")));
 ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Visible(true));
 ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(false));
 ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
 ctx.request_repaint();
 }
 CloseHandle(h);
 });
}
pub fn keys(ctx:eframe::egui::Context,hotkey:&str)->Keys{
 let(ready,started)=std::sync::mpsc::channel();
 let (mask,vk)=shortcut(hotkey).unwrap_or((MOD_ALT|MOD_CONTROL|MOD_NOREPEAT,66));
 let(tx,rx)=std::sync::mpsc::channel();
 std::thread::spawn(move||unsafe{
 if RegisterHotKey(null_mut(),1,mask,vk)==0{let _=ready.send(0);let _=tx.send(None);ctx.request_repaint();return}
 let mut m:MSG=std::mem::zeroed();
 PeekMessageW(&mut m,null_mut(),0,0,PM_NOREMOVE);
 let _=ready.send(GetCurrentThreadId());
 while GetMessageW(&mut m,null_mut(),0,0)>0{
 if m.message==0x312 {let h=GetForegroundWindow();let text=title(h);let (target,pos)=capture(h).unwrap_or_default();if tx.send(Some((text,target,pos))).is_err(){break}ctx.request_repaint();}
 }
 UnregisterHotKey(null_mut(),1);
 });
 Keys{rx,thread:started.recv().unwrap_or(0)}
}
unsafe fn identity(h:HWND)->Option<(u32,u64)>{
 let mut pid=0;GetWindowThreadProcessId(h,&mut pid);
 if pid==0 || pid==GetCurrentProcessId(){return None}
 let p=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,pid);
 if p.is_null(){return None}
 let mut start:FILETIME=std::mem::zeroed();
 let(mut exit,mut kernel,mut user)=(start,start,start);
 let ok=GetProcessTimes(p,&mut start,&mut exit,&mut kernel,&mut user);
 CloseHandle(p);
 (ok!=0).then_some((pid,((start.dwHighDateTime as u64)<<32)|start.dwLowDateTime as u64))
}
unsafe extern "system" fn visit(h:HWND,l:LPARAM)->BOOL{
 let items=&mut *(l as *mut Vec<Value>);
 if items.len()>=256{return 0}
 if IsWindowVisible(h)==0 || GetWindow(h,GW_OWNER)!=null_mut(){return 1}
 let Some((pid,started))=identity(h) else{return 1};
 let text=title(h);
 if text.trim().is_empty() || text=="Program Manager"{return 1}
 let mut r:RECT=std::mem::zeroed();
 if GetWindowRect(h,&mut r)==0 || r.right<=r.left || r.bottom<=r.top{return 1}
 let show=if IsIconic(h)!=0{2}else if IsZoomed(h)!=0{3}else{1};
 let exe=image_path(pid);
 let app=Path::new(&exe).file_name().unwrap_or_default().to_string_lossy().to_lowercase();
 if app.chars().count()>160{return 1}
 items.push(json!({"id":Uuid::new_v4().to_string(),"title":text,"exe":exe,"app":app,"target":"","position":"","kind":"app","show":show,"rect":[r.left,r.top,r.right,r.bottom],"hwnd":h as usize,"pid":pid,"started":started,"unsaved":false,"tabs":[]}));
 1
}
pub fn snapshot(name:&str,device:&str)->Result<Value>{
 let mut windows:Vec<Value>=vec![];
 unsafe{EnumWindows(Some(visit),&mut windows as *mut _ as isize);}
 ensure!(!windows.is_empty(),"Хадгалах цонх олдсонгүй");
 ensure!(!name.trim().is_empty() && name.chars().count()<=160,"Нэр оруулна уу");
 let warnings=if enrich(&mut windows).is_err(){vec!["Зарим цонхны хаягийг уншиж чадсангүй"]}else{vec![]};
 let s=json!({"version":1,"id":Uuid::new_v4().to_string(),"name":name,"machine":device,"created":crate::now(),"note":"","warnings":warnings,"windows":windows});
 validate(&s)?;Ok(s)
}
pub fn validate(s:&Value)->Result<()>{
 ensure!(s["windows"].as_array().is_some_and(|v|v.len()<=256));
 let mut ids=std::collections::HashSet::new();
 for w in s["windows"].as_array().ok_or(anyhow::anyhow!("windows"))?{
 for(k,n)in[("id",100),("title",512),("app",160),("target",4096),("position",160),("exe",32760)]{ensure!(w[k].as_str().is_some_and(|v|v.chars().count()<=n && !v.contains('\0')));}
 ensure!(w["id"]!="" && ids.insert(w["id"].as_str().unwrap()));
 ensure!(matches!(w["kind"].as_str(),Some("app"|"folder"|"document"|"browser")) && w["unsaved"].is_boolean());
 ensure!(matches!(w["show"].as_i64(),Some(1..=3)));
 let r:Vec<i32>=serde_json::from_value(w["rect"].clone())?;
 ensure!(r.len()==4 && r.iter().all(|n|(-100000..=100000).contains(n)) && (1..=32768).contains(&(r[2]-r[0])) && (1..=32768).contains(&(r[3]-r[1])));
 if let Some(t)=w.get("tabs"){
 let tabs=t.as_array().ok_or(anyhow::anyhow!("tabs"))?;
 ensure!(tabs.len()<=200);
 for tab in tabs{
 ensure!(tab["url"].as_str().is_some_and(|u|u.starts_with("http")&&crate::db::valid(u)));
 }
 }
 }
 Ok(())
}
pub fn restore(s:&Value,id:&str)->Result<usize>{
 validate(s)?;
 ensure!(s["machine"]==id,"Энэ компьютер дээр хадгалсан байрлал сонгоно уу");
 let mut count=0;
 for w in s["windows"].as_array().unwrap(){
 let h=w["hwnd"].as_u64().unwrap_or(0) as HWND;
 if h.is_null(){continue}
 unsafe{
 let Some((pid,time))=identity(h) else{continue};
 if w["pid"]!=pid || w["started"]!=time || w["title"]!=title(h){continue}
 let r:Vec<i32>=serde_json::from_value(w["rect"].clone())?;
 if w["show"]==1 {
 use windows_sys::Win32::Graphics::Gdi::*;
 let rect=RECT{left:r[0],top:r[1],right:r[2],bottom:r[3]};
 let monitor=MonitorFromRect(&rect,MONITOR_DEFAULTTONEAREST);
 let mut info:MONITORINFO=std::mem::zeroed();
 info.cbSize=std::mem::size_of::<MONITORINFO>() as u32;
 if GetMonitorInfoW(monitor,&mut info)==0{continue}
 let a=info.rcWork;
 let(left,top,width,height)=(a.left,a.top,a.right-a.left,a.bottom-a.top);
 let (x,y)=((r[2]-r[0]).min(width),(r[3]-r[1]).min(height));
 ShowWindowAsync(h,SW_RESTORE);
 if SetWindowPos(h,null_mut(),r[0].clamp(left,left+width-x),r[1].clamp(top,top+height-y),x,y,SWP_NOACTIVATE|SWP_NOZORDER|SWP_ASYNCWINDOWPOS)==0{continue}
 }else{ShowWindowAsync(h,if w["show"]==2{SW_SHOWMINNOACTIVE}else{SW_SHOWMAXIMIZED});}
 count+=1;
 }
 }
 Ok(count)
}
#[test]fn safe(){assert!(!allowed(Path::new("invoice.PDF.exe")));assert!(!crate::db::valid("javascript:alert(1)"));assert!(allowed(Path::new("A.PDF")));}

unsafe fn capture(h:HWND)->Option<(String,String)>{
 use std::{process::{Command,Stdio},os::windows::process::CommandExt,time::{Duration,Instant}};
 let (pid,time)=identity(h)?;
 let script=include_str!("capture.ps1").replace("PROCESS_ID",&pid.to_string()).replace("WINDOW_ID",&(h as usize).to_string());
 let exe=std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
 let mut child=Command::new(exe).args(["-NoLogo","-NoProfile","-NonInteractive","-Command",&script])
 .creation_flags(0x08000000).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
 let start=Instant::now();
 while child.try_wait().ok()?.is_none(){
 if start.elapsed()>Duration::from_secs(4){let _=child.kill();let _=child.wait();return None}
 std::thread::sleep(Duration::from_millis(40));
 }
 if identity(h)?!=(pid,time){return None}
 let data:Value=serde_json::from_slice(&child.wait_with_output().ok()?.stdout).ok()?;
 let target=data["target"].as_str()?;
 if !crate::db::valid(target){return None}
 Some((target.into(),data["position"].as_str().unwrap_or("").into()))
}

unsafe fn image_path(pid:u32)->String{
 let h=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,pid);
 if h.is_null(){return String::new()}
 let mut v=vec![0u16;32760];let mut n=v.len() as u32;
 let ok=QueryFullProcessImageNameW(h,0,v.as_mut_ptr(),&mut n);
 CloseHandle(h);
 if ok==0{String::new()}else{String::from_utf16_lossy(&v[..n as usize])}
}
fn system()->Result<std::path::PathBuf>{
 Ok(std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(anyhow::anyhow!("SystemRoot"))?).join("System32"))
}
fn enrich(windows:&mut [Value])->Result<()>{
 use std::{process::{Command,Stdio},os::windows::process::CommandExt,time::{Instant,Duration},io::{Read,Write}};
 let mut child=Command::new(system()?.join(r"WindowsPowerShell\v1.0\powershell.exe"))
 .args(["-NoLogo","-NoProfile","-NonInteractive","-Command",include_str!("details.ps1")])
 .creation_flags(0x08000000).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
 let data:Vec<_>=windows.iter().map(|w|json!({"hwnd":w["hwnd"],"app":w["app"]})).collect();
 let mut input=child.stdin.take().unwrap();
 std::thread::spawn(move||{let _=input.write_all(json!(data).to_string().as_bytes());});
 let output=child.stdout.take().unwrap();
 let reader=std::thread::spawn(move||{let mut buf=Vec::new();let _=output.take(4000000).read_to_end(&mut buf);buf});
 let start=Instant::now();
 while child.try_wait()?.is_none(){
 if start.elapsed()>Duration::from_secs(12){let _=child.kill();let _=child.wait();anyhow::bail!("Timeout")}
 std::thread::sleep(Duration::from_millis(50));
 }
 let buf=reader.join().map_err(|_|anyhow::anyhow!("Read"))?;
 let details:Value=serde_json::from_slice(buf.strip_prefix(&[239,187,191]).unwrap_or(&buf))?;
 for w in windows{
 let d=&details[w["hwnd"].to_string()];
 if matches!(d["kind"].as_str(),Some("browser"|"document"|"folder")){
 w["kind"]=d["kind"].clone();w["unsaved"]=(d["unsaved"]==true).into();
 let t=d["target"].as_str().unwrap_or("");
 if crate::db::valid(t)&&t.chars().count()<=4096{w["target"]=t.into();}
 w["position"]=d["position"].as_str().unwrap_or("").chars().take(160).collect::<String>().into();
 }
 }
 Ok(())
}
pub fn hibernate()->Result<()>{
 use std::os::windows::process::CommandExt;
 ensure!(std::process::Command::new(system()?.join("shutdown.exe")).arg("/h").creation_flags(0x08000000).status()?.success(),"Windows ичээнд орох горимыг дэмжихгүй байна");
 Ok(())
}
fn approved_exe(exe:&str)->bool{
 let path=Path::new(exe);
 let file=path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
 let roots=["ProgramFiles","ProgramFiles(x86)","ProgramW6432","SystemRoot"];
 path.is_absolute() && file.ends_with(".exe") && !exe.to_lowercase().contains("\\windowsapps\\") &&
 !matches!(file.as_str(),"cmd.exe"|"powershell.exe"|"pwsh.exe"|"rundll32.exe"|"mshta.exe"|"wscript.exe"|"cscript.exe"|"regsvr32.exe"|"msiexec.exe"|"applicationframehost.exe"|"shutdown.exe"|"explorer.exe"|"backhere.exe") &&
 path.canonicalize().is_ok_and(|p|roots.iter().filter_map(std::env::var_os).filter_map(|d|Path::new(&d).canonicalize().ok()).any(|dir|p.starts_with(dir)))
}
pub fn reopen(w:&Value,local:bool,stop:&std::sync::atomic::AtomicBool)->Result<String>{
 let tabs=w["tabs"].as_array().filter(|v|!v.is_empty());
 let target=w["target"].as_str().unwrap_or("");
 if let Some(tabs)=tabs{
 let mut n=0;
 for tab in tabs{
 if stop.load(std::sync::atomic::Ordering::Relaxed){break}
 let url=tab["url"].as_str().unwrap_or("");
 if url.starts_with("http") && launch(url,"").is_ok(){n+=1}
 std::thread::sleep(std::time::Duration::from_millis(100));
 }
 return Ok(format!("{} / {} таб",n,tabs.len()))
 }
 if !target.is_empty(){launch(target,w["position"].as_str().unwrap_or(""))?;return Ok("Хаягийг нээлээ".into())}
 let exe=w["exe"].as_str().unwrap_or("");
 ensure!(local && approved_exe(exe),"Гараар нээнэ үү");
 std::process::Command::new(exe).spawn()?;
 Ok("Программыг нээлээ".into())
}

pub fn current()->Vec<Value>{
 let mut items:Vec<Value>=vec![];
 unsafe{EnumWindows(Some(visit),&mut items as *mut _ as isize);}
 items
}

pub fn same(w:&Value)->Option<HWND>{
 let h=w["hwnd"].as_u64()? as HWND;
 if h.is_null(){return None}
 let (pid,started)=unsafe{identity(h)}?;
 (w["pid"]==pid && w["started"]==started).then_some(h)
}

#[cfg(test)]
mod session_test{
 use super::*;
 #[test]
 #[ignore]
 fn child_edit(){
 unsafe{
 let title=std::env::var("BH_TEST_TITLE").unwrap();
 let h=CreateWindowExW(0,wide("EDIT").as_ptr(),wide(&title).as_ptr(),WS_OVERLAPPEDWINDOW|WS_VISIBLE,10,10,400,220,null_mut(),null_mut(),null_mut(),null());
 assert!(!h.is_null());
 let mut msg:MSG=std::mem::zeroed();
 while GetMessageW(&mut msg,null_mut(),0,0)>0{TranslateMessage(&msg);DispatchMessageW(&msg);}
 }
 }
 #[test]
 fn preserve_live_editor(){
 let label=Uuid::new_v4().to_string();
 let mut child=std::process::Command::new(std::env::current_exe().unwrap()).env("BH_TEST_TITLE",&label).args(["--ignored","--exact","win::session_test::child_edit"]).spawn().unwrap();
 let found=(0..80).find_map(|_|{
 std::thread::sleep(std::time::Duration::from_millis(100));
 current().into_iter().find(|w|w["pid"]==child.id() && w["title"]==label)
 });
 let present=found.as_ref().and_then(same);
 let mut ok=false;
 if let Some(h)=present{unsafe{
 ShowWindowAsync(h,SW_SHOWMINNOACTIVE);
 let mini=(0..100).any(|_|{std::thread::sleep(std::time::Duration::from_millis(50));IsIconic(h)!=0});
 ShowWindowAsync(h,SW_RESTORE);
 let normal=(0..100).any(|_|{std::thread::sleep(std::time::Duration::from_millis(50));IsIconic(h)==0});
 eprintln!("minimized={mini} restored={normal} text={} identity={}",title(h)==label,found.as_ref().and_then(same).is_some());
 ok=mini && normal && title(h)==label && found.as_ref().and_then(same).is_some();
 }}
 let _=child.kill();let _=child.wait();
 assert!(ok);
 assert!(found.as_ref().and_then(same).is_none());
 }
}
