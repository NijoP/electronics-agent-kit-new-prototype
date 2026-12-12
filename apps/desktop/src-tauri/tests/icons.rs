//! Regression checks for the EAK desktop application icon assets and Tauri bundle config.

use std::path::PathBuf;

fn icons_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icons")
}

fn png_dimensions(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.len() >= 24, "PNG too small");
    assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n", "invalid PNG signature");
    assert_eq!(&bytes[12..16], b"IHDR", "missing PNG IHDR");
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (w, h)
}

#[test]
fn icon_assets_exist_and_match_spec() {
    let dir = icons_dir();
    for name in [
        "icon.svg",
        "icon.png",
        "32x32.png",
        "128x128.png",
        "icon.ico",
        "icon.icns",
    ] {
        assert!(dir.join(name).is_file(), "missing icon asset {name}");
    }

    let svg = std::fs::read_to_string(dir.join("icon.svg")).unwrap();
    assert!(
        svg.contains("#FFFFFF"),
        "icon.svg must use #FFFFFF background"
    );
    assert!(
        svg.contains("#FF5500"),
        "icon.svg must use #FF5500 primary color"
    );

    assert_eq!(
        png_dimensions(&std::fs::read(dir.join("icon.png")).unwrap()),
        (1024, 1024)
    );
    assert_eq!(
        png_dimensions(&std::fs::read(dir.join("128x128.png")).unwrap()),
        (128, 128)
    );
    assert_eq!(
        png_dimensions(&std::fs::read(dir.join("32x32.png")).unwrap()),
        (32, 32)
    );

    let ico = std::fs::read(dir.join("icon.ico")).unwrap();
    assert!(ico.len() >= 22, "ICO too small");
    assert_eq!(u16::from_le_bytes([ico[0], ico[1]]), 0);
    assert_eq!(u16::from_le_bytes([ico[2], ico[3]]), 1);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(
        count >= 6,
        "ICO should contain at least 6 resolutions, got {count}"
    );
    let mut dims = Vec::with_capacity(count);
    for i in 0..count {
        let base = 6 + i * 16;
        let w = if ico[base] == 0 {
            256
        } else {
            ico[base] as u32
        };
        dims.push(w);
    }
    for req in [16, 32, 48, 128, 256] {
        assert!(
            dims.contains(&req),
            "ICO missing {req}x{req} entry (has {dims:?})"
        );
    }

    let icns = std::fs::read(dir.join("icon.icns")).unwrap();
    assert!(icns.starts_with(b"icns"), "invalid ICNS header");
}

#[test]
fn tauri_conf_references_expected_icons() {
    let conf_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&conf_path).unwrap()).unwrap();
    let icons = conf["bundle"]["icon"]
        .as_array()
        .expect("bundle.icon must be an array");
    let list: Vec<&str> = icons.iter().filter_map(|v| v.as_str()).collect();
    for expected in [
        "icons/32x32.png",
        "icons/128x128.png",
        "icons/icon.icns",
        "icons/icon.ico",
    ] {
        assert!(
            list.contains(&expected),
            "tauri.conf.json missing {expected}"
        );
    }
}
