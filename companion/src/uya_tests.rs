//! crate::uya against a made-up game: 32 MB of memory laid out as the decomp says, and a disc with one level.
//! This checks the reader against the layout it was written from, not against the real game.

use super::*;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

static EQUIPPED: AtomicI32 = AtomicI32::new(0);
/// The tests share EQUIPPED.
static ONE: Mutex<()> = Mutex::new(());

struct World { ram: Vec<u8>, version: Version, level: i32, folder: std::path::PathBuf }

/// PAL's relocation in these tests: every table 0x40 further on than Veldin's.
unsafe extern "C" fn moved(from: i32, address: u32) -> u32 { assert_eq!(from, 1); address + 0x40 }

const TEXTS: u32 = 0x90_0000;
const STRINGS: u32 = 0x91_0000;

impl World {
    fn new(version: Version, level: i32) -> World {
        static MADE: AtomicI32 = AtomicI32::new(0);
        let folder = std::env::temp_dir().join(format!("ds-uya-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&folder).unwrap();
        let mut w = World { ram: vec![0; RAM as usize], version, level, folder };
        w.fill();
        w
    }
    fn mem(&mut self) -> Mem { Mem::new(self.ram.as_mut_ptr(), None).with_levels(Some(moved)) }
    fn table(&self, t: Table) -> u32 {
        match self.version {
            Version::Ntsc => NTSC.iter().find(|l| l.0 == self.level).unwrap().1[t as usize],
            Version::Pal => PAL_VELDIN[t as usize] + 0x40,
        }
    }
    fn w(&mut self, at: u32, v: i32) { self.ram[at as usize..at as usize + 4].copy_from_slice(&v.to_le_bytes()); }
    fn h(&mut self, at: u32, v: i16) { self.ram[at as usize..at as usize + 2].copy_from_slice(&v.to_le_bytes()); }
    fn f(&mut self, at: u32, v: f32) { self.w(at, v.to_bits() as i32); }

    fn fill(&mut self) {
        // Texts 100 on.
        let texts: [&[u8]; 9] = [b"Shock Blaster", b"\x0BNitro\x08 Launcher", b"Weapons", b"Options", b"Planet Caf\x80\x12", b"Find the general",
            b"Hidden one", b"Skill A", b"Do it"];
        self.w(self.table(Table::Text), TEXTS as i32);
        self.w(self.table(Table::TextInfo) + 0x2C, texts.len() as i32);
        for (i, t) in texts.iter().enumerate() {
            let at = STRINGS + i as u32 * 64;
            self.ram[at as usize..at as usize + t.len()].copy_from_slice(t);
            self.w(TEXTS + i as u32 * 16, at as i32);
            self.w(TEXTS + i as u32 * 16 + 4, 100 + i as i32);
        }
        // Items: 10 on the ring, 20 owned and not on it, 21 the same weapon, 30 worn (boots), 40 on the ring, not owned.
        for (item, row, name, slot, ammo) in [(10, 3u32, 100, 0, 30), (20, 5, 101, 0, 8), (21, 5, 101, 0, 8), (30, 6, 100, 1, 9), (40, 7, 101, 0, 5)] {
            self.ram[(ITEM_ROW + item) as usize] = row as u8;
            if item != 40 { self.ram[(OWNED + item) as usize] = 1; }
            self.w(AMMO + 4 * item, 7);
            let at = self.table(Table::Weapons) + row * ROW_BYTES;
            self.w(at + 4, name);
            self.w(at + 8, slot);
            self.h(at + 0x38, 0x7531);
            self.h(at + 0x8A, ammo);
        }
        self.w(RINGS[0], 10);
        self.w(RINGS[0] + 8, 40);
        self.w(RINGS[0] + 12, -1);
        self.w(HELD, 10);
        self.f(HERO + 0x80, 100.0);
        self.f(HERO + 0x84, 200.0);
        // The pause list: Weapons, then a row that cannot be chosen, then Options.
        let rows = 0x92_0000;
        let at = self.table(Table::Rows);
        self.w(at, rows as i32);
        self.w(at + 8, 0);
        self.w(at + 12, 3);
        for (i, text, on) in [(0, 102, 1), (1, 103, 0), (2, 103, 1)] {
            self.w(rows + i * PAUSE_ROW_BYTES + 4, text);
            self.ram[(rows + i * PAUSE_ROW_BYTES + 8) as usize] = on;
        }
        // The level's names, its objectives (open, hidden, done, the end) and its map icons.
        let level = self.level as u32;
        self.w(self.table(Table::Names) + level * 8, 104);
        self.w(self.table(Table::Names) + level * 8 + 4, 104);
        let list = 0x93_0000;
        self.w(self.table(Table::Objectives) + level * 4, list as i32);
        for (i, flags, state, text) in [(0, 0, 1, 105), (1, 2, 1, 106), (2, 0, 2, 106)] {
            let r = list + i * 0x30;
            self.h(r, 1);
            self.h(r + 0x18, flags);
            self.h(r + 0x1C + 2, text);
            self.h(r + 0x2C, state);
            self.h(r + 0x2E, 1);
        }
        let icons = 0x94_0000;
        self.w(self.table(Table::IconLists) + level * 4, icons as i32);
        let state = self.table(Table::Map);
        self.w(state + MAP_ICONS, icons as i32);
        for (i, flags, shown, x) in [(0, 0x80, 1, 0.25), (1, 1, 1, 0.5), (2, 0, 0, 0.5), (3, 0, 1, 7.0), (4, 4, 1, 0.5)] {
            let r = icons + i * 0x28;
            self.h(r + 4, flags);
            self.h(r + 6, MARKERS as i16);
            self.f(r + 0x18, x);
            self.f(r + 0x1C, 0.75);
            self.w(r + 0x24, shown);
        }
        // The fog: hidden but for the first byte's eight pixels.
        let fog = 0x95_0000;
        self.w(state + MAP_FOG, fog as i32);
        self.w(state + MAP_LOADED, 1);
        self.w(state + MAP_LEVEL, self.level);
        self.ram[fog as usize..fog as usize + FOG_BYTES].fill(0xFF);
        self.ram[fog as usize] = 0;
        for i in 0..SKILL_TOTAL {
            let row = self.table(Table::Skills) + i * 0x14;
            self.w(row + 4, 107);
            self.w(row + 8, 108);
            self.w(row + 12, i as i32);
        }
        self.ram[SKILLS as usize + 4] = 1;
        self.ram[TITANIUM as usize + 9] = 1;
        self.ram[TITANIUM as usize + 8] = 1;
        self.w(BOLTS, 12345);
        self.disc();
    }

    /// The disc: the table of contents, the level's header, its data (the HUD's pictures), its map.
    fn disc(&mut self) {
        let mut d = vec![0u8; 2048 * 2400];
        let put = |d: &mut Vec<u8>, at: usize, v: i32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let toc = 1001 * 2048;
        // A global header of 0x20 bytes, some padding, then the level table: another level, then this one.
        put(&mut d, toc, 0x20);
        for (k, sector) in [1002, 1003, 0, 1004, 1003, 0].into_iter().enumerate() { put(&mut d, toc + 0x28 + k * 8, sector); }
        for (sector, size, level) in [(1002, 0x60, self.level + 1), (1003, 0x1018, 0), (1004, 0x60, self.level)] {
            let at = sector * 2048;
            put(&mut d, at, size);
            put(&mut d, at + 4, 2100);
            put(&mut d, at + 8, level);
            put(&mut d, at + 0x10, 5);
        }
        let data = 2105 * 2048;
        let (header, bank) = hud(self.level);
        for (k, bytes, at) in [(3, &header, 0x100), (5, &bank, 0x4000)] {
            put(&mut d, data + k * 8, at as i32);
            put(&mut d, data + k * 8 + 4, bytes.len() as i32);
            d[data + at..data + at + bytes.len()].copy_from_slice(bytes);
        }
        // The map: 4 offsets, the pictures all colour 1 (not explored) and all colour 2.
        let mut map = vec![0u8; 16];
        for (k, at) in [(0, 16), (1, 16), (2, 16), (3, 16 + 512 * 512)] { put(&mut map, k * 4, at); }
        map.extend(vec![1u8; 512 * 512]);
        map.extend(vec![2u8; 512 * 512]);
        let at = 2140 * 2048;
        d[at..at + map.len()].copy_from_slice(&map);
        std::fs::write(self.folder.join("disc.iso"), &d).unwrap();
        self.w(TOC_BASE, 2100);
        self.w(TOC_MAPS[0] + self.level as u32 * 8, 40);
        self.w(TOC_MAPS[0] + self.level as u32 * 8 + 4, map.len().div_ceil(2048) as i32);
    }

    fn uya(&self) -> Uya {
        Uya::new(self.version, Some(self.folder.to_string_lossy().into_owned()), Calls {
            equip: |i| { EQUIPPED.store(i, Ordering::Relaxed); 1 },
            transform: |_| Some([0.0, 1.0, 512.0, -1.0]),
            place_icons: |_| true,
        })
    }
    /// Ticks until the disc's pictures and the map are in.
    fn settle(&mut self, uya: &mut Uya) {
        for _ in 0..400 {
            uya.tick(&self.mem(), Phase::Playing, self.level, None);
            if uya.map_key != 0 && !uya.marks.is_empty() { return; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the pictures did not come: hud {} map {}", uya.hud.is_some(), uya.map.is_some());
    }
}

impl Drop for World { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.folder); } }

/// A HUD with a weapon's icon, the markers and the backdrops of 40 levels: one 2x2 picture and one palette, in bank 1.
/// The header's counts are left wrong, as the reader works them out.
fn hud(_: i32) -> (Vec<u8>, Vec<u8>) {
    let mut h = vec![0u8; 0xB4];
    let mut icons = Vec::new();
    for (key, frames) in [(0x7531u16, 1u16), (BACKDROP, 40), (MARKERS as u16, 12), (0xFFFF, 0)] {
        for v in [key, frames, 0, 0] { icons.extend(v.to_le_bytes()); }
    }
    let frames = vec![0u8; 40 * 4];
    let offsets = [0xB4, 0xB4 + icons.len(), 0xB4 + icons.len() + frames.len(), 0xB4 + icons.len() + frames.len() + 8];
    for (k, at) in offsets.iter().enumerate() { h[4 + k * 4..8 + k * 4].copy_from_slice(&(*at as u32).to_le_bytes()); }
    for base in [0x14, 0x34] { for k in 1..8 { h[base + k * 4] = 1; } }
    h[0x58..0x5C].copy_from_slice(&1040u32.to_le_bytes());
    h.extend(icons);
    h.extend(frames);
    h.extend([0, 0, 0, 0x80, 0, 0, 0, 0]);
    h.extend([0, 4, 0, 0x80, 0, 0, 1, 1]);
    let mut bank: Vec<u8> = (0..=255u8).flat_map(|i| [i, 0, 0, 0x80]).collect();
    bank.extend([1, 2, 3, 4]);
    bank.resize(1040, 0);
    (h, bank)
}

fn json(s: &str) -> serde_json::Value { serde_json::from_str(s).unwrap() }

fn plays(version: Version, level: i32) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(version, level);
    let mut uya = w.uya();
    w.settle(&mut uya);
    let j = json(&uya.json);
    assert_eq!((&j["enabled"], &j["uya"]), (&true.into(), &true.into()));
    let pages = j["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2, "one ring and the weapon off it: {pages:?}");
    let slot = &pages[0]["slots"][0];
    assert_eq!((slot["id"].as_i64(), slot["name"].as_str(), slot["key"].as_i64()), (Some(10), Some("Shock Blaster"), Some(COLOURED_KEY as i64)));
    assert_eq!((slot["ammo"].as_i64(), slot["max"].as_i64(), slot["selected"].as_bool(), slot["enabled"].as_bool()), (Some(7), Some(30), Some(true), Some(true)));
    assert_eq!((pages[0]["slots"][2]["id"].as_i64(), pages[0]["slots"][2]["enabled"].as_bool()), (Some(40), Some(false)));
    assert_eq!(pages[0]["slots"][3]["id"], 0);
    assert_eq!((pages[1]["slots"][0]["id"].as_i64(), pages[1]["slots"][0]["name"].as_str()), (Some(20), Some("Nitro Launcher")));
    assert_eq!(pages[1]["slots"][1]["id"], 0);
    // The map: explored where the fog is lifted, the hero through the transform, one marker shown.
    let map = &j["map"];
    assert!((map["hero"][0].as_f64().unwrap() - 100.0 / 512.0).abs() < 1e-5 && (map["hero"][1].as_f64().unwrap() - 312.0 / 512.0).abs() < 1e-5);
    let key = map["key"].as_i64().unwrap() as i32;
    let px = uya.icons[&key].clone();
    assert_eq!((px.len(), px[2 + 7] as u32, px[2 + 8] as u32), (2 + 512 * 512, 0xFF02_0000, 0xFF01_0000));
    assert_eq!(map["marks"].as_array().unwrap().len(), 1);
    assert_eq!((map["marks"][0][1].as_f64(), map["marks"][0][3].as_bool()), (Some(0.25), Some(true)));
    assert!(uya.icons.contains_key(&(map["marks"][0][0].as_i64().unwrap() as i32)));
    // More explored: a new picture under a new key, the old one dropped.
    w.ram[0x95_0001] = 0;
    for _ in 0..200 { uya.tick(&w.mem(), Phase::Playing, level, None); }
    assert!(uya.map_key != key && !uya.icons.contains_key(&key));
    assert_eq!(uya.icons[&uya.map_key][2 + 15] as u32, 0xFF02_0000);

    let c = json(&uya.companion);
    assert_eq!((c["menu"].as_bool(), c["mode"].as_i64(), c["mapTitle"].as_str()), (Some(false), Some(0), Some("PLANET CAF\u{E091}")));
    assert_eq!(c["objectives"], serde_json::json!(["Find the general"]));
    let k = &c["collectibles"];
    assert_eq!((k["goldFound"].as_i64(), k["skillFound"].as_i64(), k["skills"].as_array().unwrap().len()), (Some(2), Some(1), 30));
    assert_eq!((k["skills"][4]["complete"].as_bool(), k["skills"][4]["instruction"].as_str()), (Some(true), Some("Do it")));

    // Taps: an owned weapon is asked for; one not owned, an old wheel's, and any off Ratchet's feet are not.
    let tap = |w: &mut World, uya: &mut Uya, phase, slot, id, old| {
        EQUIPPED.store(0, Ordering::Relaxed);
        let generation = uya.generation - old;
        uya.tick(&w.mem(), phase, level, Some((slot, id, generation)));
        EQUIPPED.load(Ordering::Relaxed)
    };
    assert_eq!(tap(&mut w, &mut uya, Phase::Playing, 8, 20, 0), 20);
    assert_eq!(tap(&mut w, &mut uya, Phase::Playing, 2, 40, 0), 0);
    assert_eq!(tap(&mut w, &mut uya, Phase::Playing, 0, 20, 0), 0);
    assert_eq!(tap(&mut w, &mut uya, Phase::Playing, 0, 10, 1), 0);
    assert_eq!(tap(&mut w, &mut uya, Phase::Menu, 0, 10, 0), 0);
    w.w(HERO_STATE, 0x31);
    assert_eq!(tap(&mut w, &mut uya, Phase::Playing, 0, 10, 0), 0);
    w.w(HERO_STATE, 0);
    w.ram[HERO_BODY as usize] = 1;
    assert_eq!(tap(&mut w, &mut uya, Phase::Playing, 0, 10, 0), 0);
    w.ram[HERO_BODY as usize] = 0;

    // The pause list, a page of it, play again.
    let pause = w.table(Table::Pause);
    let ticks = |w: &mut World, uya: &mut Uya, phase| for _ in 0..6 { uya.tick(&w.mem(), phase, level, None); };
    ticks(&mut w, &mut uya, Phase::Menu);
    assert!(!uya.menu_open, "a menu that is not the pause menu");
    w.w(pause, 1);
    ticks(&mut w, &mut uya, Phase::Menu);
    assert!(uya.menu_open && uya.menu_up);
    let c = json(&uya.companion);
    let rows: Vec<_> = c["start"]["rows"].as_array().unwrap().iter().map(|r| r["label"].as_str().unwrap()).collect();
    assert_eq!((rows, c["start"]["bolts"].as_i64()), (vec!["Weapons", "Options", "Options"], Some(12345)));
    assert!(uya.choose(&w.mem(), 2) && !uya.choose(&w.mem(), 1) && !uya.choose(&w.mem(), 3) && !uya.choose(&w.mem(), -1));
    let cursor = w.table(Table::Rows) + 8;
    assert_eq!(w.mem().i32(cursor), 2);
    w.w(pause, 0);
    ticks(&mut w, &mut uya, Phase::Menu);
    assert!(uya.menu_open && !uya.menu_up && !uya.choose(&w.mem(), 0));
    assert_eq!(json(&uya.companion)["start"]["title"], "Options");
    ticks(&mut w, &mut uya, Phase::Playing);
    assert!(!uya.menu_open);

    // A scene offers Skip; outside a level, and in multiplayer, there is no companion.
    ticks(&mut w, &mut uya, Phase::Scene);
    assert_eq!((json(&uya.json)["enabled"].as_bool(), json(&uya.companion)["mode"].as_i64()), (Some(false), Some(1)));
    for (phase, level) in [(Phase::Away, level), (Phase::Playing, 40), (Phase::Playing, 0), (Phase::Playing, -1)] {
        uya.tick(&w.mem(), phase, level, None);
        assert_eq!(json(&uya.json)["enabled"], false);
    }
}

#[test]
fn plays_on_ntsc() { plays(Version::Ntsc, 1); plays(Version::Ntsc, 9); }

#[test]
fn plays_on_pal() { plays(Version::Pal, 4); }

#[test]
fn vidcomics_do_not_equip() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(Version::Ntsc, 30);
    let mut uya = w.uya();
    w.settle(&mut uya);
    EQUIPPED.store(0, Ordering::Relaxed);
    let generation = uya.generation;
    uya.tick(&w.mem(), Phase::Playing, 30, Some((0, 10, generation)));
    assert_eq!(EQUIPPED.load(Ordering::Relaxed), 0);
}

/// Memory that is not what is expected (here noise, on every level): no panic, no read outside it.
#[test]
fn survives_noise() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (seed, version) in [(1u64, Version::Ntsc), (2, Version::Pal), (3, Version::Ntsc)] {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut ram = vec![0u8; RAM as usize + 64];
        for c in ram.chunks_exact_mut(4) {
            x ^= x << 13; x ^= x >> 7; x ^= x << 17;
            // Half of the words are pointers into memory, some near its end.
            let v = match x & 7 { 0..=2 => (x >> 32) as u32 % RAM, 3 => RAM - 1 - ((x >> 32) as u32 % 64), 4 => (x >> 32) as u32 % 64, _ => (x >> 32) as u32 };
            c.copy_from_slice(&v.to_le_bytes());
        }
        let mem = Mem::new(ram.as_mut_ptr(), None).with_levels(Some(moved));
        let mut uya = Uya::new(version, None, Calls { equip: |_| 1, transform: |_| Some([f32::NAN; 4]), place_icons: |_| true });
        for level in 0..45 {
            for tick in 0..70 {
                let phase = [Phase::Playing, Phase::Menu, Phase::Scene][tick / 6 % 3];
                let generation = uya.generation;
                uya.tick(&mem, phase, level, (tick % 10 == 0).then_some((tick / 10, 5, generation)));
                uya.choose(&mem, 0);
            }
        }
    }
}

#[test]
fn a_bad_disc_is_refused() {
    assert!(parse_map(&[0; 64]).is_err() && parse_hud(vec![0; 0xB4], &Default::default()).is_err());
    assert!(load_hud("no such folder", 1).is_err());
    for icon in [star_icon(), planet_icon()] {
        let alpha = |x: usize, y: usize| (icon[2 + y * 32 + x] as u32) >> 24;
        assert_eq!((alpha(16, 16), alpha(0, 0), alpha(31, 31)), (255, 0, 0));
    }
    let star = star_icon();
    // Point up: covered near the top's middle, not at the bottom's.
    assert!((star[2 + 3 * 32 + 16] as u32) >> 24 > 0 && (star[2 + 29 * 32 + 16] as u32) >> 24 == 0);
}

/// Every level's pictures and the map's palette on a real disc: `DS_RAC3_DISC=<image or OpenRAC's folder> cargo test -- --ignored`.
#[test]
#[ignore = "needs a disc"]
fn reads_a_real_disc() {
    let disc = std::env::var("DS_RAC3_DISC").expect("DS_RAC3_DISC");
    let mut bad = Vec::new();
    for level in LEVELS.filter(|&l| !level_name(l).is_empty()) {
        match load_hud(&disc, level) {
            Ok(h) => {
                if level == 2 { for i in &h.icons { for f in 0..i.frame_count.min(24) as i32 { if let Some(p) = picture(&h, i.id, f) { crate::art::tests_dump(&format!("uya_{:04X}_{f:02}.raw", i.id), &p); } } } }
                let read = h.icons.iter().filter(|i| i.id != 0xFFFF && picture(&h, i.id, 0).is_some()).count();
                let palette = backdrop_palette(&h, level).is_some();
                eprintln!("level {level}: {} pictures, {read} read, map palette {palette}", h.icons.len() - 1);
                if read == 0 || read + 1 < h.icons.len() || (level < FIRST_VIDCOMIC && !palette) { bad.push(format!("level {level}: {read} of {}, palette {palette}", h.icons.len() - 1)); }
            }
            Err(e) => bad.push(format!("level {level}: {e}")),
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// What the companion's canvas is given with a real disc's pictures, font and shapes, written to `DS_DUMP`/uya for a
/// look: `DS_RAC3_DISC=<image> DS_DUMP=<folder> cargo test -- --ignored`.
#[test]
#[ignore = "needs a disc"]
fn writes_a_preview() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let disc = std::env::var("DS_RAC3_DISC").expect("DS_RAC3_DISC");
    let mut w = World::new(Version::Ntsc, 2);
    // The real table of contents, as the game has it in memory: the real map.
    let toc = DiscImage::open(&disc).unwrap().read_at(1001 * 2048, 0x6200).unwrap();
    w.ram[TOC as usize..TOC as usize + toc.len()].copy_from_slice(&toc);
    let names: [&[u8]; 8] = [b"Shock Blaster", b"Nitro Launcher", b"N60 Storm", b"Plasma Whip", b"Infector", b"Suck Cannon", b"Spitting Hydra", b"Agents of Doom"];
    let texts = w.table(Table::Skills);
    for i in 0..SKILL_TOTAL { w.w(texts + i * 0x14 + 4, 200 + i as i32 % 8); }
    for (i, name) in names.iter().enumerate() {
        let (i, item) = (i as u32, i as u32 + 50);
        let string = STRINGS + 0x1000 + i * 64;
        w.ram[string as usize..string as usize + name.len()].copy_from_slice(name);
        w.w(TEXTS + (20 + i) * 16, string as i32);
        w.w(TEXTS + (20 + i) * 16 + 4, 200 + i as i32);
        w.ram[(ITEM_ROW + item) as usize] = 20 + i as u8;
        w.ram[(OWNED + item) as usize] = (i != 6) as u8;
        w.w(AMMO + 4 * item, 4 + i as i32 * 5);
        let at = w.table(Table::Weapons) + (20 + i) * ROW_BYTES;
        w.w(at + 4, 200 + i as i32);
        w.w(at + 8, 0);
        w.h(at + 0x38, [0xEA69u16, 0xEA6A, 0xEA71, 0xEA73, 0xEA77, 0xEAA1, 0xEAB0, 0xEAC6][i as usize] as i16);
        w.h(at + 0x8A, 40);
        w.w(RINGS[0] + 4 * i, item as i32);
    }
    w.w(w.table(Table::TextInfo) + 0x2C, 40);
    w.w(HELD, 51);
    w.f(HERO + 0x80, 230.0);
    w.f(HERO + 0x84, 260.0);
    let mut uya = w.uya();
    uya.disc = Some(disc);
    for _ in 0..4000 {
        uya.tick(&w.mem(), Phase::Playing, 2, None);
        if uya.art.is_some() && uya.map_key != 0 && uya.hud.is_some() { break; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    for _ in 0..60 { uya.tick(&w.mem(), Phase::Playing, 2, None); }
    assert_eq!(json(&uya.json)["art"], true);
    let play = (uya.json.clone(), uya.companion.clone());
    w.w(w.table(Table::Pause), 1);
    for _ in 0..6 { uya.tick(&w.mem(), Phase::Menu, 2, None); }
    crate::art::tests_preview("uya", play, (uya.json.clone(), uya.companion.clone()), &uya.icons);
}
