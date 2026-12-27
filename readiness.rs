//! A responsive top-level window is a stronger proxy than mere visibility.
//! It is not proof of document readiness, first frame or a completed load.
use std::time::{Duration,Instant};

#[derive(Default)]
pub struct StableWindow { candidate:Option<(isize,Instant,Instant)> }
impl StableWindow{
    pub fn observe(&mut self,window:Option<isize>,now:Instant)->bool{
        match (self.candidate,window.filter(|h|*h!=0)){
            (Some((old,start,last)),Some(current)) if old==current &&
                now.checked_duration_since(last).is_some_and(|gap|gap<=Duration::from_millis(250))=>{
                    self.candidate=Some((current,start,now));
                    now.saturating_duration_since(start)>=Duration::from_millis(200)
                }
            (_,Some(current))=>{self.candidate=Some((current,now,now));false}
            (_,None)=>{self.candidate=None;false}
        }
    }
}

#[cfg(windows)]
pub fn responsive_candidate(pid:u32,budget:Duration)->Option<isize>{
    type Handle=isize;
    #[repr(C)] struct Rect {left:i32,top:i32,right:i32,bottom:i32}
    #[link(name="user32")]
    extern "system"{
        fn EnumWindows(callback:extern "system" fn(Handle,isize)->i32,param:isize)->i32;
        fn GetWindowThreadProcessId(hwnd:Handle,pid:*mut u32)->u32;
        fn IsWindowVisible(hwnd:Handle)->i32;
        fn IsIconic(hwnd:Handle)->i32;
        fn GetWindow(hwnd:Handle,command:u32)->Handle;
        fn GetWindowLongW(hwnd:Handle,index:i32)->i32;
        fn GetWindowTextLengthW(hwnd:Handle)->i32;
        fn GetWindowRect(hwnd:Handle,rect:*mut Rect)->i32;
        fn SendMessageTimeoutW(hwnd:Handle,msg:u32,wp:usize,lp:isize,flags:u32,timeout:u32,result:*mut usize)->isize;
    }
    struct Search {pid:u32,found:Option<Handle>,started:Instant,budget:Duration,queries:u8}
    extern "system" fn callback(hwnd:Handle,ptr:isize)->i32{
        // Synchronous EnumWindows callback. Only inspect windows from the
        // exact launched process, and never activate them or send input.
        let s=unsafe{&mut *(ptr as *mut Search)};
        let remaining=s.budget.saturating_sub(s.started.elapsed());
        if remaining.is_zero()||s.queries>=4{return 0;}
        let mut pid=0;
        if unsafe{GetWindowThreadProcessId(hwnd,&mut pid)}==0||pid!=s.pid{return 1;}
        if unsafe{IsWindowVisible(hwnd)}==0||unsafe{IsIconic(hwnd)}!=0
            ||unsafe{GetWindow(hwnd,4)}!=0||unsafe{GetWindowLongW(hwnd,-20)}&0x80!=0
            ||unsafe{GetWindowTextLengthW(hwnd)}<=0{return 1;}
        let mut rect=Rect{left:0,top:0,right:0,bottom:0};
        if unsafe{GetWindowRect(hwnd,&mut rect)}==0||rect.right<=rect.left||rect.bottom<=rect.top{return 1;}
        let timeout=remaining.as_millis().min(50) as u32;
        if timeout==0{return 0;}
        s.queries+=1;
        let mut out=0usize;
        // WM_NULL, SMTO_BLOCK|SMTO_ABORTIFHUNG. Responsive does not mean
        // that this isn't a splash or that the app finished loading.
        if unsafe{SendMessageTimeoutW(hwnd,0,0,0,3,timeout,&mut out)}!=0{
            s.found=Some(hwnd);0
        }else{1}
    }
    let mut s=Search{pid,found:None,started:Instant::now(),budget:budget.min(Duration::from_millis(100)),queries:0};
    unsafe{EnumWindows(callback,&mut s as *mut Search as isize);}
    s.found
}
#[cfg(not(windows))]
pub fn responsive_candidate(_:u32,_:Duration)->Option<isize>{None}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn stable_proxy_needs_continuous_same_window(){
        let t=Instant::now();let mut s=StableWindow::default();
        assert!(!s.observe(Some(1),t));
        assert!(!s.observe(Some(1),t+Duration::from_millis(199)));
        assert!(s.observe(Some(1),t+Duration::from_millis(200)));
        assert!(!s.observe(Some(2),t+Duration::from_millis(201)));
        assert!(!s.observe(None,t+Duration::from_millis(500)));
        assert!(!s.observe(Some(2),t+Duration::from_millis(501)));
        assert!(s.observe(Some(2),t+Duration::from_millis(701)));
        // A sleeping/stalled sampler cannot turn two sparse observations into
        // a claim of continuous responsiveness.
        assert!(!s.observe(Some(2),t+Duration::from_millis(1500)));
        assert!(!s.observe(Some(2),t+Duration::from_millis(1600)));
        assert!(s.observe(Some(2),t+Duration::from_millis(1700)));
    }
}
