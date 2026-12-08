//! Build script: derive the `TCT_VERSION` compile-time env var.
//!
//! Release builds happen on a pushed git tag (the tag commit is checked
//! out, so `git describe --tags --exact-match` succeeds) — the tag, with
//! any leading `v` stripped, becomes the version. Every other build has no
//! exact tag, so the version is `snap-<yyyy-mm-dd>`.

use std::process::Command;

fn main() {
    let version = exact_tag().unwrap_or_else(snapshot);
    println!("cargo:rustc-env=TCT_VERSION={version}");
    // Re-run if the checked-out commit or tags change.
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/tags");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_icon();
    }
}

/// Convert `assets/icon.ico` into a 32-bit Windows PE `.res` file and pass it
/// to the Windows linker so `tct.exe` carries the application icon without
/// requiring external `rc.exe` lookup or extra build-dependency crates.
fn embed_windows_icon() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let ico = std::fs::read("assets/icon.ico").expect("failed to read assets/icon.ico");
    let res = ico_to_win32_res(&ico);
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_path = out_dir.join("icon.res");
    std::fs::write(&res_path, res).expect("failed to write icon.res");
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

/// `ICONDIR`: reserved, type, image count (u16 each).
const ICONDIR_LEN: usize = 6;
/// `ICONDIRENTRY`: width … bit count (12 bytes), image size, image offset.
const ICONDIRENTRY_LEN: usize = 16;
/// The part of an `ICONDIRENTRY` that a `GRPICONDIRENTRY` copies.
const ICONDIRENTRY_SHARED_LEN: usize = 12;
/// `GRPICONDIRENTRY`: the shared part plus a 2-byte resource id.
const GRPICONDIRENTRY_LEN: usize = ICONDIRENTRY_SHARED_LEN + 2;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
/// `MOVEABLE | DISCARDABLE`, as `rc.exe` writes for icon images.
const ICON_MEMORY_FLAGS: u16 = 0x1010;
/// `MOVEABLE | PURE | DISCARDABLE`, as `rc.exe` writes for icon groups.
const GROUP_ICON_MEMORY_FLAGS: u16 = 0x1030;
/// en-US.
const LANG_EN_US: u16 = 0x0409;
const GROUP_ICON_ID: u16 = 1;

fn ico_to_win32_res(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= ICONDIR_LEN, "invalid .ico header");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(
        ico.len() >= ICONDIR_LEN + count * ICONDIRENTRY_LEN,
        "truncated .ico directory"
    );

    let mut out = Vec::new();

    // A 32-bit .res file starts with an empty resource entry.
    write_res_header(&mut out, 0, 0, 0, 0, 0);

    // One RT_ICON per image; the group directory lists them by id.
    let mut group_data = Vec::with_capacity(ICONDIR_LEN + count * GRPICONDIRENTRY_LEN);
    group_data.extend_from_slice(&ico[..ICONDIR_LEN]);

    for i in 0..count {
        let start = ICONDIR_LEN + i * ICONDIRENTRY_LEN;
        let entry = &ico[start..start + ICONDIRENTRY_LEN];
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let icon_id = (i + 1) as u16;

        write_res_header(
            &mut out,
            size as u32,
            RT_ICON,
            icon_id,
            ICON_MEMORY_FLAGS,
            LANG_EN_US,
        );
        out.extend_from_slice(&ico[offset..offset + size]);
        pad_dword(&mut out);

        group_data.extend_from_slice(&entry[..ICONDIRENTRY_SHARED_LEN]);
        group_data.extend_from_slice(&icon_id.to_le_bytes());
    }

    write_res_header(
        &mut out,
        group_data.len() as u32,
        RT_GROUP_ICON,
        GROUP_ICON_ID,
        GROUP_ICON_MEMORY_FLAGS,
        LANG_EN_US,
    );
    out.extend_from_slice(&group_data);
    pad_dword(&mut out);

    out
}

/// A `RESOURCEHEADER` with numeric type and name (`0xffff` marks an ordinal).
fn write_res_header(
    out: &mut Vec<u8>,
    data_size: u32,
    res_type: u16,
    res_name: u16,
    memory_flags: u16,
    language_id: u16,
) {
    const HEADER_LEN: u32 = 32;
    const ORDINAL: u16 = 0xffff;
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&HEADER_LEN.to_le_bytes());
    out.extend_from_slice(&ORDINAL.to_le_bytes());
    out.extend_from_slice(&res_type.to_le_bytes());
    out.extend_from_slice(&ORDINAL.to_le_bytes());
    out.extend_from_slice(&res_name.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&memory_flags.to_le_bytes());
    out.extend_from_slice(&language_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
}

fn pad_dword(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn exact_tag() -> Option<String> {
    let output = Command::new("git")
        .args(["describe", "--tags", "--exact-match"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let tag = String::from_utf8(output.stdout).ok()?;
    let tag = tag.trim();
    (!tag.is_empty()).then(|| tag.trim_start_matches('v').to_string())
}

fn snapshot() -> String {
    format!("snap-{}", chrono::Utc::now().format("%Y-%m-%d"))
}
