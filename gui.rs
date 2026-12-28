//! Native Windows front end. No browser, shell, admin access or Python required.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() { eprintln!("LaunchBoost GUI requires Windows."); std::process::exit(2); }

#[cfg(windows)]
fn main() { std::process::exit(win::run()); }

#[cfg(windows)]
mod win {
    use launchboost::{glass,adaptive::Pair,engine,guided::{GuidedCalibration,DEFAULT_PAIRS},gui_model::{self,Action,Request,PreparationOptions,MeasurementContext}};
    use std::{cell::RefCell,ffi::{c_void,OsString},mem::{size_of,zeroed},os::windows::ffi::{OsStrExt,OsStringExt},path::PathBuf,ptr::{null,null_mut},sync::{Arc,Mutex,atomic::{AtomicBool,Ordering},mpsc::{self,Receiver,TryRecvError}},thread,time::{Duration,Instant}};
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
    struct Size { cx:i32,cy:i32 }
    #[repr(C)]
    struct Msg { hwnd:Handle,message:u32,wparam:usize,lparam:isize,time:u32,point:Point,private:u32 }
    #[repr(C)]
    struct Rect { left:i32,top:i32,right:i32,bottom:i32 }
    #[repr(C)]
    struct MinMaxInfo { reserved:Point,max_size:Point,max_position:Point,min_track:Point,max_track:Point }
    #[repr(C)]
    struct DrawItem { ctl_type:u32,ctl_id:u32,item_id:u32,action:u32,state:u32,hwnd:Handle,dc:Handle,rect:Rect,data:usize }
    #[repr(C)]
    struct BitmapInfo { size:u32,width:i32,height:i32,planes:u16,bit_count:u16,compression:u32,size_image:u32,xppm:i32,yppm:i32,used:u32,important:u32 }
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
        fn GetClientRect(hwnd:Handle,rect:*mut Rect)->i32;
        fn GetDlgCtrlID(hwnd:Handle)->i32;
        fn ShowScrollBar(hwnd:Handle,bar:i32,show:i32)->i32;
        fn GetWindowRect(hwnd:Handle,rect:*mut Rect)->i32;
        fn ClientToScreen(hwnd:Handle,point:*mut Point)->i32;
        fn SetProcessDPIAware()->i32;
        fn GetDpiForSystem()->u32;
        fn GetParent(hwnd:Handle)->Handle;
        fn CreatePopupMenu()->Handle;
        fn DestroyMenu(menu:Handle)->i32;
        fn AppendMenuW(menu:Handle,flags:u32,id:usize,text:*const u16)->i32;
        fn TrackPopupMenu(menu:Handle,flags:u32,x:i32,y:i32,reserved:i32,hwnd:Handle,rect:*const Rect)->i32;
        fn MessageBoxW(hwnd:Handle,text:*const u16,title:*const u16,kind:u32)->i32;
        fn GetDC(hwnd:Handle)->Handle;
        fn ReleaseDC(hwnd:Handle,dc:Handle)->i32;
        fn MoveWindow(hwnd:Handle,x:i32,y:i32,w:i32,h:i32,repaint:i32)->i32;
        fn DrawTextW(dc:Handle,text:*const u16,count:i32,rect:*mut Rect,format:u32)->i32;
        fn DrawFocusRect(dc:Handle,rect:*const Rect)->i32;
        fn InvalidateRect(hwnd:Handle,rect:*const Rect,erase:i32)->i32;
    }
    #[link(name="comctl32")]
    extern "system" {
        fn SetWindowSubclass(hwnd:Handle,proc:extern "system" fn(Handle,u32,usize,isize,usize,usize)->isize,id:usize,data:usize)->i32;
        fn RemoveWindowSubclass(hwnd:Handle,proc:extern "system" fn(Handle,u32,usize,isize,usize,usize)->isize,id:usize)->i32;
        fn DefSubclassProc(hwnd:Handle,msg:u32,wp:usize,lp:isize)->isize;
    }
    #[link(name="kernel32")]
    extern "system" { fn GetModuleHandleW(name:*const u16)->Handle; fn LocalFree(mem:Handle)->Handle; }
    #[link(name="dwmapi")]
    extern "system" { fn DwmSetWindowAttribute(hwnd:Handle,attr:u32,value:*const c_void,size:u32)->i32; }
    #[link(name="shell32")]
    extern "system" { fn CommandLineToArgvW(cmd:*const u16,argc:*mut i32)->*mut *mut u16; }
    #[link(name="comdlg32")]
    extern "system" { fn GetOpenFileNameW(ofn:*mut OpenFileName)->i32; fn GetSaveFileNameW(ofn:*mut OpenFileName)->i32; fn CommDlgExtendedError()->u32; }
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
        fn GetStockObject(index:i32)->Handle;
        fn SelectObject(dc:Handle,object:Handle)->Handle;
        fn CreatePen(style:i32,width:i32,color:u32)->Handle;
        fn GetTextExtentPoint32W(dc:Handle,text:*const u16,count:i32,size:*mut Size)->i32;
        fn CreateRoundRectRgn(l:i32,t:i32,r:i32,b:i32,w:i32,h:i32)->Handle;
        fn ExtSelectClipRgn(dc:Handle,region:Handle,mode:i32)->i32;
        fn RoundRect(dc:Handle,left:i32,top:i32,right:i32,bottom:i32,w:i32,h:i32)->i32;
        fn Arc(dc:Handle,left:i32,top:i32,right:i32,bottom:i32,x1:i32,y1:i32,x2:i32,y2:i32)->i32;
        fn MoveToEx(dc:Handle,x:i32,y:i32,prev:*mut Point)->i32;
        fn LineTo(dc:Handle,x:i32,y:i32)->i32;
        fn SaveDC(dc:Handle)->i32;
        fn RestoreDC(dc:Handle,saved:i32)->i32;
        fn IntersectClipRect(dc:Handle,l:i32,t:i32,r:i32,b:i32)->i32;
        fn SetStretchBltMode(dc:Handle,mode:i32)->i32;
        fn StretchDIBits(dc:Handle,x:i32,y:i32,w:i32,h:i32,sx:i32,sy:i32,sw:i32,sh:i32,bits:*const c_void,info:*const BitmapInfo,usage:u32,rop:u32)->i32;
    }
    const WM_COMMAND:u32=0x0111;
    const WM_ERASEBKGND:u32=0x0014;
    const WM_CTLCOLORSTATIC:u32=0x0138;
    const COLOR_WINDOW:i32=5;
    const COLOR_WINDOWTEXT:i32=8;
    // COLORREF stores red in the low byte.
    const fn rgb(r:u32,g:u32,b:u32)->u32{r|(g<<8)|(b<<16)}
    const INK:u32=rgb(222,235,248);
    const MUTED:u32=rgb(188,207,228);
    const DARK:u32=rgb(13,24,40);
    const CYAN:u32=rgb(64,204,242);
    const VIOLET:u32=rgb(167,138,255);
    const WM_DRAWITEM:u32=0x002b;
    const WM_SIZE:u32=0x0005;
    const WM_GETMINMAXINFO:u32=0x0024;
    const WM_CTLCOLOREDIT:u32=0x0133;
    const ID_CHART:usize=111;
    const ID_COPY:usize=112;
    const ID_CLEAR:usize=113;
    const ID_CACHE_OPTIONS:usize=114;
    const ID_MODE:usize=104;
    const WM_TIMER:u32=0x0113;
    const WM_DESTROY:u32=0x0002;
    const WM_SETFONT:u32=0x0030;
    const BM_CLICK:u32=0x00f5;
    const WS_CHILD:u32=0x40000000;
    const WS_VISIBLE:u32=0x10000000;
    const WS_TABSTOP:u32=0x00010000;
    const WS_POPUP:u32=0x80000000;
    const WS_SYSMENU:u32=0x00080000;
    const WS_MINIMIZEBOX:u32=0x00020000;
    const WS_MAXIMIZEBOX:u32=0x00010000;
    const WS_THICKFRAME:u32=0x00040000;
    const WS_CLIPCHILDREN:u32=0x02000000;
    const WS_BORDER:u32=0x00800000;
    const ID_BROWSE:usize=100;
    const ID_MEASURE:usize=101;
    const ID_WARM:usize=102;
    const ID_PREPARE:usize=103;
    const ID_CALIBRATE:usize=105;
    const ID_NEXT:usize=106;
    const ID_FINISH:usize=107;
    const ID_SAVE:usize=108;
    const ID_PROFILE:usize=109;
    const ID_ADAPTIVE:usize=110;

    #[derive(Clone,Copy)]
    struct Controls { live:Handle,footer_status:Handle,heading:Handle,subtitle:Handle,path:Handle,browse:Handle,measure:Handle,warm:Handle,prepare:Handle,exit:Handle,cwd:Handle,arguments:Handle,timeout:Handle,result:Handle,calibrate:Handle,next:Handle,finish:Handle,progress:Handle,save:Handle,profile_path:Handle,profile_pick:Handle,adaptive:Handle,chart:Handle,clear:Handle,cache_options:Handle,standby_nav:Handle,smart_cache_nav:Handle }
    #[derive(Clone,Copy)]
    struct Placement { handle:Handle,rect:(i32,i32,i32,i32),heading:bool }
    enum CacheWork{
        Learned{exe:PathBuf,root:PathBuf,profile:launchboost::smart_cache::Profile},
        Warmed(launchboost::smart_cache::Report),
        Stopped(String),
    }
    struct State {
        controls:Controls,selected:Option<PathBuf>,profile:Option<PathBuf>,worker:Option<Receiver<Result<(engine::LaunchReport,Option<f64>),String>>>,
        calibration:Option<GuidedCalibration>,calibration_window:bool,learning:bool,worker_learning:Option<String>,
        standby:Arc<Mutex<launchboost::standby::Standby>>,standby_worker:Option<Receiver<Result<String,String>>>,standby_estimate:u64,standby_armed:bool,standby_cancel:Option<Arc<AtomicBool>>,
        smart_profile:Option<(PathBuf,PathBuf,launchboost::smart_cache::Profile)>,cache_worker:Option<Receiver<Result<CacheWork,String>>>,cache_cancel:Option<Arc<AtomicBool>>,guided_test_marker:Option<PathBuf>,guided_preview:bool,
        self_test:Option<Action>,asset_test:bool,test_start:Instant,header_brush:Handle,branded:bool,dpi:i32,font:Handle,title_font:Handle,texture:Vec<u32>,series:Vec<Pair>,exit_mode:bool,responsive_mode:bool,placements:Vec<Placement>,client:(i32,i32),preparation:PreparationOptions,series_context:Option<MeasurementContext>,series_stale:bool,
    }
    thread_local! { static STATE:RefCell<Option<State>>=RefCell::new(None); }
    fn wide(s:&str)->Vec<u16>{ s.encode_utf16().chain(Some(0)).collect() }
    const ID_RESULT:usize=124;
    fn update_result_scroll(hwnd:Handle){
        if unsafe{GetDlgCtrlID(hwnd)}!=ID_RESULT as i32{return;}
        let mut rect=Rect{left:0,top:0,right:0,bottom:0};
        unsafe{SendMessageW(hwnd,0x00b2,0,(&mut rect as *mut Rect) as isize);} // EM_GETRECT
        let lines=unsafe{SendMessageW(hwnd,0x00ba,0,0)}.max(1) as i32;
        let dc=unsafe{GetDC(hwnd)};
        if dc==0{return;}
        let font=unsafe{SendMessageW(hwnd,0x0031,0,0)}; // WM_GETFONT
        let old=if font!=0{unsafe{SelectObject(dc,font)}}else{0};
        let mut size=Size{cx:0,cy:0};
        let ok=unsafe{GetTextExtentPoint32W(dc,[b'M' as u16].as_ptr(),1,&mut size)}!=0;
        unsafe{if old!=0{SelectObject(dc,old);}ReleaseDC(hwnd,dc);}
        let fits=ok&&size.cy>0&&rect.bottom>rect.top&&
            i64::from(lines)*i64::from(size.cy)<=i64::from(rect.bottom-rect.top);
        // Keep the native accessible scrollbar whenever history overflows,
        // hide the light system scrollbar for compact messages.
        unsafe{ShowScrollBar(hwnd,1,(!fits) as i32);}
    }
    fn text(hwnd:Handle,s:&str){
        let w=wide(s);unsafe{SetWindowTextW(hwnd,w.as_ptr());}
        update_result_scroll(hwnd);
    }
    fn selected_text(hwnd:Handle,path:&PathBuf){
        let w:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe{SetWindowTextW(hwnd,w.as_ptr());}
    }
    fn get_wide_text(hwnd:Handle)->Vec<u16>{
        let n=unsafe{GetWindowTextLengthW(hwnd)}.max(0);
        let mut w=vec![0u16;n as usize+1];
        let read=unsafe{GetWindowTextW(hwnd,w.as_mut_ptr(),n+1)}.max(0) as usize;
        w.truncate(read);w
    }
    fn get_text(hwnd:Handle)->String{String::from_utf16_lossy(&get_wide_text(hwnd))}
    fn parse_arguments(input:&[u16])->Result<Vec<OsString>,String>{
        if input.len()>16000||input.contains(&0){return Err("Arguments are too long or invalid.".into());}
        // Prefix a dummy executable so Windows parses the remaining target arguments.
        let mut line:Vec<u16>="launchboost-target ".encode_utf16().collect();line.extend_from_slice(input);line.push(0);
        let mut count=0;let argv=unsafe{CommandLineToArgvW(line.as_ptr(),&mut count)};
        if argv.is_null(){return Err("Could not read application arguments.".into());}
        let mut out=Vec::new();
        for i in 1..count as usize {let arg=unsafe{*argv.add(i)};let mut n=0;while unsafe{*arg.add(n)}!=0{n+=1;}
            out.push(OsString::from_wide(unsafe{std::slice::from_raw_parts(arg,n)}));}
        unsafe{LocalFree(argv as Handle);}
        Ok(out)
    }
    #[cfg(test)]
    #[test]
    fn native_argument_parser_preserves_quotes_empty_and_metacharacters(){
        let raw:Vec<u16>=r#"--warm "two words" "" a&b"#.encode_utf16().collect();
        assert_eq!(parse_arguments(&raw).unwrap(),vec![OsString::from("--warm"),OsString::from("two words"),OsString::from(""),OsString::from("a&b")]);
        assert!(parse_arguments(&[]).unwrap().is_empty());
    }
    fn request(c:Controls,path:PathBuf,action:Action,window_mode:bool,policy:Option<PathBuf>)->Result<Request,String>{
        let cwd=get_wide_text(c.cwd);
        let working_directory=if cwd.is_empty(){path.parent().map(|p|p.to_path_buf())}else{Some(PathBuf::from(OsString::from_wide(&cwd)))};
        let seconds=get_text(c.timeout).trim().parse::<u64>().ok().filter(|v|(1..=600).contains(v)).ok_or("Timeout must be between 1 and 600 seconds.")?;
        let arguments=parse_arguments(&get_wide_text(c.arguments))?;
        let (preparation,responsive_window)=STATE.with(|s|s.borrow().as_ref().map(|st|(st.preparation.clone(),window_mode&&st.responsive_mode)).unwrap_or_default());
        Ok(Request{working_directory,executable:path,arguments,action,window_mode,responsive_window,timeout_ms:seconds*1000,policy,preparation})
    }
    fn refresh_series_context(){
        let data=STATE.with(|s|{let g=s.borrow();let st=g.as_ref()?;Some((st.controls,st.selected.clone(),!st.exit_mode,st.series_context.clone()?))});
        let Some((c,path,window,previous))=data else{return};
        let current=path.and_then(|p|request(c,p,Action::Measure,window,None).ok()).map(|r|r.context());
        let stale=previous.differs_from(current.as_ref());
        STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.series_stale=stale});
        unsafe{InvalidateRect(c.chart,null(),0);}
    }
    fn enable(hwnd:Handle,on:bool){unsafe{EnableWindow(hwnd,i32::from(on));}}
    fn refresh_controls() {
        let data=STATE.with(|s|{
            let guard=s.borrow();let state=guard.as_ref()?;
            let active=state.calibration.is_some();
            let next=state.calibration.as_ref().and_then(GuidedCalibration::next_action);
            Some((state.controls,state.worker.is_some()||(state.standby_worker.is_some()&&!state.standby_armed),state.selected.is_some(),active,next,state.calibration.as_ref().and_then(GuidedCalibration::decision).is_some(),state.profile.clone(),state.preparation.clone(),state.learning,state.standby_armed,state.cache_worker.is_some()))
        });
        if let Some((c,busy,has_path,active,next,complete,profile,preparation,learning,standby_armed,cache_running))=data {
            text(c.footer_status,if busy{"●  ENGINE RUNNING"}else if active{"●  CALIBRATION"}else if standby_armed{"●  STANDBY ARMED"}else if cache_running{"●  SMART CACHE WORK"}else{"●  ENGINE READY"});
            enable(c.browse,!busy&&!active);enable(c.exit,!busy&&!active);
            for h in [c.cwd,c.arguments,c.timeout]{enable(h,!busy&&!active);}
            for h in [c.measure,c.warm,c.prepare,c.calibrate] {enable(h,!busy&&has_path&&!active);}
            enable(c.next,!busy&&next.is_some());
            enable(c.finish,!busy&&active);enable(c.save,!busy&&complete);
            enable(c.clear,!busy&&!active);enable(c.cache_options,!busy&&!active);
            enable(c.standby_nav,!busy&&!active);enable(c.smart_cache_nav,!busy&&!active);
            let cache_label=if preparation.assets.is_empty()&&!preparation.neighbors&&preparation.budget_mib==64&&preparation.warm_ms==1500{"Cache options".to_owned()}else{format!("Cache: {} files",preparation.assets.len())};text(c.cache_options,&cache_label);enable(c.profile_pick,!busy&&has_path&&!active);enable(c.adaptive,!busy&&has_path&&!active&&(profile.is_some()||learning));
            if let Some(path)=profile{selected_text(c.profile_path,&path);}else{text(c.profile_path,if learning{"Auto Learn: enabled"}else{"No saved profile selected"});}
            text(c.finish,if active&&next.is_none(){"Finish"}else{"Cancel"});
            unsafe{InvalidateRect(c.chart,null(),0);}
            refresh_series_context();
            text(c.next,match next {
                Some(Action::Measure)=>"Next: normal",
                Some(Action::PrepareAndLaunch)=>"Next: prepared",
                _=>"Next trial",
            });
        }
    }
    fn calibration_summary(cal:&GuidedCalibration)->String {
        if cal.cancelled(){return "Calibration cancelled. Restart with the same application and settings.".into();}
        if let Some(d)=cal.decision() {
            format!("Calibration complete: {} pairs. Net saving: {:+.1} ms.\r\nMedian total saving: {:.1} ms ({:.1}%). Wins: {}/{}.\r\n{}",
                d.pairs,d.net_saving_ms,d.median_saving_ms,d.median_saving_pct,d.wins,d.pairs,
                if d.enable{"Preparation showed meaningful benefit in these trials."}else{"Normal launch is recommended; benefit was not established."})
        } else {
            format!("{} of {} pairs complete (trial {} of {}).\r\nClose the target completely yourself, then click Next. Nothing starts automatically.",
                cal.completed_pairs(),cal.target_pairs(),cal.trial_count()+1,cal.target_pairs()*2)
        }
    }
    fn performance_history(){
        let data=STATE.with(|s|{let g=s.borrow();let st=g.as_ref()?;
            if st.worker.is_some()||st.standby_worker.is_some()||st.calibration.is_some(){return None;}
            Some((st.controls,st.selected.clone(),!st.exit_mode))});
        let Some((c,path,window))=data else{return};
        let live=LIVE.with(|slot|slot.borrow().as_ref().map(|m|m.status().session_summary()))
            .unwrap_or_else(||"Live monitor: off. No current monitor counters.".into());
        let header=format!("Performance Dashboard · local session\r\n{live}\r\n");
        let Some(path)=path else{text(c.result,&format!("{header}Choose an application to view matching local benchmark history."));return};
        let result=request(c,path,Action::Measure,window,None).and_then(|r|r.calibration_identity())
            .and_then(|id|launchboost::learning::Bank::local().and_then(|bank|bank.history(id)).map_err(|e|e.to_string()));
        match result{
            Ok(rows) if rows.is_empty()=>text(c.result,&format!("{header}No local paired history for these settings. Enable Auto Learn and complete a paired calibration.")),
            Ok(rows)=>{
                let mut out=format!("{header}Local paired evidence — newest first; includes preparation time. No user paths.\r\n");
                let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d|d.as_secs());
                for (i,entry) in rows.into_iter().enumerate(){
                    let age=now.and_then(|t|t.checked_sub(entry.recorded_unix_secs)).map(|d|format!("{} h ago",d/3600)).unwrap_or("time unknown".into());
                    if let Some(record)=entry.record{
                        let d=record.decision;
                        out.push_str(&format!("\r\n{}. {age} · {} · {}/{} wins\r\nNormal {:.1} ms | Prepared total {:.1} ms | Prep {:.1} ms\r\nMedian paired saving {:+.1}% | Net {:+.1} ms\r\n",i+1,if d.enable{"enable prepared"}else{"normal advised"},d.wins,d.pairs,record.baseline_total_ms,record.prepared_total_ms,record.preparation_ms,d.median_saving_pct,d.net_saving_ms));
                    }else{out.push_str(&format!("\r\n{}. {age} · incomplete, expired or invalid evidence; no launch decision.\r\n",i+1));}
                }
                text(c.result,&out);
            }
            Err(e)=>text(c.result,&format!("{header}Performance history unavailable: {e}")),
        }
    }
    fn begin_calibration() {
        if cancel_standby_arm(){if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)){text(c.result,"Pending standby cancelled; start calibration again after cancellation is acknowledged.");}return}
        if cancel_smart_cache(){if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)){text(c.result,"Pending Smart Cache cancelled; begin calibration again after cancellation is acknowledged.");}return}
        let data=STATE.with(|s|{
            let guard=s.borrow();let st=guard.as_ref()?;
            if st.worker.is_some()||st.standby_worker.is_some()||st.calibration.is_some(){return None}
            Some((st.controls,st.selected.clone()?))
        });
        let Some((c,path))=data else{return};
        let window=STATE.with(|s|!s.borrow().as_ref().unwrap().exit_mode);
        let req=match request(c,path,Action::Measure,window,None){Ok(r)=>r,Err(e)=>{text(c.result,&e);return}};
        let context=req.context();let identity=match req.calibration_identity(){Ok(id)=>id,Err(e)=>{text(c.result,&e);return}};
        let Ok(cal)=GuidedCalibration::new_with_readiness(DEFAULT_PAIRS,window,req.responsive_window,identity) else{return};
        let message=calibration_summary(&cal);
        STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.calibration=Some(cal);st.calibration_window=window;st.series.clear();st.series_context=Some(context);st.series_stale=false;});
        refresh_controls();text(c.progress,"0 / 8 pairs");text(c.result,&message);
    }
    fn finish_calibration() {
        let finished=STATE.with(|s|{
            let mut guard=s.borrow_mut();let st=guard.as_mut()?;
            if st.worker.is_some(){return None}
            let mut cal=st.calibration.take()?;
            let completed=cal.decision().is_some();
            let message=if completed{calibration_summary(&cal)}else{cal.cancel();format!("Calibration cancelled after {} complete pairs. No policy was created.",cal.completed_pairs())};
            Some((st.controls,message))
        });
        if let Some((c,msg))=finished{refresh_controls();text(c.progress,"No active calibration");text(c.result,&msg);}
    }
    fn next_calibration() {
        let action=STATE.with(|s|s.borrow().as_ref().filter(|st|st.worker.is_none()).and_then(|st|st.calibration.as_ref()).and_then(GuidedCalibration::next_action));
        if let Some(action)=action{launch(action,true);}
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
    fn pick(owner:Handle,profile:bool,save:bool)->Result<Option<PathBuf>,String>{
        let mut file=vec![0u16;32768];
        let filter=wide(if save{"CSV evidence (*.csv)\0*.csv\0\0"}else if profile{"LaunchBoost policy (*.policy)\0*.policy\0\0"}else{"Applications (*.exe;*.com)\0*.exe;*.com\0\0"});
        let title=wide(if save{"Save evidence and matching policy to NEW files"}else if profile{"Choose a saved LaunchBoost policy"}else{"Choose an installed application you trust"});
        let ext=wide("csv");
        if save {
            let name=wide("launchboost-benchmark.csv");
            file[..name.len()].copy_from_slice(&name);
        }
        // SAFETY: OPENFILENAMEW contains only integer and pointer fields; pointers to
        // live UTF-16 buffers remain valid for the synchronous dialog call.
        let mut ofn:OpenFileName=unsafe{zeroed()};
        ofn.size=size_of::<OpenFileName>() as u32;ofn.owner=owner;ofn.filter=filter.as_ptr();
        ofn.filter_index=1;ofn.file=file.as_mut_ptr();ofn.max_file=file.len() as u32;ofn.title=title.as_ptr();
        // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY
        ofn.flags=0x00080000|0x00000800|0x00000008|0x00000004;
        if save{ofn.default_ext=ext.as_ptr();}else{ofn.flags|=0x00001000;}
        if unsafe{if save{GetSaveFileNameW(&mut ofn)}else{GetOpenFileNameW(&mut ofn)}}!=0 {
            let end=file.iter().position(|v|*v==0).unwrap_or(file.len());
            return Ok(Some(PathBuf::from(OsString::from_wide(&file[..end]))));
        }
        let error=unsafe{CommDlgExtendedError()};
        if error==0 {Ok(None)} else {Err(format!("File picker failed (code {error})."))}
    }
    fn selected_assets_buffer(file:&[u16])->Result<Vec<PathBuf>,String>{
        let fields:Vec<_>=file.split(|v|*v==0).take_while(|part|!part.is_empty()).collect();
        if fields.is_empty(){return Err("No application files selected.".into());}
        let root=PathBuf::from(OsString::from_wide(fields[0]));
        if fields.len()==1{return Ok(vec![root]);}
        if !root.is_absolute(){return Err("Invalid selection folder.".into());}
        let mut out=Vec::new();
        for name in fields.into_iter().skip(1){
            let name=PathBuf::from(OsString::from_wide(name));
            if name.components().count()!=1||name.file_name().is_none(){return Err("Invalid selected filename.".into());}
            out.push(root.join(name));
        }Ok(out)
    }
    fn pick_assets(owner:Handle)->Result<Option<Vec<PathBuf>>,String>{
        let mut file=vec![0u16;32768];
        let filter=wide("Application files (*.*)\0*.*\0\0");
        let title=wide("Choose application files to prepare (optional)");
        let mut ofn:OpenFileName=unsafe{zeroed()};
        ofn.size=size_of::<OpenFileName>() as u32;ofn.owner=owner;ofn.filter=filter.as_ptr();ofn.filter_index=1;
        ofn.file=file.as_mut_ptr();ofn.max_file=file.len() as u32;ofn.title=title.as_ptr();
        ofn.flags=0x00080000|0x00000800|0x00000008|0x00000004|0x00001000|0x00000200;
        if unsafe{GetOpenFileNameW(&mut ofn)}!=0{return selected_assets_buffer(&file).map(Some)}
        let error=unsafe{CommDlgExtendedError()};if error==0{Ok(None)}else{Err(format!("File picker failed (code {error})."))}
    }
    #[cfg(test)]
    #[test] fn multi_selection_parser_preserves_spaces(){
        let input:Vec<u16>="C:\\Folder with spaces\0asset one.bin\0asset two.dll\0\0".encode_utf16().collect();
        assert_eq!(selected_assets_buffer(&input).unwrap(),vec![PathBuf::from(r"C:\Folder with spaces\asset one.bin"),PathBuf::from(r"C:\Folder with spaces\asset two.dll")]);
    }
    #[derive(Clone,Copy,PartialEq,Eq)]
    enum MenuView{All,Standby,SmartCache}
    fn cache_options_menu(hwnd:Handle,view:MenuView){
        let state=STATE.with(|s|s.borrow().as_ref().filter(|st|st.worker.is_none()&&(st.standby_worker.is_none()||st.standby_armed)&&st.calibration.is_none())
            .map(|st|(st.controls,st.preparation.clone(),st.learning,st.standby_estimate,st.smart_profile.is_some(),st.cache_worker.is_some(),st.selected.is_some(),st.standby_armed)));
        let Some((c,p,learning,standby_estimate,has_smart,cache_running,has_path,standby_armed))=state else{return};
        let menu=unsafe{CreatePopupMenu()};if menu==0{return}
        let item=|target:Handle,label:&str,id:usize,checked:bool,disabled:bool|unsafe{
            AppendMenuW(target,(if checked{8}else{0})|(if disabled{1}else{0}),id,wide(label).as_ptr())
        };
        let section=|label:&str,kind:MenuView|->Option<Handle>{
            if view!=MenuView::All{return (view==kind).then_some(menu);}
            let child=unsafe{CreatePopupMenu()};if child==0{return None}
            if unsafe{AppendMenuW(menu,0x10,child as usize,wide(label).as_ptr())}==0 {
                unsafe{DestroyMenu(child);}return None;
            }
            Some(child)
        };
        if view==MenuView::All{
            item(menu,"Auto Learn: local evidence + session launch suggestions",231,learning,false);
            item(menu,"Performance history for selected app",256,false,!has_path);
        }
        let suggestions=if learning&&view==MenuView::All{LIVE.with(|slot|slot.borrow().as_ref().map(|m|m.suggestions()).unwrap_or_default())}else{vec![]};
        if let Some(recent)=section("Observed foreground launches (session only)",MenuView::All){
            if suggestions.is_empty(){item(recent,if learning{"No new foreground launches observed"}else{"Enable Auto Learn first"},299,false,true);}
            for (i,suggestion) in suggestions.iter().enumerate(){
                let name=suggestion.executable.file_name().map(|n|n.to_string_lossy()).unwrap_or_default();
                let label:String=name.chars().take(48).collect();
                item(recent,&format!("{} · {} observed",label.replace('&',"&&"),suggestion.observed_launches),300+i,false,false);
            }
        }
        if let Some(cache)=section("Cache preparation settings",MenuView::All){
            item(cache,"Add selected application files…",201,false,!has_path);
            item(cache,"Review selected files…",202,false,!has_path||p.assets.is_empty());
            item(cache,"Clear selected files (not from disk)",203,false,!has_path||p.assets.is_empty());
            item(cache,"Include adjacent DLLs",204,p.neighbors,!has_path);
            unsafe{AppendMenuW(cache,0x800,0,null());}
            for (i,v) in [16,32,64,128,256,512].into_iter().enumerate(){item(cache,&format!("Cache budget: {v} MiB"),210+i,p.budget_mib==v,!has_path);}
            unsafe{AppendMenuW(cache,0x800,0,null());}
            for (i,v) in [500,1500,5000].into_iter().enumerate(){item(cache,&format!("Preparation time limit: {v} ms"),220+i,p.warm_ms==v,!has_path);}
            item(cache,"Reset cache options",230,false,!has_path);
        }
        if let Some(standby)=section("Smart Standby",MenuView::Standby){
            item(standby,"Start selected app now…",240,false,!has_path||cache_running||standby_armed);
            item(standby,"Start once at next safe idle window…",243,false,!has_path||cache_running||standby_armed);
            item(standby,"Start additional selected standby now…",260,false,!has_path||cache_running||standby_armed);
            item(standby,"Arm additional selected standby…",261,false,!has_path||cache_running||standby_armed);
            item(standby,"Cancel armed standby",248,false,!standby_armed);
            item(standby,"Check tracked process",241,false,standby_armed||cache_running);
            item(standby,"Probe own standby window (responsive only)",249,false,standby_armed||cache_running);
            item(standby,"Switch to selected owned standby",263,false,!has_path||standby_armed||cache_running);
            item(standby,"Detach selected tracking (leave app open)",242,false,standby_armed||cache_running);
            item(standby,"Detach all tracked apps (leave them open)",262,false,standby_armed||cache_running);
            for (i,v) in [2,4,8,16].into_iter().enumerate(){item(standby,&format!("Peak RAM estimate: {v} GiB"),244+i,standby_estimate==v,false);}
        }
        if let Some(cache)=section("Smart Cache",MenuView::SmartCache){
            item(cache,"Learn mapped modules from standby…",250,false,!has_path||cache_running||standby_armed);
            item(cache,"Learn a short module series from standby…",258,false,!has_path||cache_running||standby_armed);
            item(cache,"Warm once when idle (up to 5 min)",251,false,cache_running||!has_smart||standby_armed);
            item(cache,"Warm broader module coverage once (experimental)",257,false,cache_running||!has_smart||standby_armed);
            item(cache,"Cancel armed warm",252,false,!cache_running);
            item(cache,"Forget this local session profile",253,false,!has_smart||cache_running);
            item(cache,"Save private profile to new file…",254,false,!has_smart||cache_running);
            item(cache,"Load matching local profile…",255,false,!has_path||cache_running||standby_armed);
        }
        let mut rect=Rect{left:0,top:0,right:0,bottom:0};
        let anchor=match view{MenuView::All=>c.cache_options,MenuView::Standby=>c.standby_nav,MenuView::SmartCache=>c.smart_cache_nav};
        if unsafe{GetWindowRect(anchor,&mut rect)}==0{unsafe{DestroyMenu(menu);}return}
        let choice=unsafe{TrackPopupMenu(menu,0x0100|0x0080,rect.left,rect.bottom,0,hwnd,null())};
        unsafe{DestroyMenu(menu);}
        if choice==0{return}
        if choice==256{performance_history();return}
        if (300..=307).contains(&choice){
            let Some(suggestion)=suggestions.get((choice-300) as usize) else{return};
            let path=suggestion.executable.clone();
            if cancel_standby_arm(){text(c.result,"Pending standby cancelled; select the app again after cancellation is acknowledged.");return}
            if !path.is_file(){text(c.result,"The observed executable is no longer available.");return}
            if cancel_smart_cache(){text(c.result,"Pending Smart Cache cancelled; select the app again after cancellation is acknowledged.");return}
            selected_text(c.path,&path);
            STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.selected=Some(path);st.profile=None;st.preparation=PreparationOptions::default();st.smart_profile=None;});
            text(c.cwd,"");text(c.arguments,"");refresh_controls();
            text(c.result,"Selected from observed foreground launches. Choose a measurement or explicit standby action; no application started.");
            return
        }
        if (250..=255).contains(&choice)||choice==257||choice==258{smart_cache_action(hwnd,choice as usize);return}
        if (240..=249).contains(&choice)||(260..=263).contains(&choice) {
            standby_menu_action(hwnd,choice as usize);return
        }
        if choice==231{
            let enabled=STATE.with(|s|{let mut guard=s.borrow_mut();let st=guard.as_mut().unwrap();st.learning=!st.learning;st.learning});
            LIVE.with(|slot|if let Some(m)=slot.borrow().as_ref(){m.set_learning(enabled);});
            text(c.result,if enabled{"Auto Learn enabled for this session. Completed matching calibration will be saved locally. New sampled foreground launches produce in-memory suggestions only (no command lines or uploads). No applications start automatically."}
                else{"Auto Learn disabled. Saved evidence stays local; session suggestions are cleared, no automatic lookup."});
            refresh_controls();return
        }
        if !has_path{return}
        if choice==202{
            let summary=p.assets.iter().map(|p|p.to_string_lossy()).collect::<Vec<_>>().join("\r\n");
            unsafe{MessageBoxW(hwnd,wide(&summary).as_ptr(),wide("Selected application files").as_ptr(),0);}
            return
        }
        let files=if choice==201{match pick_assets(hwnd){Ok(Some(v))=>Some(v),Ok(None)=>return,Err(e)=>{text(c.result,&e);return}}}else{None};
        let result=STATE.with(|s|{
            let mut g=s.borrow_mut();let st=g.as_mut().ok_or("No application selected.")?;
            if st.worker.is_some()||st.calibration.is_some(){return Err("Finish the current measurement first.".to_owned())}
            let opts=&mut st.preparation;
            match choice{
                201=>{opts.append_assets(files.unwrap_or_default())?;},
                203=>opts.assets.clear(),204=>opts.neighbors=!opts.neighbors,
                210..=215=>opts.budget_mib=[16,32,64,128,256,512][(choice-210) as usize],
                220..=222=>opts.warm_ms=[500,1500,5000][(choice-220) as usize],
                230=>*opts=PreparationOptions::default(),
                _=>return Err("Unrecognized cache option.".into())
            }
            Ok(format!("Cache options: {} selected file(s), adjacent DLLs {}, {} MiB, {} ms. Normal launch does not prepare files. Recalibrate to evaluate changed settings.",opts.assets.len(),if opts.neighbors{"enabled"}else{"disabled"},opts.budget_mib,opts.warm_ms))
        });
        text(c.result,&result.unwrap_or_else(|e|e));refresh_controls();
    }
    fn standby_text(status:launchboost::standby::StandbyStatus)->String{
        use launchboost::standby::StandbyStatus::*;
        match status {
            Idle=>"Smart Standby: no process tracked.".into(),
            AlreadyRunning{pid}=>format!("Smart Standby: PID {pid} already running. Readiness is not verified."),
            ExistingOtherSession{pid}=>format!("Smart Standby: PID {pid} exists in another session. No new start."),
            Started{pid}=>format!("Smart Standby: started PID {pid}. Application is open normally; readiness is not verified. Close it yourself when finished."),
            Exited{pid,code}=>format!("Smart Standby: PID {pid} exited ({code:?}). No automatic restart."),
        }
    }
    fn cancel_standby_arm()->bool{
        STATE.with(|s|s.borrow().as_ref().is_some_and(|st|{
            if !st.standby_armed{return false;}
            if let Some(flag)=&st.standby_cancel{flag.store(true,Ordering::Relaxed);}
            true
        }))
    }
    fn standby_menu_action(hwnd:Handle,choice:usize){
        if choice==248 {
            if cancel_standby_arm(){
                if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)){text(c.result,"Standby cancellation requested; no start after cooperative cancellation.");}
            }
            return;
        }
        let data=STATE.with(|s|{let guard=s.borrow();let st=guard.as_ref()?;
            if st.worker.is_some()||st.standby_worker.is_some()||st.calibration.is_some()||st.cache_worker.is_some(){return None;}
            Some((st.controls,st.selected.clone(),Arc::clone(&st.standby),st.standby_estimate))});
        let Some((c,path,controller,estimate))=data else{return};
        if (244..=247).contains(&choice){
            let v=[2,4,8,16][choice-244];
            STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.standby_estimate=v;});
            text(c.result,&format!("Smart Standby estimated peak RAM: {v} GiB. This is an admission estimate, not a memory cap."));return
        }
        if choice==241{
            let message=controller.lock().map_err(|_|"Standby controller unavailable.".to_owned())
                .and_then(|mut standby|{
                    if let Some(selected)=path.as_ref(){let _=standby.activate_tracking(selected);}
                    let mut shown=standby.observe().map(standby_text).map_err(|e|e.to_string())?;
                    let entries=standby.tracked_list().map_err(|e|e.to_string())?;
                    shown.push_str(&format!("\r\nTracked standby apps: {}/{} (select an executable to switch active tracking).",entries.len(),launchboost::standby::MAX_TRACKED_STANDBY));
                    for entry in entries{
                        shown.push_str(&format!("\r\n{}{} · {:?} · {:.1} GiB estimated remaining growth",if entry.active{"Active: "}else{"Tracked: "},entry.name,entry.status,entry.remaining_estimate_bytes as f64/1073741824.0));
                    }
                    if let Ok(resource)=standby.resources(){
                        shown.push_str(&format!("\r\nAvailable RAM: {:.1} GiB | Commit headroom {:.1} GiB.",resource.memory.available_physical_bytes as f64/1073741824.0,resource.memory.available_commit_bytes as f64/1073741824.0));
                        if let Some(process)=resource.process{shown.push_str(&format!("\r\n{}",process.display()));}
                        if resource.reserve_at_risk{shown.push_str("\r\nMemory reserve is low. Close unused apps yourself when safe; no application is closed automatically.");}
                    }
                    Ok(shown)
                });
            text(c.result,&message.unwrap_or_else(|e|e));return
        }
        if choice==242||choice==262{
            if let Ok(mut standby)=controller.lock(){
                if choice==262{standby.detach_all();text(c.result,"All Smart Standby tracking detached. No application was closed.");}
                else{
                    if let Some(selected)=path.as_ref(){
                        if !standby.activate_tracking(selected).unwrap_or(false){text(c.result,"Selected app is not tracked. Choose a tracked executable or detach all.");return;}
                    }
                    standby.detach_tracking();text(c.result,"Selected Smart Standby tracking detached. Other tracked apps and all processes remain open.");
                }
            }else{text(c.result,"Standby controller unavailable.");}return
        }
        if choice==263{
            use launchboost::readiness::Activation::*;
            let Some(path)=path else{text(c.result,"Select a tracked application first.");return};
            let result=controller.lock().map_err(|_|"Standby controller unavailable.".to_owned())
                .and_then(|mut standby|{
                    if !standby.activate_tracking(&path).map_err(|e|e.to_string())?{return Err("Selected application is not tracked.".into());}
                    standby.activate_owned_window().map_err(|e|e.to_string())
                });
            let message=match result{
                Ok(Confirmed)=>"Switched to the already-open standby window. No new launch or readiness time measured.".into(),
                Ok(RequestedNotConfirmed)=>"Windows did not confirm foreground activation. Use the existing app on the taskbar; no new launch.".into(),
                Ok(NotObserved)=>"No unique responsive titled standby window. Use the taskbar when the application is open.".into(),
                Ok(NotForeground)=>"The dashboard was no longer foreground. No forced focus change.".into(),
                Ok(NotOwned)=>"Only applications started by Smart Standby can be switched here. Use the taskbar for other apps.".into(),
                Ok(Exited)=>"The owned standby exited. Nothing restarted.".into(),
                Err(e)=>e
            };
            text(c.result,&message);return;
        }
        if choice==249{
            let(tx,rx)=mpsc::channel();
            let cancel=Arc::new(AtomicBool::new(false));let flag=Arc::clone(&cancel);
            STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.standby_worker=Some(rx);st.standby_armed=false;st.standby_cancel=Some(cancel);});
            refresh_controls();text(c.result,"Checking an owned standby window for up to two seconds (no project/readiness claim)…");
            let spawned=thread::Builder::new().name("launchboost-standby-probe".into()).spawn(move||{
                use launchboost::standby::WindowProbe::*;
                let result=controller.lock().map_err(|_|"Standby controller unavailable.".to_owned())
                    .and_then(|mut standby|{
                        if let Some(selected)=path.as_ref(){if !standby.activate_tracking(selected).map_err(|e|e.to_string())?{return Err("Select a tracked application first.".into());}}
                        standby.probe_owned_window(||flag.load(Ordering::Relaxed)).map_err(|e|e.to_string())
                    })
                    .map(|r|match r{
                        Responsive{pid,observation_ms}=>format!("PID {pid}: responsive titled window observed after {observation_ms} ms of this check. This is not launch time or document readiness."),
                        NotObserved{pid}=>format!("PID {pid}: no stable responsive window observed within the check. It may still be loading or not expose a qualifying window."),
                        Exited{pid}=>format!("PID {pid}: owned application exited. No restart."),
                        NotOwned=>"No application started by this controller is tracked. Existing apps are not probed.".into(),
                        Cancelled=>"Standby window check cancelled.".into()
                    });
                let _=tx.send(result);
            });
            if let Err(e)=spawned{
                STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.standby_worker=None;st.standby_cancel=None;});
                refresh_controls();text(c.result,&format!("Could not start window probe: {e}"));
            }
            return;
        }
        if !matches!(choice,240|243|260|261){return}
        let armed=choice==243||choice==261;
        let additional=choice==260||choice==261;
        let Some(path)=path else{text(c.result,"Select a trusted application first.");return};
        let prompt=format!("{}\r\n\r\n{}\r\n\r\nEstimated peak RAM: {estimate} GiB. {} It stays open until you close it. This is earlier preparation, not faster closed-to-ready launch.",
            if armed{"Arm one ordinary start within five minutes, once Windows is idle for at least 60 seconds with low CPU and memory load and no observed active renderer? You may cancel it."}
            else{"Start this trusted application normally now, without the launch arguments?"},path.display(),
            if additional{"This explicitly permits an additional tracked app (max three), with conservative growth reservation. Existing apps are not closed."}else{"A different tracked app requires the explicit additional option."});
        if unsafe{MessageBoxW(hwnd,wide(&prompt).as_ptr(),wide("Start Smart Standby now?").as_ptr(),0x124)}!=6{return;}
        let (tx,rx)=mpsc::channel();
        let cancel=Arc::new(AtomicBool::new(false));let flag=Arc::clone(&cancel);
        STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.standby_worker=Some(rx);st.standby_armed=armed;st.standby_cancel=Some(cancel);});
        refresh_controls();text(c.result,if armed{"Smart Standby armed once. It expires in five minutes; cancel from Cache options."}
            else{"Smart Standby: verifying memory and existing process before ordinary start…"});
        let spawned=thread::Builder::new().name("launchboost-standby".into()).spawn(move||{
            let result=(||->Result<launchboost::standby::StandbyStatus,String>{
                let expires=armed.then(||Instant::now()+Duration::from_secs(300));
                if let Some(deadline)=expires {
                    loop {
                        if flag.load(Ordering::Relaxed){return Err("Standby cancelled before starting.".into());}
                        if Instant::now()>=deadline{return Err("Standby expired without a suitable idle window; nothing started.".into());}
                        if launchboost::smart_cache::idle_ready(){break;}
                        for _ in 0..40 {
                            if flag.load(Ordering::Relaxed)||Instant::now()>=deadline{break;}
                            thread::sleep(Duration::from_millis(250));
                        }
                    }
                    if Instant::now()>=deadline{return Err("Standby expired; nothing started.".into());}
                }
                let mut standby=controller.lock().map_err(|_|"Standby controller unavailable.".to_owned())?;
                let policy=launchboost::standby::MemoryPolicy{estimated_peak_bytes:estimate*1024*1024*1024};
                // User may resume or the arm expire during path / process /
                // resource checks; check again at the existing pre-spawn
                // cancellation points. Explicit immediate starts are unchanged.
                let cancelled=||flag.load(Ordering::Relaxed)||expires.is_some_and(|deadline|Instant::now()>=deadline||!launchboost::smart_cache::idle_still());
                let result=if additional{standby.start_additional(&path,policy,cancelled)}
                    else{standby.start_cancellable(&path,policy,cancelled)};
                result.map_err(|e|e.to_string())
            })();
            let _=tx.send(result.map(standby_text));
        });
        if let Err(e)=spawned{
            STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.standby_worker=None;st.standby_armed=false;st.standby_cancel=None;});
            refresh_controls();text(c.result,&format!("Could not start standby worker: {e}"));
        }
    }
    fn poll_standby(){
        let done=STATE.with(|s|{
            let mut guard=s.borrow_mut();let st=guard.as_mut()?;
            let result=match st.standby_worker.as_ref()?.try_recv(){
                Ok(v)=>v,Err(TryRecvError::Empty)=>return None,
                Err(TryRecvError::Disconnected)=>Err("Standby worker ended without reporting.".into())
            };
            st.standby_worker=None;st.standby_armed=false;st.standby_cancel=None;
            Some((st.controls,result))
        });
        if let Some((c,result))=done {text(c.result,&result.unwrap_or_else(|e|e));refresh_controls();}
    }
    fn cancel_smart_cache()->bool{
        STATE.with(|s|s.borrow().as_ref().is_some_and(|st|{
            if let Some(flag)=&st.cache_cancel{flag.store(true,Ordering::Relaxed);}
            st.cache_worker.is_some()
        }))
    }
    fn pick_cache_profile(owner:Handle,save:bool)->Result<Option<PathBuf>,String>{
        let mut file=vec![0u16;32768];
        let filter=wide("Smart Cache profile (*.lb-cache)\0*.lb-cache\0\0");
        let title=wide(if save{"Save a new private Smart Cache profile"}else{"Open a trusted local Smart Cache profile"});
        let ext=wide("lb-cache");
        if save{let name=wide("launchboost.lb-cache");file[..name.len()].copy_from_slice(&name);}
        let mut ofn:OpenFileName=unsafe{zeroed()};
        ofn.size=size_of::<OpenFileName>() as u32;ofn.owner=owner;ofn.filter=filter.as_ptr();
        ofn.filter_index=1;ofn.file=file.as_mut_ptr();ofn.max_file=file.len() as u32;ofn.title=title.as_ptr();
        ofn.flags=0x00080000|0x00000800|0x00000008|0x00000004;
        if save{ofn.default_ext=ext.as_ptr();}else{ofn.flags|=0x00001000;}
        if unsafe{if save{GetSaveFileNameW(&mut ofn)}else{GetOpenFileNameW(&mut ofn)}}!=0{
            let end=file.iter().position(|v|*v==0).unwrap_or(file.len());
            return Ok(Some(PathBuf::from(OsString::from_wide(&file[..end]))));
        }
        let error=unsafe{CommDlgExtendedError()};
        if error==0{Ok(None)}else{Err(format!("Profile file picker failed ({error})."))}
    }
    fn smart_cache_action(hwnd:Handle,choice:usize){
        let data=STATE.with(|s|{let guard=s.borrow();let st=guard.as_ref()?;
            if st.worker.is_some()||st.standby_worker.is_some()||st.calibration.is_some(){return None;}
            Some((st.controls,st.selected.clone()?,Arc::clone(&st.standby),st.smart_profile.clone(),st.cache_worker.is_some()))});
        let Some((c,exe,standby,profile,busy))=data else{return};
        if choice==252{cancel_smart_cache();text(c.result,"Smart Cache: cancellation requested; any current bounded read will stop cooperatively.");return}
        if busy{return}
        if choice==253{
            STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.smart_profile=None;});
            text(c.result,"Smart Cache: in-memory session profile forgotten. No files deleted.");return
        }
        if choice==254{
            let Some((profile_exe,_,profile))=profile else{return};
            if profile_exe!=exe{text(c.result,"Select a matching profile first.");return}
            match pick_cache_profile(hwnd,true){
                Ok(Some(path))=>match launchboost::smart_cache::save_local(&profile,&path){
                    Ok(())=>text(c.result,"Smart Cache: saved a new private profile. It contains installation paths; do not share publicly."),
                    Err(e)=>text(c.result,&format!("Profile not saved: {e}")),
                },
                Ok(None)=>{},Err(e)=>text(c.result,&e)
            }
            return
        }
        let (tx,rx)=mpsc::channel();
        let cancel=Arc::new(AtomicBool::new(false));
        let flag=Arc::clone(&cancel);
        let work:Box<dyn FnOnce()->Result<CacheWork,String>+Send>=if choice==250||choice==258{
            let series=choice==258;
            let Some(root)=exe.parent().map(PathBuf::from)else{return};
            let prompt=format!("Observe currently mapped application modules from the exact selected standby process, only inside this installation folder?\r\n\r\n{}\r\n\r\n{} This is a private in-memory profile, not a startup critical-path trace. No files or processes will be modified.",root.display(),if series{"Four bounded snapshots, first-observed order."}else{"Single module snapshot."});
            if unsafe{MessageBoxW(hwnd,wide(&prompt).as_ptr(),wide("Learn Smart Cache?").as_ptr(),0x124)}!=6{return;}
            Box::new(move||{
                use launchboost::standby::StandbyStatus::*;
                let status={
                    let mut tracked=standby.lock().map_err(|_|"Standby unavailable.".to_owned())?;
                    if !tracked.activate_tracking(&exe).map_err(|e|e.to_string())?{return Err("Selected executable is not tracked. Start it explicitly in Smart Standby first.".into());}
                    tracked.observe().map_err(|e|e.to_string())?
                };
                let pid=match status {Started{pid}|AlreadyRunning{pid}=>pid,_=>return Err("Start the selected app with Smart Standby and wait until it is ready, then learn.".into())};
                if flag.load(Ordering::Relaxed){return Ok(CacheWork::Stopped("Smart Cache learning cancelled.".into()));}
                let observed=if series{
                    launchboost::smart_cache::observe_module_series(&root,&exe,pid,4,||flag.load(Ordering::Relaxed))
                }else{launchboost::smart_cache::observe_modules(&root,&exe,pid)}.map_err(|e|e.to_string())?;
                let profile=launchboost::smart_cache::learn(&root,&exe,&observed).map_err(|e|e.to_string())?;
                Ok(CacheWork::Learned{exe,root,profile})
            })
        }else if choice==255{
            let Some(root)=exe.parent().map(PathBuf::from)else{return};
            let file=match pick_cache_profile(hwnd,false){Ok(Some(path))=>path,Ok(None)=>return,Err(e)=>{text(c.result,&e);return}};
            let question=format!("Load a trusted local module profile only for this selected installation?\r\n\r\n{}",root.display());
            if unsafe{MessageBoxW(hwnd,wide(&question).as_ptr(),wide("Load matching Smart Cache profile?").as_ptr(),0x124)}!=6{return;}
            Box::new(move||{
                let profile=launchboost::smart_cache::load_local(&file,&root).map_err(|e|e.to_string())?;
                if !launchboost::smart_cache::matches_executable(&profile,&root,&exe).map_err(|e|e.to_string())?{
                    return Err("The profile was learned for a different executable.".into());
                }
                Ok(CacheWork::Learned{exe,root,profile})
            })
        }else if choice==251||choice==257{
            let Some((profile_exe,root,profile))=profile else{return};
            if profile_exe!=exe{text(c.result,"Select or learn a matching Smart Cache profile first.");return}
            let strategy=if choice==257{launchboost::smart_cache::Strategy::Coverage}else{launchboost::smart_cache::Strategy::Sequential};
            let prompt=format!("Arm a single bounded cache preparation when Windows is idle for at least 60 seconds?\r\nStrategy: {}. Coverage spreads the byte budget over observed modules; no speedup is established. Expires after five minutes, reads at most 32 MiB for up to five seconds, checks CPU, memory and recognized render activity, and never starts the app.",strategy.label());
            if unsafe{MessageBoxW(hwnd,wide(&prompt).as_ptr(),wide("Arm Smart Cache once?").as_ptr(),0x124)}!=6{return;}
            Box::new(move||{
                use launchboost::smart_cache::{self,Stop};
                let started=Instant::now();
                while started.elapsed()<Duration::from_secs(300) {
                    if flag.load(Ordering::Relaxed){return Ok(CacheWork::Stopped("Smart Cache cancelled before preparation.".into()));}
                    let remaining=Duration::from_secs(300).saturating_sub(started.elapsed()).min(Duration::from_secs(5));
                    const BUDGET:u64=32*smart_cache::MIB;
                    let headroom=||standby.lock().ok().and_then(|mut s|s.cache_headroom(BUDGET).ok()).unwrap_or(false);
                    if !headroom(){
                        // Existing standby apps may still grow. No file
                        // preparation takes place until the joint reserve is safe.
                        for _ in 0..40 {
                            if flag.load(Ordering::Relaxed)||started.elapsed()>=Duration::from_secs(300){break;}
                            thread::sleep(Duration::from_millis(250));
                        }
                        continue;
                    }
                    let mut admission=gui_model::JointCacheAdmission::new();
                    // User cancellation is checked first. Joint standby
                    // growth is sampled afresh at actual read boundaries,
                    // not merely on the coarser normal 250ms cadence.
                    let report=smart_cache::prepare_with_resource_guard(&profile,&root,BUDGET,remaining,strategy,|force|{
                        if flag.load(Ordering::Relaxed){return true;}
                        !admission.check(Instant::now(),force,&headroom)
                    }).map_err(|e|e.to_string())?;
                    if !flag.load(Ordering::Relaxed)&&!admission.last_allowed(){return Ok(CacheWork::Stopped(format!("Smart Cache stopped on standby memory reserve; read {:.2} MiB in {} file(s). No app was closed.",report.bytes as f64/1048576.0,report.files)));}
                    if report.stop!=Stop::Busy || report.bytes>0 {return Ok(CacheWork::Warmed(report));}
                    // Short interruptible waits, no spin and no repeated data
                    // reads if the first preparation is partially completed.
                    for _ in 0..40 {
                        if flag.load(Ordering::Relaxed)||started.elapsed()>=Duration::from_secs(300){break;}
                        thread::sleep(Duration::from_millis(250));
                    }
                }
                Ok(CacheWork::Stopped("Smart Cache: no suitable idle window before the five-minute expiry.".into()))
            })
        }else{return};
        STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.cache_worker=Some(rx);st.cache_cancel=Some(cancel);});
        refresh_controls();
        text(c.result,if choice==250||choice==258{"Smart Cache: observing selected installation modules…"}else if choice==255{"Smart Cache: verifying the selected local profile…"}else{"Smart Cache armed once. You can continue working; it waits for an idle/low-load window, or cancel from Cache options."});
        if let Err(e)=thread::Builder::new().name("launchboost-smart-cache".into()).spawn(move||{let _=tx.send(work());}){
            STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.cache_worker=None;st.cache_cancel=None;});
            refresh_controls();text(c.result,&format!("Smart Cache worker could not start: {e}"));
        }
    }
    fn poll_smart_cache(){
        let done=STATE.with(|s|{
            let mut guard=s.borrow_mut();let st=guard.as_mut()?;
            let result=match st.cache_worker.as_ref()?.try_recv(){Ok(v)=>v,Err(TryRecvError::Empty)=>return None,Err(TryRecvError::Disconnected)=>Err("Smart Cache worker ended without reporting.".into())};
            st.cache_worker=None;
            let cancelled=st.cache_cancel.take().is_some_and(|flag|flag.load(Ordering::Relaxed));
            let message=match result{
                Ok(CacheWork::Learned{exe,root,profile}) if !cancelled&&st.selected.as_ref()==Some(&exe)=>{
                    let count=profile.file_count();st.smart_profile=Some((exe,root,profile));
                    format!("Smart Cache learned {count} mapped files within the approved installation. No startup acceleration measured.")
                },
                Ok(CacheWork::Learned{..})=>"Smart Cache: selection changed or cancelled; profile discarded.".into(),
                Ok(CacheWork::Warmed(r))=>format!("Smart Cache ({}): {:?}; {:.2} MiB in {} file(s), {:.0} ms. No launch or guaranteed speedup.",r.strategy.label(),r.stop,r.bytes as f64/1048576.0,r.files,r.elapsed.as_secs_f64()*1000.0),
                Ok(CacheWork::Stopped(message))=>message,
                Err(e)=>format!("Smart Cache stopped safely: {e}"),
            };
            // Do not replace an in-progress calibration/launch result.
            if st.worker.is_some()||st.standby_worker.is_some()||st.calibration.is_some(){None}else{Some((st.controls,message))}
        });
        if let Some((c,message))=done{refresh_controls();text(c.result,&message);}
    }
    fn current_calibration_identity()->Option<u64>{
        let info=STATE.with(|s|{let guard=s.borrow();let st=guard.as_ref()?; st.calibration.as_ref()?;Some((st.controls,st.selected.clone()?,st.calibration_window))});
        let (c,path,window_mode)=info?;
        let req=request(c,path,Action::Measure,window_mode,None).ok()?;
        req.calibration_identity().ok()
    }
    fn save_calibration(owner:Handle,test_path:Option<PathBuf>)->bool{
        let ready=STATE.with(|s|{let guard=s.borrow();let st=guard.as_ref()?;if st.worker.is_some(){return None}st.calibration.as_ref()?.decision()?;Some(st.controls)});
        let Some(c)=ready else{return false};
        let evidence=match test_path{Some(path)=>path,None=>match pick(owner,false,true){Ok(Some(p))=>p,Ok(None)=>return false,Err(e)=>{text(c.result,&e);return false}}};
        if !evidence.is_absolute()||!evidence.extension().and_then(|v|v.to_str()).is_some_and(|v|v.eq_ignore_ascii_case("csv")){
            text(c.result,"Choose a new absolute .csv path.");return false;
        }
        let policy=evidence.with_extension("policy");
        let identity=current_calibration_identity();
        let result=STATE.with(|s|{
            let mut guard=s.borrow_mut();let st=guard.as_mut().unwrap();let cal=st.calibration.as_mut().unwrap();
            if let Err(e)=cal.verify_identity(identity){return Err(e.to_owned());}
            cal.save_profile(&evidence,&policy,identity).map_err(|e|e.to_string())
        });
        match result{
            Ok(d)=>{
                STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.profile=Some(policy);st.calibration=None;});
                refresh_controls();text(c.progress,"Saved 8 pairs and policy");
                text(c.result,&format!("Evidence and policy saved.\r\n{}\r\nSelect Launch profile to use this decision. It falls back safely if the settings or files change.",
                    if d.enable{"Preparation enabled by calibration."}else{"No meaningful benefit: the saved policy selects normal launch."}));true
            },
            Err(e)=>{refresh_controls();text(c.result,&format!("Not saved: {e}. If a CSV was written, no new policy is usable unless saving succeeded."));false}
        }
    }
    fn choose_profile(owner:Handle){
        let controls=STATE.with(|s|s.borrow().as_ref().filter(|st|st.worker.is_none()&&st.calibration.is_none()&&st.selected.is_some()).map(|st|st.controls));
        if let Some(c)=controls{
            match pick(owner,true,false){
                Ok(Some(p))=>{STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.profile=Some(p);});refresh_controls();text(c.result,"Profile selected. Launch profile checks the current application and configuration before preparing.");},
                Ok(None)=>{},Err(e)=>text(c.result,&e),
            }
        }
    }
    fn launch(action:Action,guided:bool) {
        if cancel_standby_arm(){if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)){text(c.result,"Pending standby cancelled; launch again after cancellation is acknowledged.");}return}
        if cancel_smart_cache(){if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)){text(c.result,"Pending Smart Cache cancelled; launch again after cancellation is acknowledged.");}return}
        let info=STATE.with(|s|{
            let guard=s.borrow();let st=guard.as_ref()?;
            if st.worker.is_some()||st.standby_worker.is_some(){return None}
            if guided {
                if st.calibration.as_ref().and_then(GuidedCalibration::next_action)!=Some(action){return None}
            } else if st.calibration.is_some(){return None}
            Some((st.controls,st.selected.clone()?,if guided{Some(st.calibration_window)}else{None},st.profile.clone(),st.learning))
        });
        let Some((c,path,frozen_window,mut profile,learning))=info else{return};
        let window_mode=frozen_window.unwrap_or_else(||STATE.with(|s|!s.borrow().as_ref().unwrap().exit_mode));
        let mut actual_action=action;
        let mut learning_note=None;
        if action==Action::Adaptive && profile.is_none() && learning {
            let identity=request(c,path.clone(),Action::Measure,window_mode,None).and_then(|r|r.calibration_identity());
            let found=identity.ok().and_then(|id|launchboost::learning::Bank::local().ok()?.lookup(id).ok().flatten());
            if let Some(record)=found {
                profile=Some(record.policy);
                learning_note=Some(if record.decision.enable{"Auto Learn: matching completed trials support preparation."}
                    else{"Auto Learn: matching trials select normal launch."}.to_owned());
            } else {
                actual_action=Action::Measure;
                learning_note=Some("Auto Learn: no complete recent matching evidence; normal launch.".to_owned());
            }
        }
        let config=match request(c,path,actual_action,window_mode,profile).and_then(Request::config){Ok(v)=>v,Err(e)=>{text(c.result,&e);return;}};
        let config=if guided&&window_mode{config.with_closed_preflight()}else{config};
        if guided {
            let current=current_calibration_identity();
            let verified=STATE.with(|s|s.borrow_mut().as_mut().unwrap().calibration.as_mut().unwrap().verify_identity(current));
            if let Err(e)=verified{refresh_controls();text(c.result,e);return;}
        }
        let (tx,rx)=mpsc::channel();
        STATE.with(|s|{if let Some(st)=s.borrow_mut().as_mut(){st.worker=Some(rx);st.worker_learning=learning_note;}});
        refresh_controls();
        text(c.result,match action{Action::Measure=>"Measuring normal launch…",Action::PrepareAndLaunch=>"Preparing cache and measuring launch…",Action::PrepareOnly=>"Preparing selected file without launching…",Action::Adaptive=>"Checking profile and measuring launch…"});
        // Only the guided path samples CPU before the timed region. The
        // explicit synthetic GUI fixture supplies a fixed activity sample
        // to test the UI state machine deterministically, not performance.
        let fixture=STATE.with(|s|s.borrow().as_ref().is_some_and(|st|st.guided_test_marker.is_some()));
        if guided{text(c.result,"Observing pre-launch CPU load, then measuring the selected trial…");}
        // The UI never waits on target processes; the engine never terminates them.
        match thread::Builder::new().name("launchboost-worker".into()).spawn(move||{
            let load=if guided {
                let Some(v)=(if fixture{Some(0.0)}else{launchboost::live::guided_prelaunch_cpu()})else{
                    let _=tx.send(Err("Could not verify pre-launch system CPU activity. No app was started; retry the trial.".into()));return;
                };
                Some(v)
            }else{None};
            let _=tx.send(engine::execute(config).map(|report|(report,load)));
        }){
            Ok(_)=>{},
            Err(e)=>{
                STATE.with(|s|{if let Some(st)=s.borrow_mut().as_mut(){st.worker=None;st.worker_learning=None;}});
                text(c.result,&format!("Could not start worker: {e}"));refresh_controls();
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
            Some((st.controls,st.self_test,st.asset_test,result,st.worker_learning.take()))
        });
        if let Some((c,self_test,asset_test,result,learning_note))=completed {
            let (result,prelaunch_load)=match result{Ok((report,load))=>(Ok(report),load),Err(e)=>(Err(e),None)};
            let responsive_test=STATE.with(|s|s.borrow().as_ref().is_some_and(|st|st.responsive_mode));
            let test_pass=result.as_ref().map(|r|match self_test {
                Some(Action::PrepareOnly)=>r.launch_elapsed.is_none()&&r.warm_requested&&matches!(r.status,engine::LaunchStatus::Prepared|engine::LaunchStatus::NoFilesPrepared)&&(!asset_test||(r.warm.files>=2&&r.warm.bytes>=1024*1024)),
                Some(Action::Measure)=>r.status==(if responsive_test{engine::LaunchStatus::ResponsiveWindow}else{engine::LaunchStatus::FirstVisibleWindow})&&r.launch_elapsed.is_some()&&!r.warm_requested,
                Some(Action::PrepareAndLaunch)=>r.status==engine::LaunchStatus::FirstVisibleWindow&&r.launch_elapsed.is_some()&&r.warm_requested,
                Some(Action::Adaptive)=>r.status==engine::LaunchStatus::FirstVisibleWindow&&r.launch_elapsed.is_some()&&r.adaptive,
                None=>false,
            }).unwrap_or(false);
            let mut message=result.as_ref().map(gui_model::summary).unwrap_or_else(|e|e.clone());
            if let Some(note)=learning_note {message.push_str(&format!("\r\n{note}"));}
            if let Some(load)=prelaunch_load{message.push_str(&format!("\r\nPre-launch CPU: {load:.1}% (outside measured time)."));}
            let current_identity=current_calibration_identity();
            let calibrated=STATE.with(|s|{
                let mut guard=s.borrow_mut();let st=guard.as_mut()?;
                let cal=st.calibration.as_mut()?;
                let feedback=match &result {
                    Ok(r)=>cal.record_observed(r,current_identity,prelaunch_load).err().map(str::to_owned),
                    Err(e)=>Some(e.clone()),
                };
                st.series=cal.measured_pairs().to_vec();
                let learned=if st.learning && feedback.is_none() && cal.decision().is_some() {
                    Some(match launchboost::learning::Bank::local().and_then(|bank|bank.learn(cal,current_identity)) {
                        Ok(record)=>format!("Auto Learn: saved local evidence; {}.",if record.decision.enable{"preparation recommended"}else{"normal launch recommended"}),
                        Err(e)=>format!("Auto Learn: could not safely save evidence ({e})."),
                    })
                }else{None};
                Some((format!("{} / {} pairs",cal.completed_pairs(),cal.target_pairs()),calibration_summary(cal),feedback,learned))
            });
            let guided_failed=STATE.with(|s|s.borrow().as_ref().map(|st|st.guided_test_marker.is_some()).unwrap_or(false))&&
                calibrated.as_ref().map(|(_,_,feedback,_)|feedback.is_some()).unwrap_or(true);
            if guided_failed{unsafe{PostQuitMessage(1);}}
            if let Some((progress,summary,feedback,learned))=calibrated{
                if let Some(error)=feedback{message.push_str(&format!("\r\n{error}"));}
                message.push_str(&format!("\r\n\r\n{summary}"));
                if let Some(note)=learned{message.push_str(&format!("\r\n{note}"));}
                text(c.progress,&progress);
            }
            text(c.result,&message);refresh_controls();
            if let Some(action)=self_test {
                // Verify the actual visible result control and re-enabled actions.
                let shown=get_text(c.result);
                let ui_ok=shown.contains("Total:") && (shown.contains("Launch: Not measured")== (action==Action::PrepareOnly)) && (action!=Action::Adaptive||shown.contains("Profile:")) &&
                    [c.measure,c.warm,c.prepare,c.browse].iter().all(|h|unsafe{IsWindowEnabled(*h)}!=0);
                unsafe{KillTimer(hwnd,1);PostQuitMessage(if test_pass&&ui_ok{0}else{1});}
            }
        } else {
            let expired=STATE.with(|s|s.borrow().as_ref().map(|st|
                (st.self_test.is_some()&&st.test_start.elapsed()>Duration::from_secs(15)) ||
                (st.guided_test_marker.is_some()&&st.test_start.elapsed()>Duration::from_secs(90))).unwrap_or(false));
            if expired {unsafe{PostQuitMessage(1);}return;}
            // Only the explicit CI fixture mode advances automatically after the
            // fixture's natural completion marker. Production mode never does.
            let advance=STATE.with(|s|{
                let guard=s.borrow();let st=guard.as_ref()?;
                if st.worker.is_some(){return None;}
                let marker=st.guided_test_marker.as_ref()?;
                let cal=st.calibration.as_ref()?;
                let count=std::fs::read_to_string(marker).ok()?.lines().filter(|x|*x=="done").count();
                if count!=cal.trial_count(){return None;}
                // Fixture writes its marker just before returning; do not
                // race the actual process exit during closed preflight.
                if !cal.decision().is_some()&&st.selected.as_ref().is_some_and(|p|!launchboost::standby::verify_closed(p).unwrap_or(false)){return None;}
                Some((st.controls,cal.decision().is_some()))
            });
            if let Some((c,done))=advance{
                if done{
                    let evidence=STATE.with(|s|s.borrow().as_ref().unwrap().selected.as_ref().unwrap().with_extension("csv"));
                    let ok=get_text(c.result).contains("Calibration complete")&&save_calibration(hwnd,Some(evidence));
                    let preview=STATE.with(|s|s.borrow().as_ref().map(|st|st.guided_preview).unwrap_or(false));
                    if ok&&preview{
                        unsafe{SendMessageW(c.exit,BM_CLICK,0,0);}
                        let previous=STATE.with(|s|s.borrow().as_ref().is_some_and(|st|st.series.len()==8&&st.series_stale&&st.series_context.as_ref().is_some_and(|ctx|ctx.window_mode)));
                        unsafe{SendMessageW(c.exit,BM_CLICK,0,0);SendMessageW(c.exit,BM_CLICK,0,0);}
                        let restored=STATE.with(|s|s.borrow().as_ref().is_some_and(|st|st.series.len()==8&&!st.series_stale&&st.series_context.as_ref().is_some_and(|ctx|ctx.window_mode)));
                        let learning_test=STATE.with(|s|s.borrow().as_ref().is_some_and(|st|st.learning));
                        let history_ok=if learning_test{
                            unsafe{SendMessageW(hwnd,WM_COMMAND,118,0);}
                            let shown=get_text(c.result);
                            let report_ok=shown.contains("Performance Dashboard")&&shown.contains("Live monitor:")&&shown.contains("Normal ")&&shown.contains("Median paired saving");
                            unsafe{SendMessageW(c.result,0x00b6,0,2);} // EM_LINESCROLL
                            let can_scroll=unsafe{SendMessageW(c.result,0x00ce,0,0)}>0; // EM_GETFIRSTVISIBLELINE
                            unsafe{SendMessageW(c.result,0x00b6,0,-1000);}
                            report_ok&&can_scroll
                        }else{true};
                        if previous&&restored&&history_ok{STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.guided_test_marker=None;});}
                        else{unsafe{PostQuitMessage(1);}}
                    }
                    else{unsafe{PostQuitMessage(if ok{0}else{1});}}
                }
                else{unsafe{SendMessageW(c.next,BM_CLICK,0,0);}}
            }
        }
    }
    fn paint_surface(dc:Handle,texture:&[u32],rect:&Rect,x:i32,y:i32,w:i32,h:i32){
        let info=BitmapInfo{size:size_of::<BitmapInfo>() as u32,width:glass::TEX_W as i32,height:-(glass::TEX_H as i32),planes:1,bit_count:32,compression:0,size_image:0,xppm:0,yppm:0,used:0,important:0};
        unsafe{let saved=SaveDC(dc);if saved==0{return}IntersectClipRect(dc,rect.left,rect.top,rect.right,rect.bottom);SetStretchBltMode(dc,4);
            StretchDIBits(dc,x,y,w,h,0,0,glass::TEX_W as i32,glass::TEX_H as i32,texture.as_ptr().cast(),&info,0,0x00cc0020);
            RestoreDC(dc,saved);}
    }
    fn paint_child_background(item:&DrawItem){
        STATE.with(|s|{
            let guard=s.borrow();
            let Some(st)=guard.as_ref()else{return};
            // Fill a stable palette first. A failed geometry or DIB operation
            // must not expose the white stock client background.
            let fallback=if st.branded&&st.header_brush!=0{st.header_brush}
                else{unsafe{GetSysColorBrush(COLOR_WINDOW)}};
            unsafe{FillRect(item.dc,&item.rect,fallback);}
            if !st.branded{return;}
            let parent=unsafe{GetParent(item.hwnd)};
            let mut window=Rect{left:0,top:0,right:0,bottom:0};
            let mut client=Rect{left:0,top:0,right:0,bottom:0};
            let mut origin=Point{x:0,y:0};
            if parent==0||unsafe{GetWindowRect(item.hwnd,&mut window)}==0
                ||unsafe{ClientToScreen(parent,&mut origin)}==0
                ||unsafe{GetClientRect(parent,&mut client)}==0{return;}
            paint_surface(item.dc,&st.texture,&item.rect,item.rect.left-(window.left-origin.x),
                item.rect.top-(window.top-origin.y),client.right,client.bottom);
        });
    }
    fn draw_label(dc:Handle,rect:Rect,label:&str,color:u32,format:u32){
        let mut r=rect;let w=wide(label);
        unsafe{SetTextColor(dc,color);SetBkMode(dc,1);DrawTextW(dc,w.as_ptr(),-1,&mut r,format|0x800);}
    }
    fn line(dc:Handle,a:(i32,i32),b:(i32,i32),color:u32,width:i32){
        unsafe{let pen=CreatePen(0,width.max(1),color);if pen==0{return}let previous=SelectObject(dc,pen);
            MoveToEx(dc,a.0,a.1,null_mut());LineTo(dc,b.0,b.1);SelectObject(dc,previous);DeleteObject(pen);}
    }
    fn rounded(dc:Handle,r:&Rect,fill:u32,edge:u32,radius:i32){
        unsafe{let b=CreateSolidBrush(fill);let p=CreatePen(0,1,edge);if b==0||p==0{if b!=0{DeleteObject(b);}if p!=0{DeleteObject(p);}return}
            let ob=SelectObject(dc,b);let op=SelectObject(dc,p);RoundRect(dc,r.left,r.top,r.right,r.bottom,radius,radius);
            SelectObject(dc,ob);SelectObject(dc,op);DeleteObject(b);DeleteObject(p);}
    }
    fn glass_button(dc:Handle,r:&Rect,base:u32,edge:u32,radius:i32){
        let tint=|strength:u32| {
            let channel=|shift:u32|{let x=(base>>shift)&255;(x+(255-x)*strength/100).min(255)};
            rgb(channel(0),channel(8),channel(16))
        };
        unsafe{
            let region=CreateRoundRectRgn(r.left,r.top,r.right,r.bottom,radius,radius);
            let saved=SaveDC(dc);
            if region==0||saved==0{if region!=0{DeleteObject(region);}if saved!=0{RestoreDC(dc,saved);}rounded(dc,r,base,edge,radius);return}
            ExtSelectClipRgn(dc,region,1);DeleteObject(region);
            for i in 0..12 {
                let t=r.top+(r.bottom-r.top)*i/12;let b=r.top+(r.bottom-r.top)*(i+1)/12;
                let strength=if i==0 {18} else {(12-i) as u32};
                let brush=CreateSolidBrush(tint(strength));if brush!=0{FillRect(dc,&Rect{left:r.left,top:t,right:r.right,bottom:b},brush);DeleteObject(brush);}
            }
            RestoreDC(dc,saved);
            let pen=CreatePen(0,1,edge);if pen!=0{let oldpen=SelectObject(dc,pen);let oldbrush=SelectObject(dc,GetStockObject(5));RoundRect(dc,r.left,r.top,r.right,r.bottom,radius,radius);SelectObject(dc,oldbrush);SelectObject(dc,oldpen);DeleteObject(pen);}
        }
    }
    fn draw_chart(item:&DrawItem,series:&[Pair],context:Option<&MeasurementContext>,stale:bool,active:bool,branded:bool,font:Handle,title_font:Handle){
        let dc=item.dc;let r=&item.rect;let w=r.right-r.left;let h=r.bottom-r.top;
        let (bg,ink,muted,grid,c1,c2)=if branded{(DARK,INK,MUTED,rgb(72,96,128),CYAN,VIOLET)}else{
            unsafe{(GetSysColor(COLOR_WINDOW),GetSysColor(COLOR_WINDOWTEXT),GetSysColor(COLOR_WINDOWTEXT),GetSysColor(16),GetSysColor(COLOR_WINDOWTEXT),GetSysColor(13))}};
        if !branded { rounded(dc,r,bg,grid,12); }
        let old=unsafe{SelectObject(dc,font)};
        let left=r.left+w/3;let right=r.right-w/30;let top=r.top+h/5;let bottom=r.bottom-h/5;
        let ring_cx=r.left+w/6;let ring_cy=r.top+h/2;let radius=(w/9).min(h/4);
        // Two pens per repaint, one arc for each measured pair or vacant slot.
        for filled in [false,true] {
            let color=if filled{c1}else if branded{rgb(91,121,174)}else{grid};
            unsafe {
                let pen=CreatePen(0,(radius/9).max(2),color);
                if pen==0 {continue}
                let previous=SelectObject(dc,pen);
                for i in 0..8 {
                    if (i<series.len())!=filled {continue}
                    let a=-std::f64::consts::FRAC_PI_2+i as f64*std::f64::consts::FRAC_PI_4;
                    let point=|t:f64|(ring_cx+(radius as f64*t.cos()) as i32,ring_cy+(radius as f64*t.sin()) as i32);
                    let (x1,y1)=point(a+0.70);
                    let (x2,y2)=point(a+0.08);
                    Arc(dc,ring_cx-radius,ring_cy-radius,ring_cx+radius,ring_cy+radius,x1,y1,x2,y2);
                }
                SelectObject(dc,previous);DeleteObject(pen);
            }
        }
        unsafe{SelectObject(dc,title_font);}
        draw_label(dc,Rect{left:ring_cx-radius,top:ring_cy-radius/2,right:ring_cx+radius,bottom:ring_cy+radius/10},&format!("{} / 8",series.len()),ink,0x25);
        unsafe{SelectObject(dc,font);}
        draw_label(dc,Rect{left:ring_cx-radius,top:ring_cy+radius/10,right:ring_cx+radius,bottom:ring_cy+radius/2},"PAIRS",muted,0x25);
        if let Some(context)=context{
            let label=format!("{}: {}",if active{"Run"}else{"Last"},context.readiness());
            draw_label(dc,Rect{left:r.left+3,top:r.top+4,right:left-3,bottom:r.top+23},&label,ink,0x25|0x8000);

        }
        let middle=(left+right)/2;
        let status=if stale{"Settings changed"}else if series.len()==8{"Complete"}else if active{"In progress"}else{"Not measured"};
        draw_label(dc,Rect{left:r.left,top:bottom+3,right:left,bottom:r.bottom-2},status,
            if branded {if active || series.len()==8 {CYAN}else{rgb(255,210,129)}}else{ink},0x25);
        draw_label(dc,Rect{left,top:r.top+8,right:middle,bottom:top},"● Normal total (ms)",c1,0x25);
        draw_label(dc,Rect{left:middle,top:r.top+8,right,bottom:top},"◇ Prepared total (ms)",c2,0x25);
        for k in 0..5 {
            let y=top+(bottom-top)*k/4;
            line(dc,(left,y),(right,y),grid,1);
        }
        for k in 0..8 {let x=left+(right-left)*k/7;line(dc,(x,top),(x,bottom),grid,1);}
        if series.is_empty(){
            draw_label(dc,Rect{left,top,right,bottom},"No measured pairs yet",muted,0x25);
        }else{
            let max=series.iter().flat_map(|p|[p.baseline_total,p.warm_total]).fold(0.0_f64,f64::max).max(1.0)*1.1;
            for (warm,color) in [(false,c1),(true,c2)] {
                let mut prev:Option<(i32,i32)>=None;
                for (i,p) in series.iter().enumerate() {
                    let val=if warm{p.warm_total}else{p.baseline_total};
                    let xy=(left+(right-left)*i as i32/7,bottom-((bottom-top) as f64*(val/max).clamp(0.0,1.0)) as i32);
                    if let Some(a)=prev{
                        if warm{
                            for k in [0,2,4,6]{let at=|i:i32|(a.0+(xy.0-a.0)*i/8,a.1+(xy.1-a.1)*i/8);line(dc,at(k),at(k+1),color,2);}
                        }else{line(dc,a,xy,color,2);}
                    }
                    if warm{
                        let (x,y)=xy;line(dc,(x-4,y),(x,y-4),color,1);line(dc,(x,y-4),(x+4,y),color,1);
                        line(dc,(x+4,y),(x,y+4),color,1);line(dc,(x,y+4),(x-4,y),color,1);
                    }else{line(dc,(xy.0-2,xy.1),(xy.0+3,xy.1),color,4);}
                    prev=Some(xy);
                }
            }
            draw_label(dc,Rect{left,top:bottom+5,right,bottom:r.bottom-3},&format!("0–{:.0} ms  •  total includes preparation",max),muted,0x25);
        }
        unsafe{SelectObject(dc,old);}
    }
    const ID_MIN:usize=120;
    const ID_MAX:usize=121;
    const ID_CLOSE:usize=122;
    const WM_SYSCOMMAND:u32=0x0112;
    const SC_MINIMIZE:usize=0xf020;
    const SC_MAXIMIZE:usize=0xf030;
    const SC_RESTORE:usize=0xf120;
    const SC_CLOSE:usize=0xf060;

    #[repr(C)]
    struct MonitorInfo { size:u32, screen:Rect, work:Rect, flags:u32 }
    #[link(name="user32")]
    extern "system" {
        fn IsZoomed(hwnd:Handle)->i32;
        fn IsIconic(hwnd:Handle)->i32;
        fn MonitorFromWindow(hwnd:Handle,flags:u32)->Handle;
        fn GetMonitorInfoW(monitor:Handle,info:*mut MonitorInfo)->i32;
        fn GetDlgItem(hwnd:Handle,id:i32)->Handle;
        fn GetSystemMenu(hwnd:Handle,reset:i32)->Handle;
        fn GetCursorPos(p:*mut Point)->i32;
        fn WindowFromPoint(p:Point)->Handle;
        fn PostMessageW(hwnd:Handle,msg:u32,wp:usize,lp:isize)->i32;
    }
    fn zoom_command(hwnd:Handle)->usize {
        if unsafe{IsZoomed(hwnd)}!=0 {SC_RESTORE} else {SC_MAXIMIZE}
    }
    fn window_limits(hwnd:Handle,info:&mut MinMaxInfo) {
        info.min_track=Point{x:720,y:480};
        let mut area:MonitorInfo=unsafe{zeroed()};
        area.size=size_of::<MonitorInfo>() as u32;
        // Use the work area so the custom frame never covers the taskbar.
        if unsafe{GetMonitorInfoW(MonitorFromWindow(hwnd,2),&mut area)}!=0 {
            info.max_position=Point{x:area.work.left-area.screen.left,y:area.work.top-area.screen.top};
            info.max_size=Point{x:area.work.right-area.work.left,y:area.work.bottom-area.work.top};
        }
    }
    thread_local!{static HOT:std::cell::Cell<Handle>=const{std::cell::Cell::new(0)};}
    fn caption_hover(hwnd:Handle) {
        if unsafe{IsIconic(hwnd)}!=0 {return;}
        let mut p=Point{x:0,y:0};
        if unsafe{GetCursorPos(&mut p)}==0{return;}
        let hit=unsafe{WindowFromPoint(p)};
        let next=if (ID_MIN..=ID_CLOSE).any(|id|unsafe{GetDlgItem(hwnd,id as i32)}==hit){hit}else{0};
        let prev=HOT.with(|h|h.replace(next));
        if prev!=next {
            for h in [prev,next] {if h!=0 {unsafe{InvalidateRect(h,null(),0);}}}
        }
    }
    fn draw_caption_control(item:&DrawItem,branded:bool){
        let id=item.ctl_id as usize;
        let hot=HOT.with(|h|h.get()==item.hwnd);
        let dc=item.dc;
        let r=&item.rect;
        let x=(r.left+r.right)/2;
        let y=(r.top+r.bottom)/2;
        let size=(r.right-r.left).min(r.bottom-r.top);
        let d=(size/7).max(4);
        let thickness=(size/28).max(1);
        let pressed=item.state&1!=0;
        let ink=if branded{INK}else{unsafe{GetSysColor(COLOR_WINDOWTEXT)}};
        if (hot||pressed)&&branded{
            let fill=match(id,pressed){
                (ID_CLOSE,true)=>rgb(155,36,54),(ID_CLOSE,false)=>rgb(201,44,65),
                (_,true)=>rgb(34,53,76),_=>rgb(52,73,98),
            };
            rounded(dc,r,fill,fill,(size/4).max(4));
        }
        let stroke=|a,b|line(dc,a,b,ink,thickness);
        let square=|l,t,r,b|{
            stroke((l,t),(r,t));stroke((r,t),(r,b));stroke((r,b),(l,b));stroke((l,b),(l,t));
        };
        match id {
            ID_MIN=>stroke((x-d,y),(x+d+1,y)),
            ID_MAX if unsafe{IsZoomed(GetParent(item.hwnd))}!=0=>{
                let inset=(d/2).max(2);
                square(x-d,y-d+inset,x+d-inset,y+d);
                stroke((x-d+inset,y-d+inset),(x-d+inset,y-d));
                stroke((x-d+inset,y-d),(x+d,y-d));
                stroke((x+d,y-d),(x+d,y+d-inset));
                stroke((x+d,y+d-inset),(x+d-inset,y+d-inset));
            }
            ID_MAX=>square(x-d,y-d,x+d,y+d),
            _=>{stroke((x-d,y-d),(x+d+1,y+d+1));stroke((x+d,y-d),(x-d-1,y+d+1));}
        }
        if item.state&16!=0 {unsafe{DrawFocusRect(dc,r);}}
    }
    // Native BUTTON supplies mouse, keyboard and accessibility behavior.
    // For client printing explicitly use the same caption painter as
    // WM_DRAWITEM: the stock button print path can paint a white rectangle
    // instead of forwarding its owner draw when PrintWindow captures it.
    extern "system" fn caption_subclass(hwnd:Handle,msg:u32,wp:usize,lp:isize,id:usize,_data:usize)->isize{
        const WM_PRINT:u32=0x0317;
        const WM_PRINTCLIENT:u32=0x0318;
        const WM_NCDESTROY:u32=0x0082;
        if msg==WM_NCDESTROY {
            unsafe{RemoveWindowSubclass(hwnd,caption_subclass,id);}
        }else if (msg==WM_PRINTCLIENT || (msg==WM_PRINT && lp&4!=0)) && wp!=0 {
            let mut rect=Rect{left:0,top:0,right:0,bottom:0};
            if unsafe{GetClientRect(hwnd,&mut rect)}!=0 {
                let state=unsafe{SendMessageW(hwnd,0x00f2,0,0)}; // BM_GETSTATE
                let item=DrawItem{ctl_type:4,ctl_id:id as u32,item_id:0,action:1,
                    state:(if state&4!=0{1}else{0})|(if state&8!=0{16}else{0}),
                    hwnd,dc:wp as Handle,rect,data:0};
                if draw_item(&item){return 0}
            }
        }
        unsafe{DefSubclassProc(hwnd,msg,wp,lp)}
    }
    fn draw_item(item:&DrawItem)->bool{
        // Non-chart control paint must not allocate/clone calibration data
        // or target paths, especially for frequently repainted live/caption
        // controls. Borrow chart state exclusively in the chart branch.
        let data=STATE.with(|s|s.borrow().as_ref().map(|st|(st.controls,st.branded,st.dpi,st.font,st.title_font)));
        let Some((c,branded,dpi,font,title_font))=data else{return false};
        paint_child_background(item);
        if item.ctl_type==4 && (ID_MIN..=ID_CLOSE).contains(&(item.ctl_id as usize)) {
            draw_caption_control(item,branded);
            return true;
        }
        if item.ctl_id==ID_CHART as u32 {
            STATE.with(|s|{if let Some(st)=s.borrow().as_ref(){
                draw_chart(item,&st.series,st.series_context.as_ref(),st.series_stale,st.calibration.is_some(),branded,font,title_font);
            }});
            return true
        }
        if item.ctl_type==5 {
            let is_heading=item.hwnd==c.heading;
            let old=unsafe{SelectObject(item.dc,if is_heading{title_font}else{font})};
            let ink=if branded{if item.hwnd==c.subtitle{MUTED}else if item.hwnd==c.footer_status{rgb(126,237,192)}else if item.hwnd==c.progress{rgb(255,216,151)}else{INK}}else{unsafe{GetSysColor(COLOR_WINDOWTEXT)}};
            draw_label(item.dc,Rect{left:item.rect.left,top:item.rect.top,right:item.rect.right,bottom:item.rect.bottom},&get_text(item.hwnd),ink,0x24|0x8000);
            unsafe{SelectObject(item.dc,old);}return true
        }
        if item.ctl_type!=4{return false}
        let disabled=item.state&4!=0;let pressed=item.state&1!=0;let focus=item.state&16!=0;
        let (fill,edge,ink)=if !branded {unsafe{(GetSysColor(15),GetSysColor(16),if disabled{GetSysColor(17)}else{GetSysColor(18)})}}
        else if disabled {(rgb(32,47,69),rgb(83,103,136),rgb(153,174,200))}
        else if item.hwnd==c.live && LIVE.with(|s|s.borrow().as_ref().is_some_and(|m|m.status().running)) {
            (if pressed{rgb(14,78,80)}else{rgb(13,81,95)},rgb(82,224,197),rgb(205,255,243))
        }
        else if item.hwnd==c.warm {(if pressed{rgb(18,126,169)}else{rgb(13,125,163)},CYAN,INK)}
        else if item.hwnd==c.finish {(rgb(53,36,50),rgb(153,73,81),rgb(255,173,178))}
        else {(if pressed{rgb(38,62,88)}else{rgb(55,78,110)},if item.hwnd==c.calibrate{CYAN}else{rgb(85,110,138)},INK)};
        if branded{glass_button(item.dc,&item.rect,fill,edge,(10*dpi/96).max(4));}else{rounded(item.dc,&item.rect,fill,edge,(10*dpi/96).max(4));}
        let old=unsafe{SelectObject(item.dc,font)};
        draw_label(item.dc,Rect{left:item.rect.left+3,top:item.rect.top,right:item.rect.right-3,bottom:item.rect.bottom},&get_text(item.hwnd),ink,0x25|0x8000);
        if focus&&!disabled{let r=Rect{left:item.rect.left+3,top:item.rect.top+3,right:item.rect.right-3,bottom:item.rect.bottom-3};unsafe{DrawFocusRect(item.dc,&r);}}
        unsafe{SelectObject(item.dc,old);}true
    }
    fn make_fonts(dpi:i32)->(Handle,Handle){
        let face=wide("Segoe UI");
        unsafe{(CreateFontW(-(15*dpi/96).max(9),0,0,0,400,0,0,0,1,0,0,5,0,face.as_ptr()),
            CreateFontW(-(28*dpi/96).max(16),0,0,0,600,0,0,0,1,0,0,5,0,face.as_ptr()))}
    }
    fn button_labels_fit(buttons:&[Handle])->bool{
        let font=STATE.with(|s|s.borrow().as_ref().map(|st|st.font).unwrap_or(0));
        buttons.iter().all(|&button|{
            let mut rect=Rect{left:0,top:0,right:0,bottom:0};
            if unsafe{GetClientRect(button,&mut rect)}==0{return false}
            let txt=get_wide_text(button);let dc=unsafe{GetDC(button)};if dc==0{return false}
            let mut size=Size{cx:0,cy:0};
            let old=unsafe{SelectObject(dc,font)};let ok=unsafe{GetTextExtentPoint32W(dc,txt.as_ptr(),txt.len() as i32,&mut size)}!=0;
            unsafe{SelectObject(dc,old);ReleaseDC(button,dc);}
            ok&&size.cx+6<=rect.right&&size.cy<=rect.bottom
        })
    }
    fn reflow(hwnd:Handle){
        let mut rect=Rect{left:0,top:0,right:0,bottom:0};
        if unsafe{GetClientRect(hwnd,&mut rect)}==0||rect.right<100||rect.bottom<100{return}
        let (w,h)=(rect.right,rect.bottom);
        let work=STATE.with(|s|{
            let mut g=s.borrow_mut();let st=g.as_mut()?;
            if st.client==(w,h){return None}
            let dpi=((w as i64*96/glass::WIDTH as i64).min(h as i64*96/glass::HEIGHT as i64)).clamp(45,480) as i32;
            let (mut old_font,mut old_title)=(0,0);
            if dpi!=st.dpi {
                let (f,t)=make_fonts(dpi);
                if f!=0&&t!=0 {old_font=st.font;old_title=st.title_font;st.font=f;st.title_font=t;st.dpi=dpi;}
                else{unsafe{if f!=0{DeleteObject(f);}if t!=0{DeleteObject(t);}}}
            }
            st.client=(w,h);
            Some((st.placements.clone(),st.font,st.title_font,old_font,old_title))
        });
        if let Some((placements,font,title,old_font,old_title))=work{
            for child in placements {
                let (x,y,cw,ch)=glass::scale_rect(child.rect,w,h);
                unsafe{SendMessageW(child.handle,WM_SETFONT,if child.heading{title}else{font} as usize,0);
                    MoveWindow(child.handle,x,y,cw,ch,0);InvalidateRect(child.handle,null(),1);}
            }
            update_result_scroll(unsafe{GetDlgItem(hwnd,ID_RESULT as i32)});
            unsafe{if old_font!=0{DeleteObject(old_font);}if old_title!=0{DeleteObject(old_title);}InvalidateRect(hwnd,null(),1);}
        }
    }
    thread_local! {
        static LIVE: RefCell<Option<launchboost::live::Monitor>> = RefCell::new(None);
        static LAST_LIVE: RefCell<Option<(bool,usize,u64,usize,bool)>> = RefCell::new(None);
    }
    fn live_status() {
        let stats=LIVE.with(|slot|slot.borrow().as_ref().map(|m|m.status()));
        let Some(stats)=stats else{return};
        let summary=(stats.running,stats.active,stats.boosted,stats.errors as usize,stats.render_guard);
        let previous=LAST_LIVE.with(|v|v.replace(Some(summary)));
        if previous==Some(summary) {return;}
        if previous.is_some_and(|v|v.0)&&!stats.running&&invalidate_calibration_for_live_change(){
            if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)){
                text(c.result,"Calibration cancelled because the Live Boost monitor stopped. Finish and restart; no policy was created.");
            }
        }
        if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)) {
            let label=if !stats.running {"Live Boost stopped · Retry".to_string()}
                else if stats.errors!=0 {format!("Live Boost ON · {} errors",stats.errors)}
                else if stats.render_guard {"Live Boost ON · Render guard".to_string()}
                else {format!("Live Boost ON   •   {} active   /   {} total",stats.active,stats.boosted)};
            text(c.live,&label);
            unsafe{InvalidateRect(c.live,null(),0);}
        }
    }
    fn invalidate_calibration_for_live_change()->bool {
        // Live Boost changes the CPU scheduling conditions during paired
        // measurements. Preserve the partial observations but never train
        // or save from a session whose monitoring state changed.
        let changed=STATE.with(|s|{
            let mut guard=s.borrow_mut();let Some(st)=guard.as_mut()else{return false};
            let Some(cal)=st.calibration.as_mut()else{return false};
            if cal.cancelled()||cal.decision().is_some(){return false;}
            cal.cancel();true
        });
        if changed{refresh_controls();}
        changed
    }
    fn switch_live() {
        let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)) else{return};
        let interrupted=invalidate_calibration_for_live_change();
        let notice="Calibration cancelled because Live Boost changed. Finish and restart the paired trials; no policy was created.";
        LAST_LIVE.with(|v|v.replace(None));
        let previous=LIVE.with(|slot|slot.borrow_mut().take());
        if let Some(mut monitor)=previous {
            let was_running=monitor.status().running;
            let report=monitor.stop();
            if was_running {
                text(c.live,if report.errors==0 {"Live Boost OFF   •   Enable"}else{"Live Boost OFF   •   Check errors"});
                if report.errors!=0 {text(c.result,if interrupted{"Calibration cancelled; Live Boost encountered a Windows error. Check running app priorities."}else{"Live Boost encountered a Windows error. Check the priority of running apps."});}
                else if interrupted{text(c.result,notice);}
                unsafe{InvalidateRect(c.live,null(),0);}
                return;
            }
        }
        match launchboost::live::Monitor::start() {
            Ok(m)=>{m.set_learning(STATE.with(|s|s.borrow().as_ref().is_some_and(|st|st.learning)));LIVE.with(|slot|slot.replace(Some(m)));live_status();if interrupted{text(c.result,notice);}}
            Err(e)=>{text(c.live,"Live Boost unavailable · Retry");text(c.result,&if interrupted{format!("{notice} {e}")}else{e.to_owned()});}
        }
    }
    fn dispatch(hwnd:Handle,msg:u32,wparam:usize,lparam:isize)->isize{
        match msg{
            // The whole window is client area. Keep native system commands,
            // resizing, drag and keyboard behavior without a second title bar.
            0x0083 | 0x0085 => 0, // WM_NCCALCSIZE, WM_NCPAINT
            0x0086 => 1, // WM_NCACTIVATE
            0x0084 => {
                let mut r:Rect=unsafe{zeroed()};
                if unsafe{GetWindowRect(hwnd,&mut r)}==0{return 1}
                let x=lparam as i16 as i32-r.left;
                let y=(lparam>>16) as i16 as i32-r.top;
                glass::frame_hit(x,y,r.right-r.left,r.bottom-r.top,unsafe{IsZoomed(hwnd)}!=0)
            }
            0x00a3 if wparam==2 => {
                unsafe{PostMessageW(hwnd,WM_SYSCOMMAND,zoom_command(hwnd),0);}0
            }
            0x00a5 if wparam==2 => {
                let menu=unsafe{GetSystemMenu(hwnd,0)};
                if menu!=0 {
                    let cmd=unsafe{TrackPopupMenu(menu,0x102,lparam as i16 as i32,(lparam>>16) as i16 as i32,0,hwnd,null())};
                    if cmd!=0 {unsafe{PostMessageW(hwnd,WM_SYSCOMMAND,cmd as usize,0);}}
                }
                0
            }
            WM_GETMINMAXINFO=>{
                if lparam!=0{window_limits(hwnd,unsafe{&mut *(lparam as *mut MinMaxInfo)});}
                0
            }
            WM_SIZE=>{
                // Only change the timer after UI initialization. A minimized
                // launcher doesn't need a 20Hz UI poll; the live monitor has
                // its own worker, independent of dashboard painting.
                if STATE.with(|s|s.borrow().is_some()) {
                    let interval=if wparam==1 {250}else{50};
                    // On failure the original timer (if still present) is
                    // sufficient; retry when the window changes state again.
                    let _=unsafe{SetTimer(hwnd,1,interval,0)};
                }
                if wparam!=1 {
                    reflow(hwnd);
                    let maximize=unsafe{GetDlgItem(hwnd,ID_MAX as i32)};
                    if maximize!=0 {text(maximize,if wparam==2{"Restore"}else{"Maximize"});}
                }
                0
            }
            WM_ERASEBKGND=>{
                let painted=STATE.with(|s| {
                    let guard=s.borrow();let Some(st)=guard.as_ref() else{return false};
                    let mut rect=Rect{left:0,top:0,right:0,bottom:0};
                    if unsafe{GetClientRect(hwnd,&mut rect)}==0{return false}
                    if !st.branded{unsafe{FillRect(wparam as Handle,&rect,GetSysColorBrush(COLOR_WINDOW));}return true}
                    let dc=wparam as Handle;
                    paint_surface(dc,&st.texture,&rect,0,0,rect.right,rect.bottom);
                    let (x,y,w,h)=glass::scale_rect((24,14,54,54),rect.right,rect.bottom);
                    let size=w.min(h);
                    let x=x+(w-size)/2;let y=y+(h-size)/2;
                    rounded(dc,&Rect{left:x,top:y,right:x+size,bottom:y+size},rgb(29,55,74),rgb(62,117,145),size/3);
                    let point=|(a,b):(i32,i32)|(x+a*size/54,y+b*size/54);
                    for segment in [(30,10),(15,29),(26,29),(23,44),(40,23),(28,23),(30,10)].windows(2){
                        line(dc,point(segment[0]),point(segment[1]),CYAN,(size/25).max(1));
                    }
                    true
                });
                if painted{1}else{unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)}}
            },
            WM_DRAWITEM=>{
                if lparam!=0&&draw_item(unsafe{&*(lparam as *const DrawItem)}){1}else{unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)}}
            },
            WM_CTLCOLORSTATIC|WM_CTLCOLOREDIT=>{
                let theme=STATE.with(|s|s.borrow().as_ref().map(|st|(st.controls,st.header_brush,st.branded)));
                if let Some((c,brush,branded))=theme{
                    let dc=wparam as Handle;
                    unsafe{
                        if branded&&brush!=0{
                            let edit=[c.path,c.cwd,c.arguments,c.timeout,c.profile_path,c.result].contains(&lparam);
                            SetTextColor(dc,if lparam==c.subtitle{MUTED}else if lparam==c.result{rgb(171,227,205)}else{INK});
                            if edit{SetBkColor(dc,DARK);SetBkMode(dc,2);return brush}
                            SetBkMode(dc,1);return GetStockObject(5)
                        }
                        SetTextColor(dc,GetSysColor(COLOR_WINDOWTEXT));SetBkColor(dc,GetSysColor(COLOR_WINDOW));SetBkMode(dc,2);
                        return GetSysColorBrush(COLOR_WINDOW)
                    }
                }
                unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)}
            },
            WM_COMMAND if (wparam>>16)&0xffff==0x300 => {
                let relevant=STATE.with(|s|s.borrow().as_ref().is_some_and(|st|[st.controls.cwd,st.controls.arguments,st.controls.timeout].contains(&lparam)));
                if relevant{refresh_series_context();}0
            },
            WM_COMMAND if (wparam>>16)&0xffff==0 => {
                match wparam&0xffff {
                    ID_MIN | ID_MAX | ID_CLOSE=>{
                        let command=match wparam&0xffff {ID_MIN=>SC_MINIMIZE,ID_MAX=>zoom_command(hwnd),_=>SC_CLOSE};
                        unsafe{PostMessageW(hwnd,WM_SYSCOMMAND,command,0);}
                    }
                    119=>switch_live(),
                    118=>performance_history(),
                    115=>cache_options_menu(hwnd,MenuView::Standby),
                    117=>cache_options_menu(hwnd,MenuView::SmartCache),
                    116=>{
                        // Navigate by focus only. No shortcut launches a target.
                        let target=STATE.with(|s|{
                            let guard=s.borrow();let st=guard.as_ref()?;let c=st.controls;
                            Some(if st.worker.is_some() {c.result}
                                else if let Some(cal)=&st.calibration {if cal.next_action().is_some(){c.next}else{c.save}}
                                else if st.selected.is_none(){c.browse}
                                else {c.calibrate})
                        });
                        if let Some(h)=target{unsafe{SetFocus(h);}}
                    }
                    ID_BROWSE=>{
                        if cancel_standby_arm(){if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)){text(c.result,"Pending standby cancelled; browse again after cancellation is acknowledged.");}return 0}
                        if cancel_smart_cache(){if let Some(c)=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls)){text(c.result,"Pending Smart Cache cancelled; browse again after cancellation is acknowledged.");}return 0}
                        let c=STATE.with(|s|s.borrow().as_ref().filter(|st|st.worker.is_none()&&st.calibration.is_none()).map(|st|st.controls));
                        if let Some(c)=c {
                            match pick(hwnd,false,false) {
                                Ok(Some(path))=>{
                                    selected_text(c.path,&path);
                                    STATE.with(|s|{if let Some(st)=s.borrow_mut().as_mut(){st.selected=Some(path);st.profile=None;st.preparation=PreparationOptions::default();st.smart_profile=None;}});
                                    text(c.cwd,"");text(c.arguments,"");refresh_controls();text(c.result,"Ready. Choose an action; only Measure runs without cache preparation.");
                                }
                                Ok(None)=>{},Err(e)=>text(c.result,&e),
                            }
                        }
                    }
                    ID_CACHE_OPTIONS=>cache_options_menu(hwnd,MenuView::All),
                    ID_MODE=>{let changed=STATE.with(|s|{let mut g=s.borrow_mut();let st=g.as_mut()?;if st.worker.is_some()||st.standby_worker.is_some()||st.calibration.is_some(){return None}
                        if st.exit_mode{st.exit_mode=false;st.responsive_mode=false;}else if st.responsive_mode{st.exit_mode=true;st.responsive_mode=false;}else{st.responsive_mode=true;}
                        Some((st.controls.exit,st.exit_mode,st.responsive_mode))});if let Some((h,exit,responsive))=changed{text(h,if exit{"Mode: process exit"}else if responsive{"Mode: responsive window"}else{"Mode: first visible window"});refresh_series_context();}},
                    ID_COPY=>{let c=STATE.with(|s|s.borrow().as_ref().map(|st|st.controls));if let Some(c)=c{unsafe{SendMessageW(c.result,0x00b1,0,-1);SendMessageW(c.result,0x0301,0,0);SendMessageW(c.result,0x00b1,0,0);}}},
                    ID_CLEAR=>{let c=STATE.with(|s|s.borrow().as_ref().filter(|st|st.worker.is_none()&&st.calibration.is_none()).map(|st|st.controls));if let Some(c)=c{text(c.result,"Measurement log cleared. No app is started automatically.");}},
                    ID_MEASURE=>launch(Action::Measure,false),ID_WARM=>launch(Action::PrepareAndLaunch,false),ID_PREPARE=>launch(Action::PrepareOnly,false),
                    ID_CALIBRATE=>begin_calibration(),ID_NEXT=>next_calibration(),ID_FINISH=>finish_calibration(),
                    ID_SAVE=>{save_calibration(hwnd,None);},ID_PROFILE=>choose_profile(hwnd),ID_ADAPTIVE=>launch(Action::Adaptive,false),
                    _=>return unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)},
                }
                0
            },
            WM_TIMER=>{caption_hover(hwnd);live_status();poll_standby();poll_smart_cache();tick(hwnd);0},
            WM_DESTROY=>{cancel_smart_cache();STATE.with(|s|if let Some(flag)=s.borrow().as_ref().and_then(|st|st.standby_cancel.as_ref()).cloned(){flag.store(true,Ordering::Relaxed);});unsafe{KillTimer(hwnd,1);PostQuitMessage(0);}0},
            _=>unsafe{DefWindowProcW(hwnd,msg,wparam,lparam)},
        }
    }
    extern "system" fn wndproc(hwnd:Handle,msg:u32,wparam:usize,lparam:isize)->isize {
        // Never unwind through the Win32 ABI.
        std::panic::catch_unwind(||dispatch(hwnd,msg,wparam,lparam)).unwrap_or_else(|_|{unsafe{PostQuitMessage(1);}0})
    }
    struct Layout { hwnd:Handle,instance:Handle,dpi:i32,font:Handle,title_font:Handle,placements:RefCell<Vec<Placement>> }
    impl Layout {
        fn scale(&self,n:i32)->i32{n*self.dpi/96}
        fn child(&self,class:&str,label:&str,style:u32,xywh:(i32,i32,i32,i32),id:usize,heading:bool)->Handle{
            let style=if class=="STATIC"{style|0x0d}else{style};
            let class=wide(class);let label=wide(label);let (x,y,w,h)=xywh;
            let handle=unsafe{CreateWindowExW(0,class.as_ptr(),label.as_ptr(),WS_CHILD|WS_VISIBLE|style,
                self.scale(x),self.scale(y),self.scale(w),self.scale(h),self.hwnd,id as Handle,self.instance,null_mut())};
            if handle!=0 {self.placements.borrow_mut().push(Placement{handle,rect:xywh,heading});unsafe{SendMessageW(handle,WM_SETFONT,if heading{self.title_font}else{self.font} as usize,1);}}
            handle
        }
    }
    pub fn run()->i32 {
        let args:Vec<_>=std::env::args_os().skip(1).collect();
        let asset_test=args.len()==3&&args[0]=="--self-test-assets";
        let responsive_test=args.len()==2&&args[0]=="--self-test-responsive";
        let layout_test=args.len()==1&&args[0]=="--self-test-layout";
        let guided_test=args.len()==1&&args[0]=="--self-test-guided-controls";
        let guided_learning=args.len()==2&&args[0]=="--self-test-guided-learn-preview";
        let guided_preview=(args.len()==2&&args[0]=="--self-test-guided-preview")||guided_learning;
        let standby_cache_test=args.len()==2&&args[0]=="--self-test-standby-cache";
        let guided_full_test=(args.len()==2&&args[0]=="--self-test-guided")||guided_preview;
        let (self_test,test_path)=match args.as_slice(){
            [flag] if flag=="--self-test-layout"=>(None,None),
            [flag] if flag=="--self-test-guided-controls"=>(None,std::env::current_exe().ok()),
            [flag,path] if flag=="--self-test-guided"||flag=="--self-test-guided-preview"||flag=="--self-test-guided-learn-preview"||flag=="--self-test-standby-cache"=>(None,Some(PathBuf::from(path))),
            []=>(None,None),
            [flag] if flag=="--self-test"=>(Some(Action::PrepareOnly),std::env::current_exe().ok()),
            [flag,path] if flag=="--self-test-measure"||flag=="--self-test-responsive"=>(Some(Action::Measure),Some(PathBuf::from(path))),
            [flag,path] if flag=="--self-test-warm"=>(Some(Action::PrepareAndLaunch),Some(PathBuf::from(path))),
            [flag,path,_asset] if flag=="--self-test-assets"=>(Some(Action::PrepareOnly),Some(PathBuf::from(path))),
            [flag,path,_cwd] if flag=="--self-test-settings"=>(Some(Action::Measure),Some(PathBuf::from(path))),
            [flag,path,_policy] if flag=="--self-test-profile"=>(Some(Action::Adaptive),Some(PathBuf::from(path))),
            _=>return 2,
        };
        if guided_learning && std::env::var_os("LB_GUI_SMOKE_LEARNING").as_deref()!=Some(std::ffi::OsStr::new("isolated")){return 2;}
        let guided_marker=if guided_full_test{let marker=test_path.as_ref().unwrap().with_extension("done");if marker.exists(){return 2;}Some(marker)}else{None};
        unsafe{SetProcessDPIAware();}
        let system_dpi=unsafe{GetDpiForSystem()}.clamp(96,480) as i32;
        let mut area=Rect{left:0,top:0,right:0,bottom:0};
        let dpi=if unsafe{SystemParametersInfoW(0x30,0,(&mut area as *mut Rect).cast(),0)}!=0{
            gui_model::fit_dpi(system_dpi,area.right-area.left,area.bottom-area.top)
        }else{system_dpi};
        let inst=unsafe{GetModuleHandleW(null())};
        let class=wide("LaunchBoostNativeWindow");
        let wc=WndClass{style:8,proc:Some(wndproc),cls_extra:0,wnd_extra:0,instance:inst,icon:unsafe{LoadIconW(inst,1usize as *const u16)},
            cursor:unsafe{LoadCursorW(0,32512usize as *const u16)},background:6,menu:null(),class:class.as_ptr()};
        if unsafe{RegisterClassW(&wc)}==0{return 1}
        let title=wide("LaunchBoost RS");
        let style=WS_POPUP|WS_SYSMENU|WS_MINIMIZEBOX|WS_MAXIMIZEBOX|WS_THICKFRAME|WS_CLIPCHILDREN;
        let (w,h)=(glass::WIDTH*dpi/96,glass::HEIGHT*dpi/96);
        let left=area.left+((area.right-area.left-w)/2).max(0);
        let top=area.top+((area.bottom-area.top-h)/2).max(0);
        let hwnd=unsafe{CreateWindowExW(0,class.as_ptr(),title.as_ptr(),style,
            left,top,w,h,0,0,inst,null_mut())};
        if hwnd==0{return 1}
        let (font,title_font)=make_fonts(dpi);
        let l=Layout{hwnd,instance:inst,dpi,font,title_font,placements:RefCell::new(Vec::new())};
        let heading=l.child("STATIC","LaunchBoost RS",0,(94,11,232,36),0,true);
        let subtitle=l.child("STATIC",concat!("v",env!("CARGO_PKG_VERSION"),"  •  WINDOWS LAUNCHER"),0,(96,49,239,22),0,false);
        let live=l.child("BUTTON","Live Boost OFF   •   Enable",WS_TABSTOP|11,(342,21,264,40),119,false);
        let label=l.child("STATIC","01   TARGET & EXECUTION",0,(42,115,275,24),0,false);
        let cache_options=l.child("BUTTON","Cache options",WS_TABSTOP|11,(337,111,169,28),ID_CACHE_OPTIONS,false);
        let path=l.child("EDIT","Choose a trusted executable…",WS_BORDER|WS_TABSTOP|0x0800|0x0080,(42,151,347,33),0,false);
        let browse=l.child("BUTTON","Browse…",WS_TABSTOP|11,(400,150,106,35),ID_BROWSE,false);
        let cwd_label=l.child("STATIC","Working folder",0,(42,202,132,21),0,false);
        let cwd=l.child("EDIT","",WS_BORDER|WS_TABSTOP|0x0080,(184,197,322,28),0,false);
        let args_label=l.child("STATIC","Arguments",0,(42,242,132,21),0,false);
        let arguments=l.child("EDIT","",WS_BORDER|WS_TABSTOP|0x0080,(184,237,322,28),0,false);
        let exit=l.child("BUTTON","Mode: first visible window",WS_TABSTOP|11,(42,281,264,32),ID_MODE,false);
        let timeout_label=l.child("STATIC","Timeout (s)",0,(321,287,101,22),0,false);
        let timeout=l.child("EDIT","60",WS_BORDER|WS_TABSTOP|0x0080|0x2000,(423,282,83,30),0,false);
        let measure=l.child("BUTTON","Measure normal launch",WS_TABSTOP|11,(207,339,177,45),ID_MEASURE,false);
        let warm=l.child("BUTTON","Prepare and launch",WS_TABSTOP|11,(42,339,154,45),ID_WARM,false);
        let prepare=l.child("BUTTON","Prepare only",WS_TABSTOP|11,(395,339,111,45),ID_PREPARE,false);
        let calibration_label=l.child("STATIC","02   GUIDED BENCHMARK & TELEMETRY",0,(558,115,565,24),0,false);
        let chart=l.child("STATIC","",0x0000000d,(558,151,580,258),ID_CHART,false);
        let progress=l.child("STATIC","No active calibration",0,(558,420,580,22),0,false);
        let calibrate=l.child("BUTTON","Start 8 pairs",WS_TABSTOP|11,(558,456,151,42),ID_CALIBRATE,false);
        let next=l.child("BUTTON","Next trial",WS_TABSTOP|11,(720,456,148,42),ID_NEXT,false);
        let finish=l.child("BUTTON","Cancel",WS_TABSTOP|11,(879,456,103,42),ID_FINISH,false);
        let save=l.child("BUTTON","Save CSV + policy",WS_TABSTOP|11,(993,456,145,42),ID_SAVE,false);
        let profile_label=l.child("STATIC","03   SAVED PROFILE",0,(42,428,455,22),0,false);
        let profile_path=l.child("EDIT","No saved profile selected",WS_BORDER|WS_TABSTOP|0x0800|0x0080,(42,462,209,34),0,false);
        let profile_pick=l.child("BUTTON","Choose policy",WS_TABSTOP|11,(262,461,107,36),ID_PROFILE,false);
        let adaptive=l.child("BUTTON","Launch profile",WS_TABSTOP|11,(380,461,126,36),ID_ADAPTIVE,false);
        let label_result=l.child("STATIC","04   MEASUREMENT RESULT",0,(42,544,600,24),0,false);
        let copy=l.child("BUTTON","Copy",WS_TABSTOP|11,(962,540,82,26),ID_COPY,false);
        let clear=l.child("BUTTON","Clear",WS_TABSTOP|11,(1055,540,83,26),ID_CLEAR,false);
        let result=l.child("EDIT","Select an application to begin. No app is started automatically.",WS_TABSTOP|0x0800|0x0004|0x0040|0x00200000,(42,575,1096,116),ID_RESULT,false);
        let footer=l.child("STATIC","Time includes cache preparation. Close the target manually between trials.",0,(28,716,870,20),0,false);
        let footer_status=l.child("STATIC","●  LOCAL ENGINE  /  NO INJECTION",0,(902,716,250,20),0,false);
        let standby_nav=l.child("BUTTON","Standby",WS_TABSTOP|11,(624,23,80,36),115,false);
        let calibration=l.child("BUTTON","Calibration",WS_TABSTOP|11,(708,23,98,36),116,false);
        let smart_cache_nav=l.child("BUTTON","Smart Cache",WS_TABSTOP|11,(810,23,100,36),117,false);
        let telemetry=l.child("BUTTON","Telemetry",WS_TABSTOP|11,(914,23,86,36),118,false);
        let minimize=l.child("BUTTON","Minimize",WS_TABSTOP|11,(1020,19,46,44),ID_MIN,false);
        let maximize=l.child("BUTTON","Maximize",WS_TABSTOP|11,(1070,19,46,44),ID_MAX,false);
        let close=l.child("BUTTON","Close",WS_TABSTOP|11,(1120,19,46,44),ID_CLOSE,false);
        let children=[minimize,maximize,close,standby_nav,calibration,smart_cache_nav,telemetry,heading,subtitle,live,label,cache_options,path,browse,cwd_label,cwd,args_label,arguments,exit,timeout_label,timeout,measure,warm,prepare,calibration_label,progress,calibrate,next,finish,save,profile_label,profile_path,profile_pick,adaptive,label_result,result,footer,footer_status,chart,copy,clear];
        if children.contains(&0)||((self_test.is_some()||guided_test||guided_full_test)&&!layout_fits(hwnd,&children)){
            unsafe{DestroyWindow(hwnd);if font!=0{DeleteObject(font);}if title_font!=0{DeleteObject(title_font);}}return 1
        }
        let c=Controls{live,footer_status,heading,subtitle,path,browse,measure,warm,prepare,exit,cwd,arguments,timeout,result,calibrate,next,finish,progress,save,profile_path,profile_pick,adaptive,chart,clear,cache_options,standby_nav,smart_cache_nav};
        let mut hc=HighContrast{size:size_of::<HighContrast>() as u32,flags:0,scheme:null_mut()};
        let high_contrast=unsafe{SystemParametersInfoW(0x42,hc.size,(&mut hc as *mut HighContrast).cast(),0)}==0 || hc.flags&1!=0;
        let brush=if high_contrast{0}else{unsafe{CreateSolidBrush(DARK)}};
        STATE.with(|s|*s.borrow_mut()=Some(State{controls:c,selected:None,profile:if args.len()==3&&args[0]=="--self-test-profile"{Some(PathBuf::from(&args[2]))}else{None},worker:None,calibration:None,calibration_window:true,learning:guided_learning,worker_learning:None,standby:Arc::new(Mutex::new(launchboost::standby::Standby::default())),standby_worker:None,standby_estimate:4,standby_armed:false,standby_cancel:None,smart_profile:None,cache_worker:None,cache_cancel:None,guided_test_marker:guided_marker,guided_preview,self_test,asset_test,test_start:Instant::now(),header_brush:brush,branded:!high_contrast&&brush!=0,dpi,font,title_font,texture:if high_contrast{Vec::new()}else{glass::texture()},series:Vec::new(),exit_mode:false,responsive_mode:responsive_test,placements:l.placements.into_inner(),client:(glass::WIDTH*dpi/96,glass::HEIGHT*dpi/96),preparation:PreparationOptions::default(),series_context:None,series_stale:false}));
        // A system caption remains a fully accessible native button; only
        // its explicit print path is overridden. Fail initialization if the
        // subclass cannot be installed rather than silently ship a mixed UI.
        for (handle,id) in [(minimize,ID_MIN),(maximize,ID_MAX),(close,ID_CLOSE)] {
            if unsafe{SetWindowSubclass(handle,caption_subclass,id,0)}==0 {
                unsafe{DestroyWindow(hwnd);}
                STATE.with(|s|if let Some(st)=s.borrow_mut().take(){unsafe{if st.font!=0{DeleteObject(st.font);}if st.title_font!=0{DeleteObject(st.title_font);}if st.header_brush!=0{DeleteObject(st.header_brush);}}});
                return 1
            }
        }
        if !high_contrast {
            let dark:i32=1;
            let no_border:u32=0xffff_fffe;
            let rounded:i32=2;
            unsafe {
                DwmSetWindowAttribute(hwnd,20,(&dark as *const i32).cast(),4);
                DwmSetWindowAttribute(hwnd,34,(&no_border as *const u32).cast(),4);
                DwmSetWindowAttribute(hwnd,33,(&rounded as *const i32).cast(),4);
            }
        }
        refresh_controls();
        if unsafe{SetTimer(hwnd,1,50,0)}==0{unsafe{DestroyWindow(hwnd);}return 1}
        if args.is_empty() {
            text(c.result,"Live Boost works while this window is open or minimized. Start apps and games as usual.\r\nWhen the CPU is busy, eligible new launches get temporary Above Normal priority, up to 12 seconds only under sustained CPU activity.\r\nClick Live Boost to switch it off. Cache options contains opt-in standby, learning and module cache tools.");
            switch_live();
        }
        unsafe{ShowWindow(hwnd,5);UpdateWindow(hwnd);SetFocus(browse);}
        update_result_scroll(result);
        if layout_test{
            let buttons=[live,standby_nav,calibration,smart_cache_nav,telemetry,browse,cache_options,exit,measure,warm,prepare,calibrate,next,finish,save,profile_pick,adaptive,copy,clear];
            let normal_ok=layout_fits(hwnd,&children)&&button_labels_fit(&buttons);
            unsafe{ShowWindow(hwnd,3);UpdateWindow(hwnd);}
            let max_ok=layout_fits(hwnd,&children)&&button_labels_fit(&buttons);
            unsafe{ShowWindow(hwnd,9);UpdateWindow(hwnd);}
            let restored_ok=layout_fits(hwnd,&children)&&button_labels_fit(&buttons);
            unsafe{PostQuitMessage(if normal_ok&&max_ok&&restored_ok{0}else{1});}
        }
        if standby_cache_test {
            let passed=(||->Result<(),String>{
                use launchboost::{standby::{Standby,StandbyStatus,StandbyError,MemoryPolicy,MIN_ESTIMATE_BYTES},smart_cache};
                let exe=test_path.as_ref().ok_or("missing fixture")?;
                let root=exe.parent().ok_or("missing fixture folder")?;
                let marker=exe.with_extension("done");
                if marker.exists(){return Err("existing marker".into());}
                let mut standby=Standby::default();
                let started=standby.start(exe,MemoryPolicy{estimated_peak_bytes:MIN_ESTIMATE_BYTES});
                let pid=match started {
                    Ok(StandbyStatus::Started{pid})=>pid,
                    Err(StandbyError::Admission(_))=>{
                        // Hosted memory constraints are not a functional failure;
                        // verify that no process started and report a safe skip.
                        if standby.observe().map_err(|e|e.to_string())?!=StandbyStatus::Idle{return Err("admission refusal tracked a process".into())}
                        std::fs::write(&marker,b"admission_skip").map_err(|e|e.to_string())?;
                        return Ok(());
                    },
                    Ok(other)=>return Err(format!("unexpected standby state {other:?}")),
                    Err(e)=>return Err(e.to_string()),
                };
                thread::sleep(Duration::from_millis(100));
                let observed=smart_cache::observe_modules(root,exe,pid).map_err(|e|e.to_string())?;
                let series=smart_cache::observe_module_series(root,exe,pid,3,||false).map_err(|e|e.to_string())?;
                if series.is_empty(){return Err("empty module series".into());}
                if smart_cache::observe_module_series(root,exe,pid,3,||true).is_ok(){return Err("cancelled series was accepted".into());}
                let profile=smart_cache::learn(root,exe,&observed).map_err(|e|e.to_string())?;
                if profile.file_count()==0{return Err("empty module profile".into());}
                let cancel=smart_cache::prepare_cancellable(&profile,root,1024,Duration::from_secs(1),||true).map_err(|e|e.to_string())?;
                if cancel.bytes!=0||cancel.stop!=smart_cache::Stop::Cancelled{return Err("cancellation read files".into());}
                use launchboost::standby::WindowProbe;
                if standby.probe_owned_window(||true).map_err(|e|e.to_string())?!=WindowProbe::Cancelled{return Err("cancelled window probe was not stopped".into());}
                if !matches!(standby.probe_owned_window(||false).map_err(|e|e.to_string())?,WindowProbe::Responsive{pid:observed,..} if observed==pid){
                    return Err("owned responsive window proxy not observed".into());
                }
                use launchboost::readiness::Activation;
                let activation=standby.activate_owned_window().map_err(|e|e.to_string())?;
                if !matches!(activation,Activation::Confirmed|Activation::RequestedNotConfirmed|Activation::NotForeground){
                    return Err(format!("owned window unique activation preflight: {activation:?}"));
                }
                std::fs::write(exe.with_extension("activation"),format!("{activation:?}")).map_err(|e|e.to_string())?;
                let secondary=exe.with_file_name("standby-secondary.exe");
                let secondary_marker=secondary.with_extension("done");
                let policy=MemoryPolicy{estimated_peak_bytes:MIN_ESTIMATE_BYTES};
                if !matches!(standby.start(&secondary,policy),Err(StandbyError::Busy{..})){
                    return Err("ordinary standby start did not refuse another app".into());
                }
                let secondary_started=match standby.start_additional(&secondary,policy,||false){
                    Ok(StandbyStatus::Started{pid:other}) if other!=pid=>{
                        if standby.tracked_list().map_err(|e|e.to_string())?.len()!=2{return Err("additional app not tracked".into());}
                        if !standby.activate_tracking(exe).map_err(|e|e.to_string())?
                            ||!matches!(standby.observe().map_err(|e|e.to_string())?,StandbyStatus::Started{pid:observed} if observed==pid){
                            return Err("original standby lost during add".into());
                        }
                        if !matches!(standby.start_additional(&secondary,policy,||false).map_err(|e|e.to_string())?,StandbyStatus::Started{pid:observed} if observed==other){
                            return Err("duplicate standby start did not reuse target".into());
                        }
                        if standby.tracked_list().map_err(|e|e.to_string())?.len()!=2{return Err("duplicate standby slot".into());}
                        true
                    },
                    Err(StandbyError::Admission(_))=>{
                        if standby.tracked_list().map_err(|e|e.to_string())?.len()!=1{return Err("failed admission altered original slot".into());}
                        std::fs::write(&secondary_marker,b"admission_skip").map_err(|e|e.to_string())?;
                        false
                    },
                    Ok(other)=>return Err(format!("unexpected additional standby state {other:?}")),
                    Err(e)=>return Err(e.to_string()),
                };
                // Both owned fixtures finish naturally; do not terminate
                // either process to make the test pass.
                let mut expected=vec![(exe.clone(),marker.clone())];
                if secondary_started{expected.push((secondary,secondary_marker));}
                for (target,done) in expected{
                    if !standby.activate_tracking(&target).map_err(|e|e.to_string())?{return Err("tracked fixture unavailable".into());}
                    let until=Instant::now()+Duration::from_secs(12);
                    loop{
                        if Instant::now()>=until{return Err("fixture did not exit naturally".into());}
                        match standby.observe().map_err(|e|e.to_string())?{
                            StandbyStatus::Exited{code:Some(0),..}=>{
                                if std::fs::read_to_string(&done).map_err(|e|e.to_string())?.trim()!="done"{return Err("fixture completion marker missing".into());}
                                standby.detach_tracking();
                                // Detaching active must promote a remaining
                                // tracked process, not leave an empty active slot.
                                let entries=standby.tracked_list().map_err(|e|e.to_string())?;
                                if !entries.is_empty()&&!entries.iter().any(|entry|entry.active){return Err("remaining standby was not promoted".into());}
                                break
                            }
                            StandbyStatus::Exited{..}=>return Err("fixture exited unexpectedly".into()),
                            _=>thread::sleep(Duration::from_millis(25)),
                        }
                    }
                }
                if standby.probe_owned_window(||false).map_err(|e|e.to_string())?!=WindowProbe::NotOwned{return Err("detached probe had a target".into());}
                if !standby.tracked_list().map_err(|e|e.to_string())?.is_empty(){return Err("detached standby list not empty".into());}
                // Simulate another normal launch after memory admission.
                // The second exact snapshot must reuse this existing PID,
                // never start a second fixture. All test-owned apps exit naturally.
                let race=exe.with_file_name("standby-race.exe");
                let race_marker=race.with_extension("done");
                let mut external=None;
                let mut calls=0;
                let outcome=standby.start_cancellable(&race,policy,||{
                    calls+=1;
                    if calls==2 {
                        match std::process::Command::new(&race).current_dir(root).spawn(){
                            Ok(child)=>external=Some(child),
                            Err(_)=>return true,
                        }
                    }
                    false
                });
                match external{
                    Some(mut child)=>{
                        let existing_matches=matches!(outcome,Ok(StandbyStatus::AlreadyRunning{pid}) if pid==child.id());
                        standby.detach_all();
                        let exited=child.wait().map_err(|e|e.to_string())?.success();
                        if !existing_matches||!exited||std::fs::read_to_string(&race_marker).map_err(|e|e.to_string())?.trim()!="done"{
                            return Err("second exact preflight failed to reuse racing existing process".into());
                        }
                    },
                    None if matches!(outcome,Err(StandbyError::Admission(_)))=>{
                        std::fs::write(&race_marker,b"admission_skip").map_err(|e|e.to_string())?;
                    },
                    None=>return Err(format!("race fixture did not start: {outcome:?}")),
                }
                Ok(())
            })();
            unsafe{PostQuitMessage(if passed.is_ok(){0}else{1});}
        }
        if guided_full_test {
            if let Some(path)=test_path.clone(){
                selected_text(c.path,&path);
                STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.selected=Some(path);});
                refresh_controls();
                unsafe{SendMessageW(c.calibrate,BM_CLICK,0,0);SendMessageW(c.next,BM_CLICK,0,0);}
            }else{unsafe{PostQuitMessage(1);}}
        }
        if guided_test {
            if let Some(path)=test_path.clone(){
                selected_text(c.path,&path);
                STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.selected=Some(path);});
                refresh_controls();
                text(c.timeout,"0");
                unsafe{SendMessageW(c.calibrate,BM_CLICK,0,0);}
                let invalid_ok=unsafe{IsWindowEnabled(c.next)}==0&&get_text(c.result).contains("1 and 600 seconds")
                    &&get_text(c.standby_nav)=="Standby"&&get_text(c.smart_cache_nav)=="Smart Cache";
                text(c.timeout,"90");text(c.arguments,r#"--fixture "two words""#);
                if let Some(parent)=test_path.as_ref().and_then(|p|p.parent()){selected_text(c.cwd,&parent.to_path_buf());}
                unsafe{SendMessageW(c.calibrate,BM_CLICK,0,0);}
                let active_ok=invalid_ok&&[c.cwd,c.arguments,c.timeout,c.cache_options,c.standby_nav,c.smart_cache_nav].iter().all(|h|unsafe{IsWindowEnabled(*h)}==0)&&unsafe{IsWindowEnabled(c.next)}!=0&&unsafe{IsWindowEnabled(c.browse)}==0
                    &&get_text(c.progress).contains("0 / 8");
                let live_change_ok=invalidate_calibration_for_live_change()
                    &&STATE.with(|s|s.borrow().as_ref().and_then(|st|st.calibration.as_ref()).is_some_and(|cal|cal.cancelled()&&cal.decision().is_none()))
                    &&unsafe{IsWindowEnabled(c.next)}==0&&unsafe{IsWindowEnabled(c.save)}==0;
                unsafe{SendMessageW(c.finish,BM_CLICK,0,0);}
                let cancelled_ok=[c.cwd,c.arguments,c.timeout,c.cache_options,c.standby_nav,c.smart_cache_nav].iter().all(|h|unsafe{IsWindowEnabled(*h)}!=0)&&unsafe{IsWindowEnabled(c.next)}==0&&unsafe{IsWindowEnabled(c.browse)}!=0
                    &&get_text(c.result).contains("No policy was created");
                // Simulate an armed worker without touching files or opening
                // a native picker. Browse must cancel and wait for its ack.
                let (tx,rx)=mpsc::channel();
                let flag=Arc::new(AtomicBool::new(false));
                STATE.with(|s|if let Some(st)=s.borrow_mut().as_mut(){st.cache_worker=Some(rx);st.cache_cancel=Some(Arc::clone(&flag));});
                refresh_controls();
                unsafe{SendMessageW(c.browse,BM_CLICK,0,0);}
                let browse_waits=flag.load(Ordering::Relaxed)&&STATE.with(|s|s.borrow().as_ref().is_some_and(|st|st.cache_worker.is_some()&&st.selected==test_path))
                    &&get_text(c.result).contains("after cancellation is acknowledged");
                let _=tx.send(Ok(CacheWork::Stopped("Test cache cancelled.".into())));
                poll_smart_cache();
                let acknowledged=STATE.with(|s|s.borrow().as_ref().is_some_and(|st|st.cache_worker.is_none()&&st.selected==test_path));
                unsafe{PostQuitMessage(if active_ok&&live_change_ok&&cancelled_ok&&browse_waits&&acknowledged{0}else{1});}
            }else{unsafe{PostQuitMessage(1);}}
        }
        if let Some(action)=self_test {
            if let Some(path)=test_path {
                if [c.measure,c.warm,c.prepare].iter().any(|h|unsafe{IsWindowEnabled(*h)}!=0){return 1}
                selected_text(c.path,&path);
                STATE.with(|s|{if let Some(st)=s.borrow_mut().as_mut(){st.selected=Some(path);}});
                refresh_controls();
                if args.len()==3&&args[0]=="--self-test-settings"{
                    selected_text(c.cwd,&PathBuf::from(&args[2]));
                    text(c.arguments,r#"visible "marker file.done""#);
                    text(c.timeout,"20");
                }
                if responsive_test{text(c.arguments,"responsive");text(c.exit,"Mode: responsive window");}
                if asset_test{
                    let ok=STATE.with(|s|s.borrow_mut().as_mut().unwrap().preparation.append_assets(vec![PathBuf::from(&args[2])]).is_ok());
                    if !ok{return 1}refresh_controls();
                }
                // Routed through the real BUTTON control and WM_COMMAND handler.
                let action_button=match action{Action::PrepareOnly=>c.prepare,Action::Measure=>c.measure,Action::PrepareAndLaunch=>c.warm,Action::Adaptive=>c.adaptive};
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
        LIVE.with(|m|drop(m.borrow_mut().take()));
        unsafe{DestroyWindow(hwnd);}
        STATE.with(|s|if let Some(st)=s.borrow_mut().take(){unsafe{if st.font!=0{DeleteObject(st.font);}if st.title_font!=0{DeleteObject(st.title_font);}if st.header_brush!=0{DeleteObject(st.header_brush);}}});
        code
    }
}
