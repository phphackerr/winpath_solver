//! Embeds `assets/icon.ico` into the executable and extracts a bitmap of it
//! for the window icon — without a resource compiler or extra dependencies.
//!
//! The icon is written as a compiled resource file (`.res`), which the MSVC
//! linker accepts directly.

use std::{env, fs, path::PathBuf};

const ICON: &str = "assets/icon.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const LANG_EN_US: u16 = 0x0409;

struct Entry<'a> {
    width: u8,
    height: u8,
    colors: u8,
    planes: u16,
    bit_count: u16,
    data: &'a [u8],
}

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let ico = fs::read(ICON).expect("read icon");
    let entries = parse_ico(&ico);

    let (size, rgba) = window_icon(&entries);
    fs::write(out.join("icon.rgba"), rgba).unwrap();
    fs::write(
        out.join("icon.rs"),
        format!("pub const SIZE: u32 = {size};\npub const RGBA: &[u8] = include_bytes!(\"icon.rgba\");\n"),
    )
    .unwrap();

    let windows = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if windows && msvc {
        let res = out.join("icon.res");
        fs::write(&res, icon_res(&entries)).unwrap();
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn parse_ico(ico: &[u8]) -> Vec<Entry<'_>> {
    assert!(
        u16_at(ico, 0) == 0 && u16_at(ico, 2) == 1,
        "not an .ico file"
    );
    (0..usize::from(u16_at(ico, 4)))
        .map(|n| {
            let e = 6 + n * 16;
            let (len, offset) = (u32_at(ico, e + 8) as usize, u32_at(ico, e + 12) as usize);
            Entry {
                width: ico[e],
                height: ico[e + 1],
                colors: ico[e + 2],
                planes: u16_at(ico, e + 4),
                bit_count: u16_at(ico, e + 6),
                data: &ico[offset..offset + len],
            }
        })
        .collect()
}

/// The largest 32-bit BMP entry as top-down RGBA.
fn window_icon(entries: &[Entry]) -> (u32, Vec<u8>) {
    let e = entries
        .iter()
        .filter(|e| e.bit_count == 32 && !e.data.starts_with(b"\x89PNG") && e.width != 0)
        .max_by_key(|e| e.width)
        .expect("icon has a 32-bit bitmap entry");
    let size = usize::from(e.width);
    let pixels = &e.data[u32_at(e.data, 0) as usize..];
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in (0..size).rev() {
        for &[b, g, r, a] in pixels[y * size * 4..(y + 1) * size * 4].as_chunks::<4>().0 {
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }
    (size as u32, rgba)
}

/// A `.res` file with one `RT_ICON` per image and an `RT_GROUP_ICON` (id 1)
/// tying them together.
fn icon_res(entries: &[Entry]) -> Vec<u8> {
    let mut res = Vec::new();
    resource(&mut res, 0, 0, 0, &[]); // the empty header every .res starts with
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (n, e) in entries.iter().enumerate() {
        let id = n as u16 + 1;
        resource(&mut res, RT_ICON, id, 0x1010, e.data);
        group.extend_from_slice(&[e.width, e.height, e.colors, 0]);
        group.extend_from_slice(&e.planes.to_le_bytes());
        group.extend_from_slice(&e.bit_count.to_le_bytes());
        group.extend_from_slice(&(e.data.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    resource(&mut res, RT_GROUP_ICON, 1, 0x1030, &group);
    res
}

fn resource(res: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
    let lang = if kind == 0 { 0 } else { LANG_EN_US };
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes()); // header size
    for v in [0xFFFF, kind, 0xFFFF, id] {
        res.extend_from_slice(&v.to_le_bytes());
    }
    res.extend_from_slice(&0u32.to_le_bytes()); // data version
    res.extend_from_slice(&flags.to_le_bytes());
    res.extend_from_slice(&lang.to_le_bytes());
    res.extend_from_slice(&[0; 8]); // version, characteristics
    res.extend_from_slice(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
