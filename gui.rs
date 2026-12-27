//! Native Windows front end. No browser, shell, admin access or Python required.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() { eprintln!("LaunchBoost GUI requires Windows."); std::process::exit(2); }

#[cfg(windows)]
fn main() { std::process::exit(win::run()); }

#[cfg(windows)]
mod win {
    use launchboost::{engine,gui_model::{self,Action,Request}};
    use std::{cell::RefCell,ffi::{c_void,OsString},mem::{size_of,zeroed},os::windows::ffi::{OsStrExt,OsStringExt},path::PathBuf,ptr::{null,null_mut},sync::mpsc::{self,Receiver,TryRecvError},thread,time::{Duration,Instant}};
    type Handle = isize;
    type WndProc = extern "system" fn(Handle,u32,usize,isize)->isize;
    #[repr(C)]
    struct WndClass {
        style:u32, proc:Option<WndProc>, cls_extra:i32,wnd_extra:i32,instance:Handle,
        icon:Handle,cursor:Handle,background:Handle,menu:*const u16,class:*const u16,
    }
    #[repr(C)]
    struct Point { x:i32,y:i32 }
    #[repr(C)]
    struct Msg { hwnd:Handle,message:u32,wparam:usize,lparam:isize,time:u32,point:Point,private:u32 }
    #[repr(C)]
    struct Rect { left:i32,top:i32,right:i32,bottom:i32 }
    #[repr(C)]
    struct HighContrast { size:u32,flags:u32,scheme:*mut u16 }
    #[repr(C)]
    struct OpenFileName {
        size:u32,owner:Handle,instance:Handle,filter:*const u16,custom_filter:*mut u16,max_custom_filter:u32,
        filter_index:u32,file:*mut u16,max_file:u32,file_title:*mut u16,max_file_title:u32,
        initial_dir:*const u16,title:*const u16,flags:u32,file_offset:u16,file_extension:u16,
        default_ext:*const u16,custom_data:isize,hook:usize,template:*const u16,
        reserved:*mut c_void,reserved2:u32,flags_ex:u32,
    }
    #[link(name="user32")]
    extern "system" {
        fn RegisterClassW(class:*const WndClass)->u16;
        fn CreateWindowExW(ex_style:u32,class:*const u16,title:*const u16,style:u32,
            x:i32,y:i32,w:i32,h:i32,parent:Handle,menu:Handle,instance:Handle,param:*mut c_void)->Handle;
        fn DefWindowProcW(hwnd:Handle,msg:u32,wparam:usize,lparam:isize)->isize;
        fn ShowWindow(hwnd:Handle,cmd:i32)->i32;
        fn UpdateWindow(hwnd:Handle)->i32;
        fn GetMessageW(msg:*mut Msg,hwnd:Handle,min:u32,max:u32)->i32;
        fn TranslateMessage(msg:*const Msg)->i32;
        fn DispatchMessageW(msg:*const Msg)->isize;
        fn IsDialogMessageW(hwnd:Handle,msg:*mut Msg)->i32;
        fn PostQuitMessage(code:i32);
        fn DestroyWindow(hwnd:Handle)->i32;
        fn SetTimer(hwnd:Handle,id:usize,ms:u32,proc:usize)->usize;
        fn KillTimer(hwnd:Handle,id:usize)->i32;
        fn SetWindowTextW(hwnd:Handle,text:*const u16)->i32;
        fn SendMessageW(hwnd:Handle,msg:u32,wparam:usize,lparam:isize)->isize;
        fn EnableWindow(hwnd:Handle,enable:i32)->i32;
        fn IsWindowEnabled(hwnd:Handle)->i32;
        fn GetWindowTextW(hwnd:Handle,text:*mut u16,max:i32)->i32;
        fn GetWindowTextLengthW(hwnd:Handle)->i32;
        fn SetFocus(hwnd:Handle)->Handle;
        fn LoadCursorW(instance:Handle,name:*const u16)->Handle;
        fn LoadIconW(instance:Handle,name:*const u16)->Handle;
        fn GetSysColor(index:i32)->u32;
        fn GetSysColorBrush(index:i32)->Handle;
        fn FillRect(dc:Handle,rect:*const Rect,brush:Handle)->i32;
        fn SystemParametersInfoW(action:u32,param:u32,pv:*mut c_void,flags:u32)->i32;
        fn AdjustWindowRectEx(rect:*mut Rect,style:u32,menu:i32,exstyle:u32)->i32;
        fn GetClientRect(hwnd:Handle,rect:*mut Rect)->i32;
        fn GetWindowRect(hwnd:Handle,rect:*mut Rect)->i32;
        fn ClientToScreen(hwnd:Handle,point:*mut Point)->i32;
        fn SetProcessDPIAware()->i32;
        fn GetDpiForSystem()->u32;
    }
    #[link(name="kernel32")]
    extern "system" { fn GetModuleHandleW(name:*const u16)->Handle; }
    #[link(name="comdlg32")]
    extern "system" { fn GetOpenFileNameW(ofn:*mut OpenFileName)->i32; fn CommDlgExtendedError()->u32; }
    #[link(name="gdi32")]
    extern "system" {
        fn CreateFontW(height:i32,width:i32,esc:i32,orientation:i32,weight:i32,italic:u32,
            underline:u32,strike:u32,charset:u32,out_precision:u32,clip_precision:u32,quality:u32,
            pitch_family:u32,face:*const u16)->Handle;
        fn DeleteObject(object:Handle)->i32;
        fn CreateSolidBrush(color:u32)->Handle;
        fn SetTextColor(dc:Handle,color:u32)->u32;
        fn SetBkColor(dc:Handle,color:u32)->u32;
        fn SetBkMode(dc:Handle,mode:i32)->i32;
    }
    const WM_COMMAND:u32=0x0111;
    const WM_ERASEBKGND:u32=0x0014;
    const WM_CTLCOLORSTATIC:u32=0x0138;
    const COLOR_WINDOW:i32=5;
    const COLOR_WINDOWTEXT:i32=8;
    // COLORREF stores red in the low byte.
    const NAVY:u32=0x331c0f;
    const HEADER_HEIGHT:i32=102;
    const WM_TIMER:u32=0x0113;
    const WM_DESTROY:u32=0x0002;
    const WM_SETFONT:u32=0x0030;
    const BM_GETCHECK:u32=0x00f0;
    const BM_CLICK:u32=0x00f5;
    const WS_CHILD:u32=0x40000000;
    const WS_VISIBLE:u32=0x10000000;
    const WS_TABSTOP:u32=0x00010000;
    const WS_CAPTION:u32=0x00c00000;
    const WS_SYSMENU:u32=0x00080000;
    const WS_MINIMIZEBOX:u32=0x00020000;
    const WS_CLIPCHILDREN:u32=0x02000000;
    const WS_BORDER:u32=0x00800000;
    const ID_BROWSE:usize=100;
    const ID_MEASURE:usize=101;
    const ID_WARM:usize=102;
    const ID_PREPARE:usize=103;

    #[derive(Clone,Copy)]
    struct Controls { heading:Handle,subtitle:Handle,path:Handle,browse:Handle,measure:Handle,warm:Handle,prepare:Handle,exit:Handle,result:Handle }
    struct State {
        controls:Controls,selected:Option<PathBuf>,worker:Option<Receiver<Result<engine::LaunchReport,String>>>,
        self_test:Option<Action>,test_start:Instant,header_brush:Handle,branded:bool,dpi:i32,
    }
    thread_local! { static STATE:RefCell<Option<State>>=RefCell::new(None); }
    fn wide(s:&str)->Vec<u16>{ s.encode_utf16().chain(Some(0)).collect() }
    fn text(hwnd:Handle,s:&str){let w=wide(s);unsafe{SetWindowTextW(hwnd,w.as_ptr());}}
    fn selected_text(hwnd:Handle,path:&PathBuf){
        let w:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe{SetWindowTextW(hwnd,w.as_ptr());}
    }
    fn get_text(hwnd:Handle)->String{
        let n=unsafe{GetWindowTextLengthW(hwnd)}.max(0);
        let mut w=vec![0u16;n as usize+1];
        let read=unsafe{GetWindowTextW(hwnd,w.as_mut_ptr(),n+1)}.max(0) as usize;
        String::from_utf16_lossy(&w[..read])
    }
    fn enable(hwnd:Handle,on:bool){unsafe{EnableWindow(hwnd,i32::from(on));}}
    fn set_busy(c:Controls,busy:bool,has_path:bool) {
        enable(c.browse,!busy);enable(c.exit,!busy);
        for h in [c.measure,c.warm,c.prepare] {enable(h,!busy&&has_path);}
    }
    fn layout_fits(hwnd:Handle,children:&[Handle])->bool {
        let mut client=Rect{left:0,top:0,right:0,bottom:0};
        let mut origin=Point{x:0,y:0};
        if unsafe{GetClientRect(hwnd,&mut client)}==0 || unsafe{ClientToScreen(hwnd,&mut origin)}==0{return false;}
        children.iter().all(|child|{
            let mut r=Rect{left:0,top:0,right:0,bottom:0};
            (unsafe{GetWindowRect(*child,&mut r)})!=0 &&
                r.left>=origin.x && r.top>=origin.y &&
                r.right<=origin.x+client.right && r.bottom<=origin.y+client.bottom &&
                r.right>r.left && r.bottom>r.top
        })
    }
    fn pick(owner:Handle)->Result<Option<PathBuf>,String>{
        let mut file=vec![0u16;32768];
        let filter=wide("Applications (*.exe;*.com)\0*.exe;*.com\0\0");
        let title=wide("Choose an installed application you trust");
        // SAFETY: OPENFILENAMEW contains only integer and pointer fields; pointers to
        // live UTF-16 buffers remain valid for the synchronous dialog call.
        let mut ofn:OpenFileName=unsafe{zeroed()};
        ofn.size=size_of::<OpenFileName>() as u32;ofn.owner=owner;ofn.filter=filter.as_ptr();
        ofn.filter_index=1;ofn.file=file.as_mut_ptr();ofn.max_file=file.len() as u32;ofn.title=title.as_ptr();
        // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY
        ofn.flags=0x00080000|0x00001000|0x00000800|0x00000008|0x00000004;
        if unsafe{GetOpenFileNameW(&mut ofn)}!=0 {
            let end=file.iter().position(|v|*v==0).unwrap_or(file.len());
            return Ok(Some(PathBuf::from(OsString::from_wide(&file[..end]))));
        }
        let error=unsafe{CommDlgExtendedError()};
        if error==0 {Ok(None)} else {Err(format!("File picker failed (code {error})."))}
    }
    fn launch(action:Action) {
        let info=STATE.with(|s|{
            let guard=s.borrow();let st=guard.as_ref()?;
            if st.worker.is_some(){return None}
            Some((st.controls,st.selected.clone()?))
        });
        let Some((c,path))=info else{return};
        let window_mode=unsafe{SendMessageW(c.exit,BM_GETCHECK,0,0)}!=1;
        let request=Request{working_directory:path.parent().map(|p|p.to_path_buf()),executable:path,
            action,window_mode,timeout_ms:60000};
        let config=match request.config(){Ok(v)=>v,Err(e)=>{text(c.result,&e);return;}};
        let (tx,rx)=mpsc::channel();
        STATE.with(|s|{if let Some(st)=s.borrow_mut().as_mut(){st.worker=Some(rx);}});
        set_busy(c,true,true);
        text(c.result,match action{Action::Measure=>"Measuring normal launch…",Action::PrepareAndLaunch=>"Preparing cache and measuring launch…",Action::PrepareOnly=>"Preparing selected file without launching…"});
        // The UI never waits on target processes; the engine never terminates them.
        match thread::Builder::new().name("launchboost-worker".into()).spawn(move||{let _=tx.send(engine::execute(config));}){
            Ok(_)=>{},
            Err(e)=>{
                STATE.with(|s|{if let Some(st)=s.borrow_mut().as_mut(){st.worker=None;}});
                text(c.result,&format!("Could not start worker: {e}"));set_busy(c,false,true);
            }
        }
    }
    fn tick(hwnd:Handle) {
        let completed=STATE.with(|s|{
            let mut guard=s.borrow_mut();let st=guard.as_mut()?;
            let result=match st.worker.as_ref()?.try_recv(){
                Ok(v)=>v,
                Err(TryRecvError::Empty)=>return None,
                Err(TryRecvError::Disconnected)=>Err("Worker ended without reporting.".into()),
            };
            st.worker=None;
            Some((st.controls,st.self_test,result))
        });
        if let Some((c,self_test,result))=completed {
            let test_pass=result.as_ref().map(|r|match self_test {
                Some(Action::PrepareOnly)=>r.launch_elapsed.is_none()&&r.warm_requested&&matches!(r.status,engine::LaunchStatus::Prepared|engine::LaunchStatus::NoFilesPrepared),
                Some(Action::Measure)=>r.status==engine::LaunchStatus::FirstVisibleWindow&&r.launch_elapsed.is_some()&&!r.warm_requested,
                Some(Action::PrepareAndLaunch)=>r.status==engine::LaunchStatus::FirstVisibleWindow&&r.launch_elapsed.is_some()&&r.warm_requested,
                None=>false,
            }).unwrap_or(false);
            text(c.result,&result.map(|r|gui_model::summary(&r)).unwrap_or_else(|e|e));set_busy(c,false,true);
            if let Some(action)=self_test {
                // Verify the actual visible result control and re-enabled actions.
                let shown=get_text(c.result);
                let ui_ok=shown.contains("Total:") && (shown.contains("Launch: Not measured")== (action==Action::PrepareOnly)) &&
                    [c.measure,c.warm,c.prepare,c.browse].iter().all(|h|unsafe{IsWindowEnabled(*h)}!=0);
                unsafe{KillTimer(hwnd,1);PostQuitMessage(if test_pass&&ui_ok{0}else{1});}
            }
        } else {
            let expired=STATE.with(|s|s.borrow().as_ref().map(|st|st.self_test.is_some()&&st.test_start.elapsed()>Duration::from_secs(15)).unwrap_or(false));
            if expired {unsafe{PostQuitMessage(1);}}
        }
    }
    fn dispatch(hwnd:Handle,msg:u32,wparam:usize,lparam:isize)->isize{
        match msg{
            WM_ERASEBKGND=>{
                let theme=STATE.with(|s|s.borrow().as_ref().map(|st|(st.header_brush,st.branded,st.dpi)));
                if let Some((brush,branded,dpi))=theme {
                    let mut rect=Rect{left:0,top:0,right:0,bottom:0};
                    if unsafe{GetClientRect(hwnd,&mut rect)}!=0 {
                        unsafe{FillRect(wparam as Handle,&rect,GetSysColorBrush(COLOR_WINDOW));}
                        if branded && brush!=0 {
                            rect.bottom=(HEADER_HEIGHT*dpi/96).min(rect.bottom);
                            unsafe{FillRect(wparam as Handle,&rect,brush);}
                        }
                        return 1
                    }
                }
                unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)}
            },
            WM_CTLCOLORSTATIC=>{
                let theme=STATE.with(|s|s.borrow().as_ref().map(|st|(st.controls,st.header_brush,st.branded)));
                if let Some((controls,brush,branded))=theme{
                    let dc=wparam as Handle;
                    let is_header=lparam==controls.heading||lparam==controls.subtitle;
                    unsafe{
                        if is_header&&branded&&brush!=0{
                            SetTextColor(dc,if lparam==controls.heading{0xffffff}else{0xe8dfd2});
                            SetBkColor(dc,NAVY);SetBkMode(dc,1);return brush
                        }
                        SetTextColor(dc,GetSysColor(COLOR_WINDOWTEXT));
                        SetBkColor(dc,GetSysColor(COLOR_WINDOW));SetBkMode(dc,2);
                        return GetSysColorBrush(COLOR_WINDOW)
                    }
                }
                unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)}
            },
            WM_COMMAND if (wparam>>16)&0xffff==0 => {
                match wparam&0xffff {
                    ID_BROWSE=>{
                        let c=STATE.with(|s|s.borrow().as_ref().filter(|st|st.worker.is_none()).map(|st|st.controls));
                        if let Some(c)=c {
                            match pick(hwnd) {
                                Ok(Some(path))=>{
                                    selected_text(c.path,&path);
                                    STATE.with(|s|{if let Some(st)=s.borrow_mut().as_mut(){st.selected=Some(path);}});
                                    set_busy(c,false,true);text(c.result,"Ready. Choose an action; only Measure runs without cache preparation.");
                                }
                                Ok(None)=>{},Err(e)=>text(c.result,&e),
                            }
                        }
                    }
                    ID_MEASURE=>launch(Action::Measure),ID_WARM=>launch(Action::PrepareAndLaunch),ID_PREPARE=>launch(Action::PrepareOnly),
                    _=>return unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)},
                }
                0
            },
            WM_TIMER=>{tick(hwnd);0},
            WM_DESTROY=>{unsafe{KillTimer(hwnd,1);PostQuitMessage(0);}0},
            _=>unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)},
        }
    }
    extern "system" fn wndproc(hwnd:Handle,msg:u32,wparam:usize,lparam:isize)->isize {
        // Never unwind through the Win32 ABI.
        std::panic::catch_unwind(||dispatch(hwnd,msg,wparam,lparam)).unwrap_or_else(|_|{unsafe{PostQuitMessage(1);}0})
    }
    struct Layout { hwnd:Handle,instance:Handle,dpi:i32,font:Handle,title_font:Handle }
    impl Layout {
        fn scale(&self,n:i32)->i32{n*self.dpi/96}
        fn child(&self,class:&str,label:&str,style:u32,xywh:(i32,i32,i32,i32),id:usize,heading:bool)->Handle{
            let class=wide(class);let label=wide(label);let (x,y,w,h)=xywh;
            let handle=unsafe{CreateWindowExW(0,class.as_ptr(),label.as_ptr(),WS_CHILD|WS_VISIBLE|style,
                self.scale(x),self.scale(y),self.scale(w),self.scale(h),self.hwnd,id as Handle,self.instance,null_mut())};
            if handle!=0 {unsafe{SendMessageW(handle,WM_SETFONT,if heading{self.title_font}else{self.font} as usize,1);}}
            handle
        }
    }
    pub fn run()->i32 {
        let args:Vec<_>=std::env::args_os().skip(1).collect();
        let (self_test,test_path)=match args.as_slice(){
            []=>(None,None),
            [flag] if flag=="--self-test"=>(Some(Action::PrepareOnly),std::env::current_exe().ok()),
            [flag,path] if flag=="--self-test-measure"=>(Some(Action::Measure),Some(PathBuf::from(path))),
            [flag,path] if flag=="--self-test-warm"=>(Some(Action::PrepareAndLaunch),Some(PathBuf::from(path))),
            _=>return 2,
        };
        unsafe{SetProcessDPIAware();}
        let dpi=unsafe{GetDpiForSystem()}.clamp(96,480) as i32;
        let inst=unsafe{GetModuleHandleW(null())};
        let class=wide("LaunchBoostNativeWindow");
        let wc=WndClass{style:0,proc:Some(wndproc),cls_extra:0,wnd_extra:0,instance:inst,icon:unsafe{LoadIconW(inst,1usize as *const u16)},
            cursor:unsafe{LoadCursorW(0,32512usize as *const u16)},background:6,menu:null(),class:class.as_ptr()};
        if unsafe{RegisterClassW(&wc)}==0{return 1}
        let title=wide("LaunchBoost RS");
        let style=WS_CAPTION|WS_SYSMENU|WS_MINIMIZEBOX|WS_CLIPCHILDREN;
        let mut frame=Rect{left:0,top:0,right:680*dpi/96,bottom:480*dpi/96};
        if unsafe{AdjustWindowRectEx(&mut frame,style,0,0)}==0{return 1}
        let hwnd=unsafe{CreateWindowExW(0,class.as_ptr(),title.as_ptr(),style,
            i32::MIN,i32::MIN,frame.right-frame.left,frame.bottom-frame.top,0,0,inst,null_mut())};
        if hwnd==0{return 1}
        let face=wide("Segoe UI");
        let font=unsafe{CreateFontW(-13*dpi/96,0,0,0,400,0,0,0,1,0,0,5,0,face.as_ptr())};
        let title_font=unsafe{CreateFontW(-28*dpi/96,0,0,0,600,0,0,0,1,0,0,5,0,face.as_ptr())};
        let l=Layout{hwnd,instance:inst,dpi,font,title_font};
        let heading=l.child("STATIC","LaunchBoost RS",0,(24,15,632,40),0,true);
        let subtitle=l.child("STATIC","WINDOWS LAUNCH PROFILER  /  Measure first. Prepare only when it helps.",0,(24,62,632,26),0,false);
        let label=l.child("STATIC","01  SELECT APPLICATION",0,(24,118,620,20),0,false);
        let path=l.child("EDIT","Choose a trusted executable…",WS_BORDER|WS_TABSTOP|0x0800|0x0080,(24,143,505,32),0,false);
        let browse=l.child("BUTTON","Browse…",WS_TABSTOP,(540,142,116,34),ID_BROWSE,false);
        let exit=l.child("BUTTON","Measure process exit instead of first visible window (CLI tools)",WS_TABSTOP|3,(24,186,630,27),104,false);
        let measure=l.child("BUTTON","Measure normal launch",WS_TABSTOP,(24,228,203,42),ID_MEASURE,false);
        let warm=l.child("BUTTON","Prepare and launch",WS_TABSTOP,(238,228,203,42),ID_WARM,false);
        let prepare=l.child("BUTTON","Prepare only",WS_TABSTOP,(452,228,204,42),ID_PREPARE,false);
        let label_result=l.child("STATIC","02  MEASUREMENT RESULT",0,(24,288,620,20),0,false);
        let result=l.child("EDIT","Select an application to begin. No app is started automatically.",WS_BORDER|WS_TABSTOP|0x00200000|0x0800|0x0004|0x0040,(24,311,632,123),0,false);
        let footer=l.child("STATIC","Time includes cache preparation. Close the target manually between trials.",0,(24,445,632,22),0,false);
        let children=[heading,subtitle,label,path,browse,exit,measure,warm,prepare,label_result,result,footer];
        if children.contains(&0)||(self_test.is_some()&&!layout_fits(hwnd,&children)){
            unsafe{DestroyWindow(hwnd);if font!=0{DeleteObject(font);}if title_font!=0{DeleteObject(title_font);}}return 1
        }
        let c=Controls{heading,subtitle,path,browse,measure,warm,prepare,exit,result};
        let mut hc=HighContrast{size:size_of::<HighContrast>() as u32,flags:0,scheme:null_mut()};
        let high_contrast=unsafe{SystemParametersInfoW(0x42,hc.size,(&mut hc as *mut HighContrast).cast(),0)}==0 || hc.flags&1!=0;
        let brush=if high_contrast{0}else{unsafe{CreateSolidBrush(NAVY)}};
        STATE.with(|s|*s.borrow_mut()=Some(State{controls:c,selected:None,worker:None,self_test,test_start:Instant::now(),header_brush:brush,branded:!high_contrast&&brush!=0,dpi}));
        set_busy(c,false,false);
        if unsafe{SetTimer(hwnd,1,50,0)}==0{unsafe{DestroyWindow(hwnd);}return 1}
        unsafe{ShowWindow(hwnd,5);UpdateWindow(hwnd);SetFocus(browse);}
        if let Some(action)=self_test {
            if let Some(path)=test_path {
                if [c.measure,c.warm,c.prepare].iter().any(|h|unsafe{IsWindowEnabled(*h)}!=0){return 1}
                selected_text(c.path,&path);
                STATE.with(|s|{if let Some(st)=s.borrow_mut().as_mut(){st.selected=Some(path);}});
                set_busy(c,false,true);
                // Routed through the real BUTTON control and WM_COMMAND handler.
                let action_button=match action{Action::PrepareOnly=>c.prepare,Action::Measure=>c.measure,Action::PrepareAndLaunch=>c.warm};
                unsafe{SendMessageW(action_button,BM_CLICK,0,0);}
                if [c.browse,c.measure,c.warm,c.prepare].iter().any(|h|unsafe{IsWindowEnabled(*h)}!=0){return 1}
            } else {unsafe{PostQuitMessage(1);}}
        }
        let mut msg:Msg=unsafe{zeroed()};
        let code=loop{
            let rc=unsafe{GetMessageW(&mut msg,0,0,0)};
            if rc<0{break 1} if rc==0{break msg.wparam as i32}
            if unsafe{IsDialogMessageW(hwnd,&mut msg)}==0{
                unsafe{TranslateMessage(&msg);DispatchMessageW(&msg);}
            }
        };
        unsafe{DestroyWindow(hwnd);if font!=0{DeleteObject(font);}if title_font!=0{DeleteObject(title_font);}if brush!=0{DeleteObject(brush);}}
        code
    }
}
