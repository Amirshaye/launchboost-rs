//! Render Guard decisions, independent of OS handles.
//! Executable names are only hints: CPU activity does not prove a render.
use std::time::Duration;

pub(crate) const SAMPLE: Duration = Duration::from_millis(500);
pub(crate) const HOLD: Duration = Duration::from_millis(1500);
pub(crate) const ESTABLISHED_TICKS: u64 = 20 * 10_000_000;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum RenderKind { None, Editor, Worker }
impl RenderKind {
    pub(crate) fn candidate(self)->bool{self!=Self::None}
    pub(crate) fn eligible_age(self,age:Option<u64>)->bool{
        match (self,age){
            (Self::Worker,Some(_))=>true,
            (Self::Editor,Some(age))=>age>=ESTABLISHED_TICKS,
            _=>false,
        }
    }
}

/// Exact ASCII image name classification with no allocation in the scan loop.
/// Recognized dedicated render/encode workers get early probation; ordinary
/// GUI editors retain the established-age rule so launch activity alone
/// does not block their startup boost. Names are hints, not proof of render.
pub(crate) fn render_kind(name: &[u16]) -> RenderKind {
    let n=name.iter().position(|&c|c==0).unwrap_or(name.len());
    let matches=|target:&str|n==target.len() && name[..n].iter().zip(target.bytes())
        .all(|(&c,b)| c<=127 && (c as u8).eq_ignore_ascii_case(&b));
    if ["aerender.exe","aerendercore.exe","ffmpeg.exe","handbrakecli.exe"].iter().any(|target|matches(target)){
        RenderKind::Worker
    }else if [
        "afterfx.exe","adobe premiere pro.exe","adobe media encoder.exe",
        "photoshop.exe","adobe audition.exe","illustrator.exe","lightroom.exe",
        "blender.exe","resolve.exe",
    ].iter().any(|target| matches(target)){
        RenderKind::Editor
    }else{RenderKind::None}
}

/// 50% of one logical CPU is enough to protect an established editor or
/// renderer when the machine is contended. Process CPU can exceed wall time.
pub(crate) fn working(delta_ticks: Option<u64>, elapsed: Duration) -> bool {
    if elapsed < SAMPLE { return false; }
    delta_ticks.is_some_and(|ticks| u128::from(ticks)*200 >= elapsed.as_nanos())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn exact_case_insensitive_names(){
        let w=|s:&str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        assert!(render_kind(&w("AfterFX.exe")).candidate());
        assert!(render_kind(&w("Adobe Premiere Pro.exe")).candidate());
        assert!(render_kind(&w("Photoshop.exe")).candidate());
        assert!(render_kind(&w("Adobe Audition.exe")).candidate());
        assert!(render_kind(&w("HandBrakeCLI.exe")).candidate());
        assert!(!render_kind(&w("Photoshop helper.exe")).candidate());
        assert!(!render_kind(&w("not-afterfx.exe")).candidate());
        assert!(!render_kind(&w("Adobe Premiere Pro.exe.old")).candidate());
        assert!(!render_kind(&w("Première.exe")).candidate());
    }
    #[test] fn dedicated_render_worker_protected_during_startup(){
        let w=|s:&str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        let editor=render_kind(&w("AfterFX.exe"));
        let worker=render_kind(&w("aerender.exe"));
        assert_eq!(editor,RenderKind::Editor);
        assert_eq!(worker,RenderKind::Worker);
        assert!(!editor.eligible_age(Some(ESTABLISHED_TICKS-1)));
        assert!(editor.eligible_age(Some(ESTABLISHED_TICKS)));
        assert!(worker.eligible_age(Some(0)));
        assert!(!worker.eligible_age(None));
        assert_eq!(render_kind(&w("ffmpeg.exe")),RenderKind::Worker);
        assert!(!RenderKind::None.eligible_age(Some(u64::MAX)));
    }
    #[test] fn only_sustained_cpu_evidence(){
        assert!(HOLD>SAMPLE);
        assert_eq!(ESTABLISHED_TICKS,200_000_000);
        assert!(!working(Some(u64::MAX),Duration::from_millis(499)));
        assert!(!working(None,SAMPLE));
        assert!(!working(Some(2_499_999),SAMPLE));
        assert!(working(Some(2_500_000),SAMPLE));
        assert!(working(Some(10_000_000),SAMPLE));
    }
}
