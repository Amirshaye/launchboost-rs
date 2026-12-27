//! Deterministic, dependency-free glass dashboard surface. Colors are composited
//! locally; it never captures the desktop or depends on Windows transparency.
pub const WIDTH:i32=1180;
pub const HEIGHT:i32=740;
pub const PANEL_RECTS:[(i32,i32,i32,i32);4]=[(24,100,500,302),(540,100,616,416),(24,414,500,102),(24,532,1132,174)];
pub const TEX_W:usize=590;
pub const TEX_H:usize=370;

fn mix(a:[f64;3],b:[f64;3],t:f64)->[f64;3]{
    [a[0]*(1.0-t)+b[0]*t,a[1]*(1.0-t)+b[1]*t,a[2]*(1.0-t)+b[2]*t]
}
fn glow(x:f64,y:f64,cx:f64,cy:f64,sx:f64,sy:f64)->f64{
    (-((x-cx)/sx).powi(2)-((y-cy)/sy).powi(2)).exp()
}
fn rounded_distance(x:f64,y:f64,r:(i32,i32,i32,i32),radius:f64)->f64{
    let (l,t,w,h)=r;
    let dx=(x-(l as f64+w as f64/2.0)).abs()-(w as f64/2.0-radius);
    let dy=(y-(t as f64+h as f64/2.0)).abs()-(h as f64/2.0-radius);
    dx.max(0.0).hypot(dy.max(0.0))+dx.max(dy).min(0.0)-radius
}
pub fn texture()->Vec<u32>{
    let mut pixels=Vec::with_capacity(TEX_W*TEX_H);
    for y in 0..TEX_H {
        for x in 0..TEX_W {
            let (fx,fy)=(x as f64*2.0+1.0,y as f64*2.0+1.0);
            let g=glow(fx,fy,590.0,335.0,440.0,240.0)*0.68;
            let g2=glow(fx,fy,330.0,620.0,270.0,110.0)*0.30;
            let mut c=mix([9.0,16.0,29.0],[19.0,68.0,148.0],(g+g2).min(1.0));
            if fy<88.0||fy>=712.0 {c=mix(c,[27.0,41.0,58.0],0.55);}
            for rect in PANEL_RECTS {
                let d=rounded_distance(fx,fy,rect,12.0);
                if d<=0.8 {
                    let cover=(0.8-d).clamp(0.0,1.0);
                    let highlight=(1.0-(fy-rect.1 as f64)/rect.3 as f64).clamp(0.0,1.0);
                    c=mix(c,[67.0,87.0,113.0],cover*(0.23+0.22*highlight));
                    let edge=(1.0-(d+0.7).abs()).clamp(0.0,1.0);
                    c=mix(c,[128.0,159.0,197.0],cover*edge*0.50);
                }
            }
            // DIB 32-bit RGB is B,G,R,0 in little-endian memory.
            pixels.push((c[0].round() as u32)<<16|(c[1].round() as u32)<<8|c[2].round() as u32);
        }
    }
    pixels
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn generated_surface_is_deterministic_and_bounded(){
        let a=texture();assert_eq!(a.len(),TEX_W*TEX_H);assert_eq!(a,texture());
        assert!(a.iter().all(|p|p>>24==0));assert_ne!(a[10],a[TEX_W*160+300]);
    }
    #[test] fn panels_do_not_overlap(){
        for (i,a) in PANEL_RECTS.iter().enumerate(){
            assert!(a.0>=0&&a.1>=0&&a.0+a.2<=WIDTH&&a.1+a.3<=HEIGHT);
            for b in &PANEL_RECTS[i+1..]{
                assert!(a.0+a.2<=b.0||b.0+b.2<=a.0||a.1+a.3<=b.1||b.1+b.3<=a.1);
            }
        }
    }
}
