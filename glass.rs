//! Deterministic, dependency-free glass dashboard surface. Colors are composited
//! locally; it never captures the desktop or depends on Windows transparency.
pub const WIDTH:i32=1180;
pub const HEIGHT:i32=740;
pub const PANEL_RECTS:[(i32,i32,i32,i32);4]=[(24,100,500,302),(540,100,616,416),(24,414,500,102),(24,532,1132,174)];
pub const TEX_W:usize=1180;
pub const TEX_H:usize=740;

fn mix(a:[f64;3],b:[f64;3],t:f64)->[f64;3]{
    [a[0]*(1.0-t)+b[0]*t,a[1]*(1.0-t)+b[1]*t,a[2]*(1.0-t)+b[2]*t]
}
fn rounded_distance(x:f64,y:f64,r:(i32,i32,i32,i32),radius:f64)->f64{
    let (l,t,w,h)=r;
    let dx=(x-(l as f64+w as f64/2.0)).abs()-(w as f64/2.0-radius);
    let dy=(y-(t as f64+h as f64/2.0)).abs()-(h as f64/2.0-radius);
    dx.max(0.0).hypot(dy.max(0.0))+dx.max(dy).min(0.0)-radius
}
/// Scale each edge, not its width independently, so adjacent controls cannot
/// gain a rounding-pixel overlap. The client determines X and Y independently.
pub fn scale_rect(rect:(i32,i32,i32,i32),width:i32,height:i32)->(i32,i32,i32,i32){
    let (x,y,w,h)=rect;
    let sx=|v:i32| (v as i64*width.max(1) as i64/WIDTH as i64) as i32;
    let sy=|v:i32| (v as i64*height.max(1) as i64/HEIGHT as i64) as i32;
    (sx(x),sy(y),(sx(x+w)-sx(x)).max(1),(sy(y+h)-sy(y)).max(1))
}
/// Separable light fields keep transcendental work out of the pixel loop.
fn axis(n:usize,center:f64,spread:f64)->Vec<f64>{
    (0..n).map(|v| (-((v as f64+0.5-center)/spread).powi(2)).exp()).collect()
}
pub fn texture()->Vec<u32>{
    let lights=[
        (axis(TEX_W,695.,152.),axis(TEX_H,182.,173.),[29.,74.,171.]),
        (axis(TEX_W,384.,226.),axis(TEX_H,340.,114.),[26.,92.,181.]),
        (axis(TEX_W,462.,151.),axis(TEX_H,515.,187.),[19.,42.,155.]),
        (axis(TEX_W,250.,113.),axis(TEX_H,654.,145.),[12.,70.,150.]),
        (axis(TEX_W,888.,98.),axis(TEX_H,582.,145.),[17.,56.,103.]),
    ];
    let mut pixels=Vec::with_capacity(TEX_W*TEX_H);
    for y in 0..TEX_H {
        for x in 0..TEX_W {
            let (fx,fy)=(x as f64+0.5,y as f64+0.5);
            let mut c=[6.,15.,28.];
            for (xs,ys,tint) in &lights {
                let t=xs[x]*ys[y];
                for j in 0..3 { c[j]+=t*tint[j]; }
            }
            if !(82..712).contains(&y) { c=mix(c,[33.,44.,58.],0.63); }
            if y==81 || y==712 { c=mix(c,[186.,215.,248.],0.27); }
            for rect in PANEL_RECTS {
                let (l,t,w,h)=rect;
                if fx<l as f64 || fx>f64::from(l+w) || fy<t as f64 || fy>f64::from(t+h) {continue}
                let d=rounded_distance(fx,fy,rect,11.);
                let cover=(0.5-d).clamp(0.,1.);
                let dy=fy-t as f64;
                let sheen=(1.-dy/h as f64)*0.065;
                c=mix(c,[116.,141.,166.],cover*(0.14+sheen));
                if dy<44. { c=mix(c,[220.,237.,255.],cover*0.085); }
                if dy.floor()==43. || (t==100 && ((l==24 && y==325)||(l==540 && y==448))) {
                    c=mix(c,[198.,222.,250.],cover*0.25);
                }
                let edge=(1.-(d+0.55).abs()).clamp(0.,1.);
                c=mix(c,[201.,225.,255.],edge*0.39);
                break;
            }
            // DIB 32-bit RGB is B,G,R,0 in little-endian memory.
            let byte=|v:f64|v.round().clamp(0.,255.) as u32;
            pixels.push(byte(c[0])<<16|byte(c[1])<<8|byte(c[2]));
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
    #[test] fn scaling_preserves_bounds_and_adjacent_edges(){
        for (w,h) in [(720,460),(1000,620),(1920,1040),(2560,1440)]{
            let a=scale_rect((0,0,540,HEIGHT),w,h);
            let b=scale_rect((540,0,WIDTH-540,HEIGHT),w,h);
            assert_eq!(a.0+a.2,b.0);assert_eq!(b.0+b.2,w);assert_eq!(a.1+a.3,h);
        }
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

/// Win32 non-client hit targets. Coordinates are relative to the outer
/// rectangle, including on monitors with negative screen coordinates.
pub fn frame_hit(x:i32,y:i32,w:i32,h:i32,maximized:bool)->isize {
    if x<0 || y<0 || x>=w || y>=h { return 0; }
    if !maximized {
        let edge=(6*w/WIDTH).min(6*h/HEIGHT).clamp(4,12);
        match (x<edge,x>=w-edge,y<edge,y>=h-edge) {
            (true,_,true,_) => return 13,
            (_,true,true,_) => return 14,
            (true,_,_,true) => return 16,
            (_,true,_,true) => return 17,
            (true,_,_,_) => return 10,
            (_,true,_,_) => return 11,
            (_,_,true,_) => return 12,
            (_,_,_,true) => return 15,
            _ => {}
        }
    }
    if y<82*h/HEIGHT {2} else {1}
}

#[cfg(test)]
mod frame_tests {
    use super::*;
    #[test]
    fn all_edges_and_corners_resize_only_when_restored(){
        for (w,h) in [(720,480),(1180,740),(1920,1080),(3840,2160)] {
            for (x,y,target) in [(0,0,13),(w-1,0,14),(0,h-1,16),(w-1,h-1,17),
                (w/2,0,12),(0,h/2,10),(w-1,h/2,11),(w/2,h-1,15)] {
                assert_eq!(frame_hit(x,y,w,h,false),target);
                assert!(frame_hit(x,y,w,h,true)<=2);
            }
            assert_eq!(frame_hit(20,h/20,w,h,false),2);
            assert_eq!(frame_hit(w/2,h/2,w,h,false),1);
            assert_eq!(frame_hit(-1,0,w,h,false),0);
        }
    }
}
