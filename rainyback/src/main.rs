#![windows_subsystem = "windows"]
use std::{ptr::{null, null_mut}, cell::RefCell};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*},
    UI::{WindowsAndMessaging::*, Input::KeyboardAndMouse::*},
};

const LIMIT: usize = 100;
const MAX: usize = 65536;
#[derive(Default)]
struct History {
    items: Vec<(String, bool)>,
    query: String,
    selected: usize,
    paused: bool,
    only_stars: bool,
    status: String,
    own: u32,
}
fn link(s: &str) -> bool {
    s.starts_with("https://") || s.starts_with("http://")
}
impl History {
    fn add(&mut self, s: String) {
        if self.paused || s.trim().is_empty() || s.len() > MAX { return }
        let star = if let Some(i) = self.items.iter().position(|x| x.0 == s) {
            self.items.remove(i).1
        } else { false };
        if self.items.len() == LIMIT {
            if let Some(i) = self.items.iter().rposition(|x| !x.1) {
                self.items.remove(i);
            } else { return }
        }
        self.items.insert(0, (s, star));
        self.selected = 0;
        self.status.clear();
    }
    fn visible(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        self.items.iter().enumerate().filter(|(_, (s, star))|
            (!self.only_stars || *star) && (q.is_empty() || s.to_lowercase().contains(&q))
        ).map(|(i,_)| i).collect()
    }
    fn clamp_selection(&mut self) {
        self.selected = self.selected.min(self.visible().len().saturating_sub(1));
    }
}
thread_local! { static APP: RefCell<History> = RefCell::new(History::default()); }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

unsafe fn read_clip(h: HWND) -> Option<String> {
    if IsClipboardFormatAvailable(13)==0 || OpenClipboard(h)==0 { return None }
    let result = (|| {
        // Respect Windows clipboard history and monitoring exclusions.
        for name in ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory"] {
            let f = RegisterClipboardFormatW(wide(name).as_ptr());
            if f != 0 && IsClipboardFormatAvailable(f)!=0 { return None }
        }
        let mem = GetClipboardData(13);
        if mem.is_null() { return None }
        let n = GlobalSize(mem)/2;
        if n == 0 || n > MAX + 1 { return None }
        let p = GlobalLock(mem) as *const u16;
        if p.is_null() { return None }
        let data = std::slice::from_raw_parts(p, n);
        let value = data.iter().position(|&v| v==0).and_then(|i| String::from_utf16(&data[..i]).ok());
        GlobalUnlock(mem);
        value
    })();
    CloseClipboard();
    result
}
unsafe fn copy(h: HWND, s: &str) -> Option<u32> {
    let data = wide(s);
    let mem = GlobalAlloc(GMEM_MOVEABLE, data.len()*2);
    if mem.is_null() { return None }
    let p = GlobalLock(mem) as *mut u16;
    if p.is_null() { GlobalFree(mem); return None }
    p.copy_from_nonoverlapping(data.as_ptr(), data.len());
    GlobalUnlock(mem);
    if OpenClipboard(h)==0 { GlobalFree(mem); return None }
    let ok = EmptyClipboard()!=0 && !SetClipboardData(13,mem).is_null();
    let seq = GetClipboardSequenceNumber();
    CloseClipboard();
    if !ok { GlobalFree(mem); return None }
    Some(seq)
}

// GDI COLORREF uses BGR byte order.
const BG: u32 = 0x21140c;
const CARD: u32 = 0x35251a;
const ACTIVE: u32 = 0x493c19;
const MINT: u32 = 0xcde65c;
const FG: u32 = 0xfff8ed;
const DIM: u32 = 0xcab39b;
unsafe fn panel(d:HDC,x:i32,y:i32,w:i32,h:i32,color:u32) {
    let brush = CreateSolidBrush(color);
    let old = SelectObject(d,brush);
    let pen = SelectObject(d,GetStockObject(NULL_PEN));
    RoundRect(d,x,y,x+w,y+h,18,18);
    SelectObject(d,pen);
    SelectObject(d,old);
    DeleteObject(brush);
}
unsafe fn label(d:HDC,x:i32,y:i32,w:i32,size:i32,color:u32,s:&str) {
    let font = CreateFontW(-size,0,0,0,if size>=19 {700} else {500},0,0,0,1,0,0,5,0,wide("Segoe UI").as_ptr());
    let old = SelectObject(d,font);
    SetTextColor(d,color);
    let mut r = RECT{left:x,top:y,right:x+w,bottom:y+size+9};
    let mut t = wide(s);
    DrawTextW(d,t.as_mut_ptr(),-1,&mut r,DT_SINGLELINE|DT_END_ELLIPSIS|DT_NOPREFIX);
    SelectObject(d,old);
    DeleteObject(font);
}
unsafe fn paint(h:HWND,a:&History) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let screen = BeginPaint(h,&mut ps);
    let d = CreateCompatibleDC(screen);
    let bmp = CreateCompatibleBitmap(screen,480,610);
    let old = SelectObject(d,bmp);
    let b = CreateSolidBrush(BG);
    FillRect(d,&RECT{left:0,top:0,right:480,bottom:610},b);
    DeleteObject(b);
    SetBkMode(d,1);
    panel(d,22,19,40,40,MINT);
    label(d,34,24,28,22,BG,"R");
    label(d,74,21,185,26,FG,"Rainyback");
    panel(d,318,21,140,36,CARD);
    label(d,331,28,124,15,MINT,if a.paused {"▶  Үргэлжлүүлэх"} else {"Ⅱ  Түр зогсоох"});
    panel(d,22,77,436,46,CARD);
    label(d,38,88,392,17,if a.query.is_empty(){DIM}else{FG},
        if a.query.is_empty() {"Хайхын тулд шууд бичээрэй…"} else {&a.query});
    label(d,25,141,109,16,if !a.only_stars {MINT}else{DIM},&format!("Бүгд  {}",a.items.len()));
    label(d,135,141,155,16,if a.only_stars {MINT}else{DIM},"★  Онцолсон");
    label(d,372,142,87,15,DIM,"Цэвэрлэх");
    let ids = a.visible();
    if ids.is_empty() {
        label(d,48,302,400,20,FG,if a.items.is_empty() {"Хуулсан текст энд харагдана"} else {"Илэрц олдсонгүй"});
        label(d,48,340,400,15,DIM,"Ctrl + Alt + V   •   Цонхыг харуулах, нуух");
    }
    for (i,&id) in ids.iter().enumerate().skip(a.selected/5*5).take(5) {
        let y = 178+74*(i%5) as i32;
        let (s,star) = &a.items[id];
        panel(d,22,y,436,66,if a.selected==i {ACTIVE}else{CARD});
        label(d,38,y+7,300,13,MINT,if link(s) {"ХОЛБООС"} else {"ТЕКСТ"});
        let preview:String = s.chars().take(120).map(|c| if c.is_control(){' '}else{c}).collect();
        label(d,38,y+28,360,17,FG,&preview);
        label(d,414,y+17,34,22,if *star {MINT}else{DIM},if *star {"★"}else{"☆"});
    }
    label(d,24,552,438,15,MINT,if a.status.is_empty() {"↑ ↓  Сонгох      Enter  Хуулах      Del  Устгах"}else{&a.status});
    label(d,24,578,435,14,DIM,&format!("{} / {}     •     Esc  Нуух     •     Хаахад түүх арилна",if ids.is_empty(){0}else{a.selected+1},ids.len()));
    BitBlt(screen,0,0,480,610,d,0,0,SRCCOPY);
    SelectObject(d,old);
    DeleteObject(bmp);
    DeleteDC(d);
    EndPaint(h,&ps);
}

unsafe fn select_item(h: HWND, star: bool, remove: bool) {
    let value = APP.with_borrow_mut(|a| {
        let &i = a.visible().get(a.selected)?;
        if remove { a.items.remove(i); }
        else if star { a.items[i].1 = !a.items[i].1; }
        else { return Some(a.items[i].0.clone()) }
        a.clamp_selection();
        a.status.clear();
        None
    });
    if let Some(value) = value {
        let seq = copy(h,&value);
        APP.with_borrow_mut(|a| {
            a.status = if let Some(n) = seq {
                a.own=n;
                "Хууллаа   •   Ctrl + V дарж буулгана"
            } else {"Хуулж чадсангүй. Дахин оролдоно уу."}.into();
        });
    }
}
unsafe extern "system" fn window(h:HWND,m:u32,w:usize,l:isize)->isize {
    match m {
        WM_PAINT => { APP.with_borrow(|a| paint(h,a)); return 0 }
        WM_DESTROY => {
            RemoveClipboardFormatListener(h);
            UnregisterHotKey(h,1);
            PostQuitMessage(0);
            return 0
        }
        WM_CLIPBOARDUPDATE => {
            let seq = GetClipboardSequenceNumber();
            if APP.with_borrow(|a| !a.paused && a.own!=seq) {
                if let Some(s) = read_clip(h) { APP.with_borrow_mut(|a| a.add(s)); }
            }
        }
        0x0312 => {
            if IsWindowVisible(h)!=0 && GetForegroundWindow()==h { ShowWindow(h,SW_HIDE); }
            else { ShowWindow(h,SW_RESTORE); SetForegroundWindow(h); }
        }
        WM_KEYDOWN => match w {
            27 => {
                if APP.with_borrow(|a| a.query.is_empty()) {
                    if GetPropW(h,wide("hotkey").as_ptr()).is_null() { ShowWindow(h,SW_MINIMIZE); }
                    else { ShowWindow(h,SW_HIDE); }
                } else { APP.with_borrow_mut(|a| {a.query.clear(); a.selected=0;}); }
            }
            13 | 46 | 113 => select_item(h,w==113,w==46),
            8 => APP.with_borrow_mut(|a| { a.query.pop(); a.selected=0; a.status.clear(); }),
            38 | 40 => APP.with_borrow_mut(|a| {
                a.selected = if w==38 {a.selected.saturating_sub(1)} else {a.selected+1};
                a.clamp_selection();
            }),
            _ => return DefWindowProcW(h,m,w,l)
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(w as u32).filter(|c| !c.is_control()) {
                APP.with_borrow_mut(|a| {
                    if a.query.len()<128 { a.query.push(c); a.selected=0; a.status.clear(); }
                });
            }
        }
        WM_MOUSEWHEEL => APP.with_borrow_mut(|a| {
            a.selected=if (w>>16) as i16 > 0 {a.selected.saturating_sub(1)} else {a.selected+1};
            a.clamp_selection();
        }),
        WM_LBUTTONDOWN => {
            let x=l & 65535;
            let y=(l>>16)&65535;
            if (21..57).contains(&y) && (318..458).contains(&x) {
                APP.with_borrow_mut(|a| {a.paused=!a.paused; a.status.clear();});
            } else if (132..169).contains(&y) {
                if (22..280).contains(&x) {
                    APP.with_borrow_mut(|a| {a.only_stars=x>=130; a.selected=0; a.status.clear();});
                } else if x>=365 && MessageBoxW(h,wide("Онцолсон зүйлсийг оруулаад бүх түүхийг арилгах уу?").as_ptr(),wide("Rainyback").as_ptr(),MB_YESNO|MB_DEFBUTTON2)==IDYES {
                    APP.with_borrow_mut(|a| {a.items.clear(); a.query.clear(); a.selected=0; a.status.clear();});
                }
            } else if (178..548).contains(&y) && (22..458).contains(&x) && (y-178)%74<66 {
                if APP.with_borrow_mut(|a| {
                    let i=a.selected/5*5+(y as usize-178)/74;
                    if i>=a.visible().len(){return false}
                    a.selected=i;
                    true
                }) { select_item(h,x>=403,false); }
            }
        }
        _ => return DefWindowProcW(h,m,w,l)
    }
    InvalidateRect(h,null(),0);
    0
}
fn main() { unsafe {
    let class=wide("Rainyback.Native.1");
    let other=FindWindowW(class.as_ptr(),null());
    if !other.is_null() { ShowWindow(other,SW_RESTORE); SetForegroundWindow(other); return }
    let instance=GetModuleHandleW(null());
    let wc=WNDCLASSW {
        hInstance:instance, lpszClassName:class.as_ptr(), lpfnWndProc:Some(window),
        hCursor:LoadCursorW(null_mut(),IDC_ARROW), ..std::mem::zeroed()
    };
    let style=WS_CAPTION|WS_SYSMENU|WS_MINIMIZEBOX;
    let mut r=RECT{left:0,top:0,right:480,bottom:610};
    AdjustWindowRect(&mut r,style,0);
    if RegisterClassW(&wc)==0 {return}
    let h=CreateWindowExW(0,class.as_ptr(),wide("Rainyback").as_ptr(),style,
        CW_USEDEFAULT,CW_USEDEFAULT,r.right-r.left,r.bottom-r.top,
        null_mut(),null_mut(),instance,null());
    if h.is_null() {return}
    if AddClipboardFormatListener(h)==0 {
        MessageBoxW(h,wide("Хуулсан зүйлсийг бүртгэх боломжгүй байна.").as_ptr(),wide("Rainyback").as_ptr(),MB_OK);
        return
    }
    if RegisterHotKey(h,1,MOD_CONTROL|MOD_ALT|MOD_NOREPEAT,86)!=0 {
        SetPropW(h,wide("hotkey").as_ptr(),h);
    } else {
        MessageBoxW(h,wide("Ctrl + Alt + V завгүй байна. Цонхыг ажлын мөрөөс нээнэ үү.").as_ptr(),wide("Rainyback").as_ptr(),MB_OK);
    }
    ShowWindow(h,SW_SHOW);
    let mut msg:MSG=std::mem::zeroed();
    while GetMessageW(&mut msg,null_mut(),0,0)>0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mongolian_search_and_favorites() {
        let mut a=History::default();
        a.add("Өглөөний мэнд".into());
        a.items[0].1=true;
        a.add("https://example.org".into());
        a.query="ӨГЛӨӨ".into();
        assert_eq!(a.visible(),vec![1]);
        a.add("Өглөөний мэнд".into());
        assert!(a.items[0].1);
        assert_eq!(a.items.len(),2);
        a.query.clear();
        a.only_stars=true;
        assert_eq!(a.visible(),vec![0]);
    }
    #[test]
    fn bounds_and_pause() {
        let mut a=History::default();
        a.add(" ".into());
        a.add("x".repeat(MAX+1));
        assert!(a.items.is_empty());
        a.add("keep".into());
        a.items[0].1=true;
        for i in 0..150 { a.add(i.to_string()); }
        assert_eq!(a.items.len(),LIMIT);
        assert_eq!(a.items.last().unwrap().0,"keep");
        a.paused=true;
        a.add("secret".into());
        assert_eq!(a.items[0].0,"149");
    }
}
