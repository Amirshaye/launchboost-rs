//! Render Guard decisions, independent of OS handles.
//! Executable names are only hints: CPU activity does not prove a render.
use std::time::Duration;

pub(crate) const SAMPLE: Duration = Duration::from_millis(500);
pub(crate) const HOLD: Duration = Duration::from_millis(1500);
pub(crate) const ESTABLISHED_TICKS: u64 = 20 * 10_000_000;

/// Exact ASCII image name match, with no new allocation in the scan loop.
/// Do not match arbitrary names containing Adobe, Premiere, or render.
pub(crate) fn render_hint(name: &[u16]) -> bool {
    let n=name.iter().position(|&c|c==0).unwrap_or(name.len());
    [
        "afterfx.exe","aerender.exe","aerendercore.exe",
        "adobe premiere pro.exe","adobe media encoder.exe",
        "photoshop.exe","adobe audition.exe","illustrator.exe","lightroom.exe",
        "blender.exe","ffmpeg.exe","resolve.exe","handbrakecli.exe",
    ].iter().any(|target| n==target.len() && name[..n].iter().zip(target.bytes())
        .all(|(&c,b)| c<=127 && (c as u8).eq_ignore_ascii_case(&b)))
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
        assert!(render_hint(&w("AfterFX.exe")));
        assert!(render_hint(&w("Adobe Premiere Pro.exe")));
        assert!(render_hint(&w("Photoshop.exe")));
        assert!(render_hint(&w("Adobe Audition.exe")));
        assert!(render_hint(&w("HandBrakeCLI.exe")));
        assert!(!render_hint(&w("Photoshop helper.exe")));
        assert!(!render_hint(&w("not-afterfx.exe")));
        assert!(!render_hint(&w("Adobe Premiere Pro.exe.old")));
        assert!(!render_hint(&w("Première.exe")));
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
