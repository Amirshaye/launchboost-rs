//! Embeds standard Windows VERSIONINFO metadata into the MSVC executable.
//! No external build dependency: uses the standard Microsoft .res file format.
use std::{env, fs, path::PathBuf};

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
        string("ProductVersion", &v),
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
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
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
    let gui_path=path.with_file_name("launchboost-gui-version.res");
    fs::write(&gui_path,resource(v,"launchboost-gui","launchboost-gui.exe","LaunchBoost RS Desktop")).expect("write GUI version information");
    println!("cargo:rustc-link-arg-bin=launchboost-gui={}",gui_path.display());
}
