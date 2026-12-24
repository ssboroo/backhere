use tray_icon::{Icon,TrayIcon,TrayIconBuilder,menu::{Menu,MenuEvent,MenuItem}};
use anyhow::Result;
pub fn create(ctx:eframe::egui::Context)->Result<TrayIcon>{
 let menu=Menu::new();
 for (id,key) in [("show","show"),("new","new"),("exit","exit")]{
 menu.append(&MenuItem::with_id(id,crate::tr(key),true,None))?;
 }
 let mut pixels=Vec::new();
 for y in 0..32{for x in 0..32{
 let arrow=(x>=5 && x<=15 && (y-16i32).abs()==15-x) || (x>=6 && x<27 && y>=15 && y<=17);
 pixels.extend_from_slice(if arrow{&[12u8,22,34,255]}else{&[94,230,193,255]});
 }}
 MenuEvent::set_event_handler(Some(move |event:MenuEvent|{
 ctx.data_mut(|d|d.insert_temp(eframe::egui::Id::new("tray-event"),event.id.0));
 ctx.request_repaint();
 }));
 Ok(TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("BackHere").with_icon(Icon::from_rgba(pixels,32,32)?).build()?)
}
pub fn startup(enabled:bool)->Result<()>{
 use winreg::{RegKey,enums::HKEY_CURRENT_USER};
 let(key,_)=RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
 if enabled{key.set_value("BackHere",&format!("\"{}\" --background",std::env::current_exe()?.display()))?;}
 else if key.get_raw_value("BackHere").is_ok(){key.delete_value("BackHere")?;}
 Ok(())
}
