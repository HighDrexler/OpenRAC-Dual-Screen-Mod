//! crate::art against real discs: `DS_RAC3_DISC=... DS_RAC4_DISC=... cargo test -- --ignored`. With `DS_DUMP=<folder>`
//! the textures are written there, for a look.

use super::*;

pub(crate) fn dump(name: &str, data: &[i32]) {
    let Ok(folder) = std::env::var("DS_DUMP") else { return };
    std::fs::write(std::path::Path::new(&folder).join(name), data.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
}

/// The companion's JSON in play and paused, and its textures by key.
pub(crate) fn preview(name: &str, play: (String, String), menu: (String, String), icons: &HashMap<i32, Arc<Vec<i32>>>) {
    let Ok(folder) = std::env::var("DS_DUMP") else { return };
    let folder = std::path::Path::new(&folder).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    for (file, text) in [("play_wheel", play.0), ("play_companion", play.1), ("menu_wheel", menu.0), ("menu_companion", menu.1)] {
        std::fs::write(folder.join(format!("{file}.json")), text).unwrap();
    }
    for (key, data) in icons { std::fs::write(folder.join(format!("{key}.raw")), data.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>()).unwrap(); }
}

/// The list read back as the companion's canvas reads it: how many glyphs and the shapes' ids.
fn walk(a: &[i32]) -> (usize, Vec<i32>) {
    let glyphs = a[5] as usize;
    let mut at = 6 + glyphs * 7;
    let count = a[at];
    at += 1;
    let mut ids = Vec::new();
    for _ in 0..count {
        ids.push(a[at]);
        assert!(a[at + 1] < a[at + 3] && a[at + 2] < a[at + 4], "shape {} has no size", a[at]);
        let layers = a[at + 5];
        at += 6;
        for _ in 0..layers {
            let (lines, points) = (a[at + 1], a[at + 2]);
            at += 3 + points as usize * 2;
            let n = a[at] as usize;
            assert!(n > 0 && n % if lines != 0 { 2 } else { 3 } == 0);
            assert!(a[at + 1..at + 1 + n].iter().all(|&i| (0..points).contains(&i)));
            at += 1 + n;
        }
    }
    assert_eq!(at, a.len());
    (glyphs, ids)
}

#[test]
#[ignore = "needs a disc"]
fn reads_up_your_arsenals_art() {
    let art = uya(&std::env::var("DS_RAC3_DISC").expect("DS_RAC3_DISC")).unwrap();
    assert_eq!(walk(&art.shapes), (190, vec![PANEL, FRAME, ROW, ROW_ON, HEADER, RING, CELL]));
    dump("uya_font.raw", &art.font);
    dump("uya_art.raw", &art.shapes);
}

#[test]
#[ignore = "needs a disc"]
fn reads_deadlockeds_art() {
    let art = dl(&std::env::var("DS_RAC4_DISC").expect("DS_RAC4_DISC")).unwrap();
    assert_eq!(walk(&art.shapes), (207, vec![PANEL, ROW, ROW_ON, HEADER, RING, CELL, CORNER_TOP, CORNER_BOTTOM]));
    dump("dl_font.raw", &art.font);
    dump("dl_art.raw", &art.shapes);
}

/// Bytes that are no art: refused, not a crash.
#[test]
fn refuses_what_is_not_art() {
    let noise: Vec<u8> = (0..0x20_0000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    for (table, bank) in UYA_FONT.into_iter().chain(DL_FONT) { assert!(font(&noise, table, bank, true).is_none()); }
    let mut archive = noise[..0x8000].to_vec();
    assert!((0..256).all(|id| model(&archive, id, 0, 0).is_none()));
    archive[..7].copy_from_slice(b"HBN_BEG");
    archive[0x10] = 0;
    for n in 0..64 { let _ = page(&archive, n); }
}
