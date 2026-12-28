// Harmless short-lived native window for Windows CI; no external applications.
#![windows_subsystem = "windows"]

use std::{ffi::c_void, thread, time::{Duration,Instant}};
#[repr(C)] struct Msg {hwnd:isize,message:u32,wparam:usize,lparam:isize,time:u32,x:i32,y:i32,private:u32}

#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(
        ex_style: u32, class: *const u16, title: *const u16, style: u32,
        x: i32, y: i32, width: i32, height: i32, parent: isize, menu: isize,
        instance: isize, param: *mut c_void,
    ) -> isize;
    fn ShowWindow(hwnd: isize, command: i32) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn IsWindow(hwnd: isize) -> i32;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn PeekMessageW(msg:*mut Msg,hwnd:isize,min:u32,max:u32,remove:u32)->i32;
    fn TranslateMessage(msg:*const Msg)->i32;
    fn DispatchMessageW(msg:*const Msg)->isize;
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    let mode = args.get(1).and_then(|s|s.to_str()).unwrap_or("visible");
    let marker = args.get(2).map(std::path::PathBuf::from).unwrap_or_else(||std::env::current_exe().unwrap().with_extension("done"));
    assert!(matches!(mode, "visible" | "hidden" | "delayed" | "responsive" | "disabled" | "tool" | "adobe-proxy"));
    let class = wide("STATIC");
    let adobe_proxy=mode=="adobe-proxy";
    let title = wide(if adobe_proxy {"Adobe After Effects synthetic smoke fixture"} else {"LaunchBoost smoke fixture"});
    // Built-in STATIC class, top-level window, no initial WS_VISIBLE.
    let hwnd = unsafe {
        CreateWindowExW(if mode=="tool"{0x80}else{0}, class.as_ptr(), title.as_ptr(),
            0x00CF0000 | if mode=="disabled"{0x08000000}else{0},
            0, 0, if adobe_proxy {640}else{160}, if adobe_proxy {360}else{90}, 0, 0, 0, std::ptr::null_mut())
    };
    assert_ne!(hwnd, 0, "native fixture failed to create a window");
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    if mode != "hidden" {
        thread::sleep(Duration::from_millis(if mode == "delayed" { 1500 } else { 250 }));
        // SW_SHOWNOACTIVATE: don't steal foreground focus.
        unsafe { ShowWindow(hwnd, 4); }
        assert_ne!(unsafe { IsWindowVisible(hwnd) }, 0);
        let standby_fixture=std::env::current_exe().ok().and_then(|p|p.file_stem().map(|n|n=="standby-window"||n=="standby-secondary"||n=="standby-race")).unwrap_or(false);
        if matches!(mode,"responsive"|"disabled"|"tool")||adobe_proxy||standby_fixture{
            let until=Instant::now()+Duration::from_millis(if adobe_proxy{8000}else if standby_fixture{5000}else{1000});
            let mut msg:Msg=unsafe{std::mem::zeroed()};
            while Instant::now()<until && unsafe{IsWindow(hwnd)}!=0 {
                unsafe{while PeekMessageW(&mut msg,0,0,0,1)!=0{TranslateMessage(&msg);DispatchMessageW(&msg);}}
                thread::sleep(Duration::from_millis(5));
            }
        }else{thread::sleep(Duration::from_millis(if standby_fixture{5000}else{750}));}
    } else {
        thread::sleep(Duration::from_millis(300));
    }
    if unsafe{IsWindow(hwnd)}!=0{assert_ne!(unsafe { DestroyWindow(hwnd) }, 0);}
    if args.len()==1 {
        use std::io::Write;
        let mut file=std::fs::OpenOptions::new().create(true).append(true).open(marker).unwrap();
        writeln!(file,"done").unwrap();
    } else {
        std::fs::write(marker,b"done").unwrap();
    }
}
