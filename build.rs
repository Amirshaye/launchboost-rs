//! Embeds standard Windows VERSIONINFO metadata into the MSVC executable.
//! No external build dependency: uses the standard Microsoft .res file format.
use std::{env, fs, path::PathBuf, hash::{Hash, Hasher}, collections::hash_map::DefaultHasher};

fn word(out: &mut Vec<u8>, n: u16) { out.extend(n.to_le_bytes()); }
fn dword(out: &mut Vec<u8>, n: u32) { out.extend(n.to_le_bytes()); }
fn pad(out: &mut Vec<u8>) { while out.len() % 4 != 0 { out.push(0); } }
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()
}
// VERSIONINFO blocks have byte length, value length (words for strings),
// type, UTF-16 key, alignment, value and aligned children.
fn block(key: &str, kind: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    word(&mut b, 0);
    word(&mut b, u16::try_from(if kind == 1 { value.len() / 2 } else { value.len() }).unwrap());
    word(&mut b, kind);
    b.extend(wide(key));
    pad(&mut b);
    b.extend(value);
    for child in children { pad(&mut b); b.extend(child); }
    let len = u16::try_from(b.len()).unwrap();
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}
fn string(key: &str, value: &str) -> Vec<u8> { block(key, 1, &wide(value), &[]) }
fn resource(version: [u16; 4], internal: &str, filename: &str, description: &str) -> Vec<u8> {
    let v = format!("{}.{}.{}.{}", version[0], version[1], version[2], version[3]);
    let product_version=env!("CARGO_PKG_VERSION");
    let hi = (u32::from(version[0]) << 16) | u32::from(version[1]);
    let lo = (u32::from(version[2]) << 16) | u32::from(version[3]);
    let mut fixed = Vec::new();
    for n in [0xFEEF04BD, 0x00010000, hi, lo, hi, lo, 0x3f, 0, 0x00040004, 1, 0, 0, 0] {
        dword(&mut fixed, n);
    }
    let strings = [
        string("CompanyName", "LaunchBoost RS contributors"),
        string("FileDescription", description),
        string("FileVersion", &v),
        string("InternalName", internal),
        string("OriginalFilename", filename),
        string("ProductName", "LaunchBoost RS"),
        string("ProductVersion", product_version),
        string("LegalCopyright", "Copyright (c) 2026 LaunchBoost RS contributors"),
    ];
    let table = block("040904B0", 1, &[], &strings);
    let info = block("StringFileInfo", 1, &[], &[table]);
    let trans = block("Translation", 0, &[0x09,0x04,0xB0,0x04], &[]);
    let var = block("VarFileInfo", 1, &[], &[trans]);
    let data = block("VS_VERSION_INFO", 0, &fixed, &[info, var]);
    // Null .res header, then RT_VERSION (ordinal 16) / resource ID 1.
    let mut out = Vec::new();
    for (size, typ, name, flags, lang) in [
        (0, 0, 0, 0, 0),
        (u32::try_from(data.len()).unwrap(), 16, 1, 0x30, 0x0409),
    ] {
        dword(&mut out, size);
        dword(&mut out, 32);
        word(&mut out, 0xffff); word(&mut out, typ);
        word(&mut out, 0xffff); word(&mut out, name);
        dword(&mut out, 0);
        word(&mut out, flags); word(&mut out, lang);
        dword(&mut out, 0); dword(&mut out, 0);
    }
    out.extend(data);
    pad(&mut out);
    out
}
// Ordinal Win32 resource entry. The initial null header comes from resource().
fn add_resource(out:&mut Vec<u8>,typ:u16,name:u16,data:&[u8]){
    dword(out,data.len() as u32);dword(out,32);
    word(out,0xffff);word(out,typ);word(out,0xffff);word(out,name);
    dword(out,0);word(out,0x30);word(out,0);dword(out,0);dword(out,0);
    out.extend(data);pad(out);
}
fn desktop_resources(version:[u16;4])->Vec<u8>{
    let mut out=resource(version,"launchboost-gui","launchboost-gui.exe","LaunchBoost RS Desktop");
    // Standard controls v6, system DPI awareness, and explicit non-elevated execution.
    let manifest=br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="LaunchBoost.RS.Desktop" type="win32"/>
  <description>LaunchBoost RS Desktop</description>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true</dpiAware></windowsSettings></application>
</assembly>"#;
    add_resource(&mut out,24,1,manifest);
    // Small original geometric launch mark, encoded as a 32-bit icon DIB.
    let side=32u32;
    let mut icon=Vec::new();
    for n in [40,side,side*2]{dword(&mut icon,n);}
    word(&mut icon,1);word(&mut icon,32);
    for n in [0,side*side*4,0,0,0,0]{dword(&mut icon,n);}
    let polygon=[(18.0,3.0),(7.0,18.0),(15.0,18.0),(12.0,29.0),(26.0,13.0),(18.0,13.0)];
    let inside=|x:f32,y:f32|{
        let mut hit=false;let mut j=polygon.len()-1;
        for i in 0..polygon.len(){
            let (xi,yi)=polygon[i];let (xj,yj)=polygon[j];
            if (yi>y)!=(yj>y)&&x<(xj-xi)*(y-yi)/(yj-yi)+xi{hit=!hit;}j=i;
        }
        hit
    };
    for y in (0..side).rev(){for x in 0..side{
        let mut b=0u32;let mut g=0u32;let mut r=0u32;
        for sy in 0..4{for sx in 0..4{
            let (px,py)=(x as f32+(sx as f32+0.5)/4.0,y as f32+(sy as f32+0.5)/4.0);
            let color=if inside(px,py){(56,189,248)}else{(15,28,51)};
            r+=color.0;g+=color.1;b+=color.2;
        }}
        icon.extend([(b/16) as u8,(g/16) as u8,(r/16) as u8,255]);
    }}
    icon.extend(vec![0u8;128]); // one 32-bit AND-mask row per pixel row
    add_resource(&mut out,3,1,&icon);
    let mut group=Vec::new();word(&mut group,0);word(&mut group,1);word(&mut group,1);
    group.extend([32,32,0,0]);word(&mut group,1);word(&mut group,32);dword(&mut group,icon.len() as u32);word(&mut group,1);
    add_resource(&mut out,14,1,&group);
    out
}
// Include the implementation revision, not just its advertised version.
// Two release candidates with the same semver must not share learned
// permission to warm when the implementation or build configuration differs.
fn policy_build_id() -> u64 {
    let mut paths = vec![PathBuf::from("Cargo.toml"), PathBuf::from("Cargo.lock")];
    for dir in [".", "tools"] {
        for entry in fs::read_dir(dir).expect("read source directory") {
            let path=entry.expect("read source entry").path();
            if path.extension().and_then(|s|s.to_str())==Some("rs") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let mut h=DefaultHasher::new();
    for path in paths {
        // Use relative paths; identical sources in two checkout directories
        // get the same identity. This is a local hint, not a signature.
        path.hash(&mut h);
        fs::read(&path).expect("read policy source").hash(&mut h);
        println!("cargo:rerun-if-changed={}",path.display());
    }
    for key in ["TARGET", "PROFILE", "OPT_LEVEL", "CARGO_ENCODED_RUSTFLAGS"] {
        env::var_os(key).hash(&mut h);
    }
    h.finish()
}
fn main() {
    println!("cargo:rustc-env=LB_POLICY_BUILD_ID={:016x}",policy_build_id());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") { return; }
    let v = [
        env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap(),
        env!("CARGO_PKG_VERSION_MINOR").parse().unwrap(),
        env!("CARGO_PKG_VERSION_PATCH").parse().unwrap(),
        0,
    ];
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("launchboost-version.res");
    fs::write(&path, resource(v,"launchboost","launchboost.exe","LaunchBoost RS CLI")).expect("write Windows version information");
    println!("cargo:rustc-link-arg-bin=launchboost={}", path.display());
    let cache_path=path.with_file_name("launchboost-smart-cache-version.res");
    fs::write(&cache_path,resource(v,"launchboost-smart-cache","launchboost-smart-cache.exe","LaunchBoost RS Smart Cache")).expect("write Smart Cache version information");
    println!("cargo:rustc-link-arg-bin=launchboost-smart-cache={}",cache_path.display());
    let gui_path=path.with_file_name("launchboost-gui-version.res");
    fs::write(&gui_path,desktop_resources(v)).expect("write GUI version information");
    println!("cargo:rustc-link-arg-bin=launchboost-gui={}",gui_path.display());
    // The explicit RT_MANIFEST above replaces the linker-generated default.
    println!("cargo:rustc-link-arg-bin=launchboost-gui=/MANIFEST:NO");
}
