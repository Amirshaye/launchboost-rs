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
        fn IsWindowEnabled(hwnd:Handle)->i32;
        fn IsIconic(hwnd:Handle)->i32;
        fn GetWindow(hwnd:Handle,command:u32)->Handle;
        fn GetWindowLongW(hwnd:Handle,index:i32)->i32;
        fn GetWindowTextLengthW(hwnd:Handle)->i32;
        fn GetClassNameW(hwnd:Handle,name:*mut u16,count:i32)->i32;
        fn GetWindowRect(hwnd:Handle,rect:*mut Rect)->i32;
        fn SendMessageTimeoutW(hwnd:Handle,msg:u32,wp:usize,lp:isize,flags:u32,timeout:u32,result:*mut usize)->isize;
    }
    // Return the owning thread to detect a changed/reused HWND after the
    // synchronous responsiveness probe. Keep only a main-window proxy:
    // disabled/modal hosts, dialog/tool/owned/minimized windows are not ready.
    fn eligible(hwnd:Handle,expected:u32)->Option<u32>{
        let mut pid=0;
        let thread=unsafe{GetWindowThreadProcessId(hwnd,&mut pid)};
        if thread==0||pid!=expected||unsafe{IsWindowVisible(hwnd)}==0
            ||unsafe{IsWindowEnabled(hwnd)}==0||unsafe{IsIconic(hwnd)}!=0
            ||unsafe{GetWindow(hwnd,4)}!=0||unsafe{GetWindowLongW(hwnd,-20)}&0x80!=0
            ||unsafe{GetWindowTextLengthW(hwnd)}<=0{return None;}
        let mut name=[0u16;32];
        let n=unsafe{GetClassNameW(hwnd,name.as_mut_ptr(),name.len() as i32)};
        if n<=0||name[..n as usize]==[35,51,50,55,55,48]{return None;}
        let mut rect=Rect{left:0,top:0,right:0,bottom:0};
        (unsafe{GetWindowRect(hwnd,&mut rect)}!=0&&rect.right>rect.left&&rect.bottom>rect.top).then_some(thread)
    }
    struct Search {pid:u32,found:Option<Handle>,started:Instant,budget:Duration,queries:u8}
    extern "system" fn callback(hwnd:Handle,ptr:isize)->i32{
        // Synchronous EnumWindows callback. Only inspect windows from the
        // exact launched process, and never activate them or send input.
        let s=unsafe{&mut *(ptr as *mut Search)};
        let remaining=s.budget.saturating_sub(s.started.elapsed());
        if remaining.is_zero()||s.queries>=4{return 0;}
        let Some(thread)=eligible(hwnd,s.pid) else{return 1;};
        let timeout=s.budget.saturating_sub(s.started.elapsed()).as_millis().min(50) as u32;
        if timeout==0{return 0;}
        s.queries+=1;
        let mut out=0usize;
        // WM_NULL, SMTO_BLOCK|SMTO_ABORTIFHUNG|SMTO_ERRORONEXIT.
        // Responsive does not mean this isn't a splash or loading view.
        if unsafe{SendMessageTimeoutW(hwnd,0,0,0,0x23,timeout,&mut out)}!=0
            &&eligible(hwnd,s.pid)==Some(thread)&&s.started.elapsed()<s.budget{
            s.found=Some(hwnd);0
        }else{1}
    }
    let mut s=Search{pid,found:None,started:Instant::now(),budget:budget.min(Duration::from_millis(100)),queries:0};
    unsafe{EnumWindows(callback,&mut s as *mut Search as isize);}
    s.found
}
#[cfg(not(windows))]
pub fn responsive_candidate(_:u32,_:Duration)->Option<isize>{None}

/// Only a user-invoked, already-owned window switch, not a launch or
/// readiness measurement. The operating system may refuse foreground access.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Activation {
    Confirmed,
    RequestedNotConfirmed,
    NotObserved,
    NotForeground,
    NotOwned,
    Exited,
}

#[derive(Default)]
#[cfg(any(windows,test))]
struct UniqueWindow { first:Option<isize>, ambiguous:bool }
#[cfg(any(windows,test))]
impl UniqueWindow{
    fn offer(&mut self,handle:isize)->bool{
        if handle==0{return true;}
        if self.first.is_some()&&self.first!=Some(handle){self.ambiguous=true;return false;}
        self.first=Some(handle);true
    }
    fn result(&self)->Option<isize>{if self.ambiguous{None}else{self.first}}
}

#[cfg(windows)]
pub(crate) mod activation {
    use super::*;
    type Handle=isize;
    #[repr(C)]struct Rect{left:i32,top:i32,right:i32,bottom:i32}
    #[link(name="user32")]
    extern "system"{
        fn EnumWindows(callback:extern "system" fn(Handle,isize)->i32,param:isize)->i32;
        fn GetWindowThreadProcessId(hwnd:Handle,pid:*mut u32)->u32;
        fn GetForegroundWindow()->Handle;
        fn IsWindowVisible(hwnd:Handle)->i32;
        fn IsWindowEnabled(hwnd:Handle)->i32;
        fn IsIconic(hwnd:Handle)->i32;
        fn GetWindow(hwnd:Handle,command:u32)->Handle;
        fn GetWindowLongW(hwnd:Handle,index:i32)->i32;
        fn GetWindowTextLengthW(hwnd:Handle)->i32;
        fn GetClassNameW(hwnd:Handle,name:*mut u16,count:i32)->i32;
        fn GetWindowRect(hwnd:Handle,rect:*mut Rect)->i32;
        fn SendMessageTimeoutW(hwnd:Handle,msg:u32,wp:usize,lp:isize,flags:u32,timeout:u32,result:*mut usize)->isize;
        fn ShowWindowAsync(hwnd:Handle,command:i32)->i32;
        fn SetForegroundWindow(hwnd:Handle)->i32;
    }
    fn owner(h:Handle)->Option<u32>{
        let mut pid=0;
        (h!=0&&unsafe{GetWindowThreadProcessId(h,&mut pid)}!=0&&pid!=0).then_some(pid)
    }
    fn eligible(h:Handle,pid:u32)->bool{
        if owner(h)!=Some(pid)||unsafe{IsWindowVisible(h)}==0||unsafe{IsWindowEnabled(h)}==0
            ||unsafe{GetWindow(h,4)}!=0||unsafe{GetWindowLongW(h,-20)}&0x80!=0
            ||unsafe{GetWindowTextLengthW(h)}<=0{return false;}
        // No dialogs and no title strings or user content retained.
        let mut name=[0u16;32];
        let n=unsafe{GetClassNameW(h,name.as_mut_ptr(),name.len() as i32)};
        if n<=0||name[..n as usize]==[35,51,50,55,55,48]{return false;}
        let mut r=Rect{left:0,top:0,right:0,bottom:0};
        unsafe{GetWindowRect(h,&mut r)!=0&&r.right>r.left&&r.bottom>r.top}
    }
    struct Search{pid:u32,windows:UniqueWindow,started:Instant,expired:bool}
    extern "system" fn callback(h:Handle,ptr:isize)->i32{
        let s=unsafe{&mut *(ptr as *mut Search)};
        if s.started.elapsed()>=Duration::from_millis(100){s.expired=true;return 0;}
        if !eligible(h,s.pid){return 1;}
        i32::from(s.windows.offer(h))
    }
    pub(crate) fn target(pid:u32)->Option<Handle>{
        if pid==0{return None;}
        let mut s=Search{pid,windows:UniqueWindow::default(),started:Instant::now(),expired:false};
        // A non-complete enumeration cannot certify uniqueness.
        if unsafe{EnumWindows(callback,&mut s as *mut Search as isize)}==0||s.expired{return None;}
        let h=s.windows.result()?;
        let mut out=0usize;
        if !eligible(h,pid)||unsafe{SendMessageTimeoutW(h,0,0,0,0x23,50,&mut out)}==0{return None;}
        eligible(h,pid).then_some(h)
    }
    pub(crate) fn request(pid:u32,h:Handle)->Activation{
        let foreground=unsafe{GetForegroundWindow()};
        if foreground==h&&eligible(h,pid){return Activation::Confirmed;}
        // Foreground ownership must still belong to the controller that
        // received the click. No focus-stealing tricks or synthetic input.
        if owner(foreground)!=Some(std::process::id()){return Activation::NotForeground;}
        if !eligible(h,pid){return Activation::NotObserved;}
        if unsafe{IsIconic(h)}!=0{
            // Restore is asynchronous; never wait for an unresponsive app.
            let restored=unsafe{ShowWindowAsync(h,9)};
            if restored==0{return Activation::RequestedNotConfirmed;}
        }
        let current=unsafe{GetForegroundWindow()};
        if current==h&&eligible(h,pid){return Activation::Confirmed;}
        if owner(current)!=Some(std::process::id()){return Activation::NotForeground;}
        if !eligible(h,pid){return Activation::NotObserved;}
        unsafe{SetForegroundWindow(h);}
        if unsafe{GetForegroundWindow()}==h&&eligible(h,pid){Activation::Confirmed}
        else{Activation::RequestedNotConfirmed}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn activation_never_selects_an_ambiguous_window(){
        let mut s=UniqueWindow::default();
        assert_eq!(s.result(),None);assert!(s.offer(1));assert!(s.offer(1));
        assert_eq!(s.result(),Some(1));assert!(!s.offer(2));assert_eq!(s.result(),None);
    }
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
