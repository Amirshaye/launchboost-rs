//! Observations of the exact launched process, not its children or physical SSD.
use std::fmt::Write as _;

#[derive(Debug,Clone,Copy,Default)]
pub struct ProcessMetrics {
    pub cpu_ms: Option<f64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
    pub working_set_bytes: Option<u64>,
    pub peak_working_set_bytes: Option<u64>,
    pub private_bytes: Option<u64>,
}
impl ProcessMetrics {
    pub fn to_json(self)->String{
        let number=|n:Option<u64>|n.map(|v|v.to_string()).unwrap_or("null".into());
        let mb=|n:Option<u64>|n.map(|v|format!("{:.3}",v as f64/1048576.0)).unwrap_or("null".into());
        let cpu=self.cpu_ms.filter(|v|v.is_finite()&&*v>=0.0).map(|v|format!("{v:.3}")).unwrap_or("null".into());
        format!("{{\"cpu_ms\":{cpu},\"read_bytes\":{},\"write_bytes\":{},\"read_mib\":{},\"write_mib\":{},\"working_set_bytes\":{},\"peak_working_set_bytes\":{},\"private_bytes\":{}}}",
            number(self.read_bytes),number(self.write_bytes),mb(self.read_bytes),mb(self.write_bytes),
            number(self.working_set_bytes),number(self.peak_working_set_bytes),number(self.private_bytes))
    }
    pub fn display(self)->String{
        let mut out=String::from("Observed launched process only:");
        let mut any=false;
        if let Some(v)=self.cpu_ms {let _=write!(out," CPU {:.1} ms;",v);any=true;}
        if let Some(v)=self.read_bytes {let _=write!(out," I/O read {:.1} MiB;",v as f64/1048576.0);any=true;}
        if let Some(v)=self.working_set_bytes {let _=write!(out," working set {:.1} MiB;",v as f64/1048576.0);any=true;}
        if let Some(v)=self.private_bytes {let _=write!(out," private {:.1} MiB;",v as f64/1048576.0);any=true;}
        if !any {out.push_str(" counters unavailable.")}
        out
    }
}

#[cfg(windows)]
pub fn collect(child:&std::process::Child)->Option<ProcessMetrics>{
    use std::{ffi::c_void,mem::size_of,os::windows::io::AsRawHandle};
    let h=child.as_raw_handle();
    #[repr(C)]
    #[derive(Default)]
    struct Io {read_ops:u64,write_ops:u64,other_ops:u64,read:u64,write:u64,other:u64}
    #[repr(C)]
    #[derive(Default)]
    struct Memory {size:u32,faults:u32,peak_working:usize,working:usize,peak_paged:usize,paged:usize,peak_nonpaged:usize,nonpaged:usize,pagefile:usize,peak_pagefile:usize,private:usize}
    #[link(name="kernel32")]
    extern "system" {fn GetProcessIoCounters(h:*mut c_void,io:*mut Io)->i32;}
    #[link(name="psapi")]
    extern "system" {fn GetProcessMemoryInfo(h:*mut c_void,m:*mut Memory,size:u32)->i32;}
    let cpu_ms=crate::live::cpu_time(h as isize).map(|v|v as f64/10_000.0);
    let mut io=Io::default();
    let io_ok=unsafe{GetProcessIoCounters(h,&mut io)}!=0;
    let mut mem=Memory{size:size_of::<Memory>() as u32,..Memory::default()};
    let mem_ok=unsafe{GetProcessMemoryInfo(h,&mut mem,size_of::<Memory>() as u32)}!=0;
    if cpu_ms.is_none()&&!io_ok&&!mem_ok{return None;}
    Some(ProcessMetrics{cpu_ms,read_bytes:io_ok.then_some(io.read),write_bytes:io_ok.then_some(io.write),
        working_set_bytes:mem_ok.then_some(mem.working as u64),peak_working_set_bytes:mem_ok.then_some(mem.peak_working as u64),
        private_bytes:mem_ok.then_some(mem.private as u64)})
}
#[cfg(not(windows))]
pub fn collect(_:&std::process::Child)->Option<ProcessMetrics>{None}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn missing_fields_are_not_zero(){
        let m=ProcessMetrics::default();
        assert!(m.to_json().contains("\"cpu_ms\":null"));
        assert!(m.display().contains("unavailable"));
        let m=ProcessMetrics{cpu_ms:Some(123.25),read_bytes:Some(1048576),..m};
        assert!(m.to_json().contains("\"read_mib\":1.000"));
        assert!(m.display().contains("CPU 123.2 ms"));
        assert!(m.to_json().contains("\"working_set_bytes\":null"));
    }
    #[cfg(windows)]
    #[test] fn native_owned_process_counters(){
        use std::{os::windows::process::CommandExt,process::{Command,Stdio}};
        let mut child=Command::new(std::env::var_os("ComSpec").unwrap()).creation_flags(0x20)
            .args(["/d","/q","/c","set /p gate="]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let m=collect(&child).unwrap();
        assert!(m.cpu_ms.is_some());
        assert!(m.working_set_bytes.is_some_and(|v|v>0));
        drop(child.stdin.take());child.wait().unwrap();
    }
}
