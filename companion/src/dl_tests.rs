//! crate::dl against a made-up game: 32 MB of memory laid out as the decomp says, and a disc with one level and its map.
//! This checks the reader against the layout it was written from, not against the real game.

use super::*;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

static EQUIPPED: AtomicI32 = AtomicI32::new(0);
/// The tests share EQUIPPED.
static ONE: Mutex<()> = Mutex::new(());

/// The level's data in these tests: 0x40 further on than the boot program's. Only what moves may be asked for.
unsafe extern "C" fn moved(address: u32) -> u32 { assert!(address >= MOVED.0, "{address:#x} does not move"); address + 0x40 }

const HERO: u32 = 0xA0_0000;
const INVENTORY: u32 = 0xA1_0000;
const RECORDS: u32 = 0x90_0000;
const STRINGS: u32 = 0x91_0000;
const ROWS: u32 = 0x92_0000;

struct World { ram: Vec<u8>, version: Version, level: i32, folder: std::path::PathBuf }

impl World {
    fn new(version: Version, level: i32) -> World {
        static MADE: AtomicI32 = AtomicI32::new(0);
        let folder = std::env::temp_dir().join(format!("ds-dl-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&folder).unwrap();
        let mut w = World { ram: vec![0; RAM as usize], version, level, folder };
        w.fill();
        w
    }
    fn mem(&mut self) -> Mem { Mem::new(self.ram.as_mut_ptr(), Some(moved)) }
    fn at(&self, p: Place) -> u32 {
        let (a, start) = if self.version == Version::Pal { (p.1, MOVED.1) } else { (p.0, MOVED.0) };
        if a >= start { a + 0x40 } else { a }
    }
    fn b(&mut self, at: u32, v: u8) { self.ram[at as usize] = v; }
    fn h(&mut self, at: u32, v: i16) { self.ram[at as usize..at as usize + 2].copy_from_slice(&v.to_le_bytes()); }
    fn w(&mut self, at: u32, v: i32) { self.ram[at as usize..at as usize + 4].copy_from_slice(&v.to_le_bytes()); }
    fn f(&mut self, at: u32, v: f32) { self.w(at, v.to_bits() as i32); }

    fn fill(&mut self) {
        // Texts 100 on; the ids are shorts, their record's other half is not looked at.
        let texts: [&[u8]; 8] = [b"Dual Vipers", b"\x0BThe\x08 Arbiter", b"Close and Personal", b"Skill A", b"Do it", b"Missions", b"Star Map", b"Caf\x80\x12"];
        self.w(self.at(TEXTS), RECORDS as i32);
        self.w(self.at(TEXT_INFO) + 0x18, texts.len() as i32);
        for (i, t) in texts.iter().enumerate() {
            let (record, string) = (RECORDS + i as u32 * 16, STRINGS + i as u32 * 64);
            self.ram[string as usize..string as usize + t.len()].copy_from_slice(t);
            self.w(record, string as i32);
            self.h(record + 4, 100 + i as i16);
            self.h(record + 6, 77);
        }
        // The hero is the second of the list: the first is another console's.
        self.w(self.at(HEROES), 0xB0_0000);
        self.w(0xB0_0000 + HERO_MOBY, 0x50_0000);
        self.w(self.at(HEROES) + 4, HERO as i32);
        self.b(HERO + HERO_LOCAL, 1);
        self.w(HERO + HERO_MOBY, 0x51_0000);
        self.w(HERO + HERO_INVENTORY, INVENTORY as i32);
        self.f(HERO + HERO_HEALTH, 50.0);
        self.w(HERO + HERO_HELD[0], 2);
        self.f(HERO + HERO_POSITION, 150.0);
        self.f(HERO + HERO_POSITION + 4, 75.0);
        // Items: 2 and 4 owned, 5 not, 11 owned but the multiplayer's; page 1 has 2 up, 4 right, 5 down.
        for id in 0..32 { self.h(INVENTORY + INVENTORY_ITEMS + id * ITEM_BYTES, -1); }
        for (id, name, ammo, most) in [(2u32, 100, 120, 200), (4, 101, 3, 8), (5, 101, 0, 8), (11, 101, 0, 0)] {
            let item = INVENTORY + INVENTORY_ITEMS + id * ITEM_BYTES;
            if id != 5 { self.h(item, 2); }
            self.h(item + 2, ammo);
            let row = self.at(WEAPONS) + id * 0xB0;
            self.h(row + 8, name);
            self.h(row + 0x36, 0x7531);
            self.h(row + 0x42, most);
        }
        // Two ammo mods on the Arbiter, one of another kind.
        for (k, kind) in [(0, 2), (3, 2), (9, 1)] { self.b(INVENTORY + INVENTORY_ITEMS + 4 * ITEM_BYTES + 0x14 + k * 4, kind); }
        self.w(self.at(AMMO_BONUS) + 4 * 4, 3);
        // The wheel as a 3 x 3 grid of sectors, its columns numbered by rows; the stick's 32 directions from the right.
        for (sector, slot) in [0, 1, 2, 3, 0, 4, 5, 6, 7].into_iter().enumerate() { self.w(self.at(SECTOR_SLOTS) + sector as u32 * 4, slot); }
        for i in 0..32u32 { self.b(self.at(DIRECTIONS) + i, [5, 8, 7, 6, 3, 0, 1, 2][((i + 2) / 4 % 8) as usize]); }
        for (page, slot, id) in [(0, 1, 2), (0, 4, 4), (0, 6, 5), (1, 0, 11)] { self.w(self.at(PAGES) + page * 0x20 + slot * 4, id); }
        // The map: 200 x 100 in the world about (100, 50), its picture number the level's.
        let map = self.at(MAP);
        self.w(map + 4, self.level % 20);
        for (o, v) in [(0x10, 100.0), (0x14, 50.0), (0x18, 200.0), (0x1C, 100.0)] { self.f(map + o, v); }
        // Marks: the hero's own, a mission's in its kind's colour, one free, one off the map, one in its own colour.
        for i in 0..64 { let m = self.at(MARKS) + i * 0x1C; self.h(m, -1); }
        for (i, kind, row, x, y, moby) in [(0, 0, -1, 150.0, 75.0, 0x51_0000), (1, 3, -1, 0.0, 50.0, 0), (3, 3, -1, 900.0, 50.0, 0), (4, 5, 2, 200.0, 50.0, 0)] {
            let m = self.at(MARKS) + i * 0x1C;
            self.h(m, kind);
            self.w(m + 4, row);
            self.f(m + 8, x);
            self.f(m + 0xC, y);
            self.w(m + 0x14, moby);
        }
        for kind in [3, 5] {
            let k = self.at(MARK_KINDS) + kind * 0x10;
            self.w(k, 0x7531);
            self.b(k + 4, 1);
            self.b(k + 5, 3);
        }
        self.w(self.at(COLOURS) + 16 + 12, 0x8000_0040u32 as i32);
        self.w(self.at(COLOURS) + 32 + 12, 0x8080_8080u32 as i32);
        // The level's missions: set 1, its first mission 20; the one played is its second.
        for l in 0..20 { self.w(self.at(LEVEL_SETS) + l * 4, if l == self.level as u32 % 20 { 1 } else { 2 }); }
        self.w(self.at(SETS) + 0x38 + 0x10, 20);
        self.w(self.at(SETS) + 0x70 + 0x10, 50);
        self.w(self.at(MISSION), 1);
        self.h(self.at(MISSIONS) + 21 * 0x60 + 8, 102);
        // Points: 5 and 7 counted, 9 of one not offered, 4 of level 1's qualifications.
        let done = self.at(MISSIONS_DONE);
        let own = (self.level as u32 % 20 - 1) * 0x304;
        for (m, points) in [(10, 5), (11, 7), (12, 9)] { self.b(done + own + m * 12 + 10, points); }
        self.w(self.at(MISSIONS) + 32 * 0x60 + 0x18, 1);
        self.b(done + 3 * 12 + 10, 4);
        // The skill points: every level's, in no order; this level's bit 4 done, and three of level 14's.
        for i in 0..SKILL_RECORDS {
            let r = self.at(SKILLS) + i * 0x30;
            self.w(r, if i % 16 == 15 { -1 } else { (i / 16) as i32 * 30 + (i % 16) as i32 });
            self.h(r + 0xC, 103);
            self.h(r + 0x10, 104);
        }
        let skills = self.at(SKILLS_DONE);
        self.w(skills + 13 * 4, 7);
        self.w(skills + (self.level as u32 % 20 - 1) * 4, 0x10);
        self.w(self.at(PROGRESS), 12345);
        // The pause list: Missions, one that cannot be chosen, Star Map.
        let list = self.at(LIST);
        self.b(list + 0x24, 1);
        self.w(list + 0x30, 3);
        self.w(list + 0x3C, ROWS as i32);
        for (i, text, on) in [(0, 5, 1), (1, 7, 0), (2, 6, 1)] {
            self.b(ROWS + i * 12, on);
            self.w(ROWS + i * 12 + 4, (STRINGS + text * 64) as i32);
        }
        self.disc();
    }

    fn disc(&self) {
        let mut d = vec![0u8; 2048 * 1400];
        let put = |d: &mut Vec<u8>, at: usize, v: i32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let toc = TOC as usize;
        // Two levels (the second is this one), three headers each; then the maps.
        for (k, sector) in [1101, 1100, 0, 0, 1102, 1101].into_iter().enumerate() { put(&mut d, toc + TOC_LEVELS as usize + k * 8, sector); }
        for (sector, size, level) in [(1100, 0xC68, self.level + 1), (1101, 0x1018, self.level), (1102, 0xC68, self.level)] {
            for (o, v) in [(0, size), (4, 1200), (8, level), (0x18, 5)] { put(&mut d, sector * 2048 + o, v); }
        }
        let data = 1205 * 2048;
        let (header, bank) = hud();
        for (k, bytes, at) in [(4, &header, 0x100), (6, &bank, 0x4000)] {
            put(&mut d, data + k * 8, at as i32);
            put(&mut d, data + k * 8 + 4, bytes.len() as i32);
            d[data + at..data + at + bytes.len()].copy_from_slice(bytes);
        }
        let map = map_file(0x14, 64, 32, &[0x21; 1024]);
        put(&mut d, toc + TOC_BASE as usize, 1290);
        put(&mut d, toc + TOC_MAPS as usize + (self.level as usize % 20 - 1) * 8, 10);
        put(&mut d, toc + TOC_MAPS as usize + (self.level as usize % 20 - 1) * 8 + 4, 1);
        d[1300 * 2048..1300 * 2048 + map.len()].copy_from_slice(&map);
        std::fs::write(self.folder.join("disc.iso"), &d).unwrap();
    }

    fn dl(&self) -> Dl { Dl::new(self.version, Some(self.folder.to_string_lossy().into_owned()), |i| { EQUIPPED.store(i, Ordering::Relaxed); 1 }) }
    /// Ticks until the disc's pictures and the map are in.
    fn settle(&mut self, dl: &mut Dl) {
        for _ in 0..400 {
            dl.tick(&self.mem(), Phase::Playing, self.level, None);
            if dl.map_key != 0 && json(&dl.json)["map"]["marks"].as_array().map_or(0, |m| m.len()) == 2 { return; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the pictures did not come: hud {} map {}", dl.hud.is_some(), dl.map.is_some());
    }
}

impl Drop for World { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.folder); } }

/// A picture file whose colour i is (i, 0, 0).
fn map_file(kind: i32, width: i32, height: i32, pixels: &[u8]) -> Vec<u8> {
    let mut p = b"2FIP".to_vec();
    for v in [0, width, height, kind, 0, 0, 0] { p.extend(v.to_le_bytes()); }
    for i in 0..if kind & 0x7F == 0x14 { 16u8 } else { 255 } { p.extend([i, 0, 0, 0x80]); }
    if kind & 0x7F == 0x13 { p.extend([255, 0, 0, 0x80]); }
    p.extend(pixels);
    p
}

/// A HUD with one icon, 0x7531, whose record is (number, frame) as words: a 2x2 picture and one palette, in bank 1.
fn hud() -> (Vec<u8>, Vec<u8>) {
    let mut h = vec![0u8; 0xB4];
    for (k, at) in [0xB4u32, 0xC4, 0xC8, 0xD0].iter().enumerate() { h[4 + k * 4..8 + k * 4].copy_from_slice(&at.to_le_bytes()); }
    for base in [0x14, 0x34] { for k in 1..8 { h[base + k * 4] = 1; } }
    for v in [0x7531u32, 0, 0xFFFF, 0, 0, 0x8000_0000, 0, 0x8000_0400] { h.extend(v.to_le_bytes()); }
    h.extend([0, 0, 1, 1]);
    let mut bank: Vec<u8> = (0..=255u8).flat_map(|i| [i, i, i, 0x80]).collect();
    bank.extend([1, 2, 3, 0x40]);
    bank.resize(1040, 0);
    (h, bank)
}

fn json(s: &str) -> serde_json::Value { serde_json::from_str(s).unwrap() }

fn plays(version: Version, level: i32) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(version, level);
    let mut dl = w.dl();
    w.settle(&mut dl);
    let j = json(&dl.json);
    assert_eq!((&j["enabled"], &j["dl"], j["held"].as_i64()), (&true.into(), &true.into(), Some(2)));
    let pages = j["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 1, "the second page has only the multiplayer's: {pages:?}");
    let slots = &pages[0]["slots"];
    let near = |v: &serde_json::Value, want: f64| assert!((v.as_f64().unwrap() - want).abs() < 1e-3, "{v} is not {want}");
    // Up, right, and the empty one down; the corner between.
    for (slot, x, y) in [(1, 100.0, 28.0), (4, 172.0, 100.0), (6, 100.0, 172.0), (3, 28.0, 100.0), (2, 150.9117, 49.0883)] { near(&slots[slot]["x"], x); near(&slots[slot]["y"], y); }
    let s = &slots[1];
    assert_eq!((s["id"].as_i64(), s["name"].as_str(), s["ammo"].as_i64(), s["max"].as_i64()), (Some(2), Some("Dual Vipers"), Some(120), Some(200)));
    // Its picture in the menus' own tint, 0xC8 of 0x80: a pixel of 2 is 3 there.
    assert_eq!(dl.icons[&(s["key"].as_i64().unwrap() as i32)][3], 0xFF03_0303u32 as i32);
    assert_eq!((s["selected"].as_bool(), s["enabled"].as_bool()), (Some(true), Some(true)));
    let s = &slots[4];
    assert_eq!((s["id"].as_i64(), s["name"].as_str(), s["max"].as_i64(), s["selected"].as_bool()), (Some(4), Some("The Arbiter"), Some(14), Some(false)));
    assert_eq!(slots[6]["id"], 0, "not owned");
    assert_eq!(dl.icons[&0x7531][2..], [0xFF01_0101u32 as i32, 0xFF02_0202u32 as i32, 0xFF03_0303u32 as i32, 0xFF40_4040u32 as i32]);

    // The map: twice as wide as high, so in the middle half of the square; the hero three quarters across, a quarter down
    // the picture; marks in their colours, the last kind first.
    let map = &j["map"];
    near(&map["hero"][0], 0.75);
    near(&map["hero"][1], 0.375);
    near(&map["dir"][0], 1.0);
    let px = &dl.icons[&(map["key"].as_i64().unwrap() as i32)];
    assert_eq!((px.len(), px[2], px[2 + 127 * 512 + 256], px[2 + 384 * 512 + 256]), (2 + 512 * 512, 0, 0, 0));
    assert!(px[2 + 128 * 512] != 0 && px[2 + 383 * 512 + 511] != 0);
    let marks = map["marks"].as_array().unwrap();
    near(&marks[0][1], 1.0);
    near(&marks[1][1], 0.0);
    let pixel = |m: usize| dl.icons[&(marks[m][0].as_i64().unwrap() as i32)][2 + 3] as u32;
    assert_eq!((pixel(0), pixel(1)), (0xFF40_4040, 0xFF20_0000));

    let c = json(&dl.companion);
    assert_eq!((c["menu"].as_bool(), c["mode"].as_i64(), c["mapTitle"].as_str()), (Some(false), Some(0), Some(level_name(level).to_uppercase().as_str())));
    assert_eq!(c["objectives"], serde_json::json!(["Close and Personal"]));
    let k = &c["collectibles"];
    assert_eq!((k["goldFound"].as_i64(), k["goldTotal"].as_i64(), k["skillFound"].as_i64(), k["skillTotal"].as_i64()), (Some(12), Some(445), Some(4), Some(165)));
    let done: Vec<_> = k["skills"].as_array().unwrap().iter().map(|s| s["complete"].as_bool().unwrap()).collect();
    assert_eq!((done.len(), done.iter().position(|&d| d), done.iter().filter(|&&d| d).count()), (15, Some(4), 1));
    assert_eq!((k["skills"][4]["name"].as_str(), k["skills"][4]["instruction"].as_str()), (Some("Skill A"), Some("Do it")));

    // Taps: a weapon he has is asked for; one he has not, an empty slot, an old wheel's, and any while he cannot, are not.
    let tap = |w: &mut World, dl: &mut Dl, phase, slot, id, old| {
        EQUIPPED.store(0, Ordering::Relaxed);
        let generation = dl.generation - old;
        dl.tick(&w.mem(), phase, level, Some((slot, id, generation)));
        EQUIPPED.load(Ordering::Relaxed)
    };
    assert_eq!(tap(&mut w, &mut dl, Phase::Playing, 4, 4, 0), 4);
    for (slot, id, old) in [(6, 5, 0), (6, 0, 0), (4, 2, 0), (4, 4, 1), (9, 11, 0), (99, 4, 0)] { assert_eq!(tap(&mut w, &mut dl, Phase::Playing, slot, id, old), 0); }
    assert_eq!(tap(&mut w, &mut dl, Phase::Menu, 4, 4, 0), 0);
    for (word, v) in [(HERO_STATE, 0x68), (HERO_VEHICLE, 0x52_0000), (HERO_LOCKED, 1), (HERO_HEALTH, 0)] {
        let kept = w.mem().i32(HERO + word);
        w.w(HERO + word, v);
        assert_eq!(tap(&mut w, &mut dl, Phase::Playing, 4, 4, 0), 0, "hero +{word:#x}");
        w.w(HERO + word, kept);
    }
    assert_eq!(tap(&mut w, &mut dl, Phase::Playing, 4, 4, 0), 4);

    // The pause menu's list, a page of it without one, play again.
    let ticks = |w: &mut World, dl: &mut Dl, phase| for _ in 0..6 { dl.tick(&w.mem(), phase, level, None); };
    ticks(&mut w, &mut dl, Phase::Menu);
    assert!(!dl.menu_open, "a menu that is not the pause menu");
    let mode = w.at(MODE);
    w.w(mode, MODE_PAUSE);
    ticks(&mut w, &mut dl, Phase::Menu);
    assert!(dl.menu_open && dl.menu_up);
    let c = json(&dl.companion);
    let rows: Vec<_> = c["start"]["rows"].as_array().unwrap().iter().map(|r| r["label"].as_str().unwrap()).collect();
    assert_eq!((rows, c["start"]["bolts"].as_i64()), (vec!["Missions", "Caf\u{E091}", "Star Map"], Some(12345)));
    assert!(dl.choose(&w.mem(), 2) && !dl.choose(&w.mem(), 1) && !dl.choose(&w.mem(), 3) && !dl.choose(&w.mem(), -1));
    let list = w.at(LIST);
    assert_eq!(w.mem().i32(list + 0x2C), 2);
    w.b(list + 0x24, 0);
    ticks(&mut w, &mut dl, Phase::Menu);
    assert!(dl.menu_open && !dl.menu_up && !dl.choose(&w.mem(), 0));
    ticks(&mut w, &mut dl, Phase::Playing);
    assert!(!dl.menu_open);

    // Another picture of the map (none on the disc): no map, and the old one dropped.
    let (map, key) = (w.at(MAP), dl.map_key);
    w.w(map + 4, 3);
    ticks(&mut w, &mut dl, Phase::Playing);
    assert!(json(&dl.json)["map"].is_null() && !dl.icons.contains_key(&key));

    // A scene offers Skip; outside the campaign there is no companion.
    ticks(&mut w, &mut dl, Phase::Scene);
    assert_eq!((json(&dl.json)["enabled"].as_bool(), json(&dl.companion)["mode"].as_i64()), (Some(false), Some(1)));
    for (phase, level) in [(Phase::Away, level), (Phase::Playing, 41), (Phase::Playing, 0), (Phase::Playing, 99), (Phase::Playing, 3), (Phase::Playing, -1)] {
        dl.tick(&w.mem(), phase, level, None);
        assert_eq!(json(&dl.json)["enabled"], false);
    }
    let online = w.at(ONLINE);
    w.w(online, 1);
    dl.tick(&w.mem(), Phase::Playing, level, None);
    assert_eq!(json(&dl.json)["enabled"], false);
}

#[test]
fn plays_on_ntsc() { plays(Version::Ntsc, 2); plays(Version::Ntsc, 8); }

#[test]
fn plays_on_pal() { plays(Version::Pal, 11); }

/// Memory that is not what is expected (here noise, on every level): no panic, no read outside it.
#[test]
fn survives_noise() {
    unsafe extern "C" fn anywhere(address: u32) -> u32 { address.wrapping_mul(0x9E37_79B1) >> 4 }
    for (seed, version, relocate) in [(1u64, Version::Ntsc, moved as crate::mem::Relocate), (2, Version::Pal, moved), (3, Version::Ntsc, anywhere)] {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut ram = vec![0u8; RAM as usize + 64];
        for c in ram.chunks_exact_mut(4) {
            x ^= x << 13; x ^= x >> 7; x ^= x << 17;
            // Half of the words are pointers into memory, some near its end.
            let v = match x & 7 { 0..=2 => (x >> 32) as u32 % RAM, 3 => RAM - 1 - ((x >> 32) as u32 % 64), 4 => (x >> 32) as u32 % 64, _ => (x >> 32) as u32 };
            c.copy_from_slice(&v.to_le_bytes());
        }
        let mem = Mem::new(ram.as_mut_ptr(), Some(relocate));
        let mut dl = Dl::new(version, None, |_| 1);
        for level in -1..45 {
            for tick in 0..70u32 {
                // Sound enough for the parts behind the first checks to run.
                if tick == 6 {
                    for (p, v) in [(ONLINE, 0), (MODE, MODE_PAUSE), (LEVEL_SETS, 1), (MISSION, 5)] { mem.write_i32(dl.at(&mem, p), v); }
                    mem.write_i32(dl.at(&mem, TEXT_INFO) + 0x18, 0x8000);
                    mem.write_i32(dl.at(&mem, TEXTS), 0x100_0000);
                    dl.map = Some(Picture { width: 16, height: 16, pixels: vec![1; 256] });
                    for (o, v) in [(0x10, 1.0f32), (0x14, 2.0), (0x18, 5e5), (0x1C, 3.0)] { mem.write_i32(dl.at(&mem, MAP) + o, v.to_bits() as i32); }
                }
                let phase = [Phase::Playing, Phase::Menu, Phase::Scene][tick as usize / 6 % 3];
                let generation = dl.generation;
                dl.tick(&mem, phase, level, (tick % 10 == 0).then_some((tick as usize / 10, 5, generation)));
                dl.choose(&mem, 0);
            }
        }
    }
}

/// The pictures' layouts, against what OpenRAC's own extractor (pictures.py, level.py) makes of the same bytes.
#[test]
fn unswizzles_as_the_extractor_does() {
    let fnv = |b: &[u8]| b.iter().fold(0x811C_9DC5u32, |h, &c| (h ^ c as u32).wrapping_mul(0x0100_0193));
    let bytes = |n: usize| (0..n).map(|i| (i * 7 + i / 5 + i / 256 * 3) as u8).collect::<Vec<_>>();
    for (w, h, four, eight) in [(64, 32, 0x005D_9501, 0x18A0_A122), (256, 128, 0xB9EF_9A96, 0xFA0D_0902), (128, 256, 0x2DF6_4E2E, 0x18FC_EFAE)] {
        assert_eq!((fnv(&unswizzle4(&bytes(w * h / 2), w, h)), fnv(&unswizzle8(&bytes(w * h), w))), (four, eight), "{w} x {h}");
    }
}

#[test]
fn a_bad_disc_is_refused() {
    assert!(load_hud("no such folder", 1).is_err() && load_map("no such folder", 1).is_err());
    assert!(dl_hud(vec![0; 0xB4], &Default::default()).is_err() && dl_hud(vec![0xFF; 32], &Default::default()).is_err());
    let p = |kind, w, h, n| pif(&map_file(kind, w, h, &vec![0x21; n]));
    let four = p(0x14, 32, 16, 256).unwrap();
    assert_eq!((four.width, four.height, four.pixels[0] as u32, four.pixels[1] as u32), (32, 16, 0xFF01_0000, 0xFF02_0000));
    assert_eq!(p(0x94, 32, 16, 256).unwrap().pixels.len(), 512);
    // Of 256 colours, 0x21 is where it says; the eights 8 and 16 change places.
    assert_eq!(p(0x93, 32, 16, 512).unwrap().pixels[9] as u32, 0xFF21_0000);
    assert!(p(0x14, 32, 16, 255).is_err() && p(0x15, 32, 16, 999).is_err() && p(0x14, 0, 16, 0).is_err() && p(0x14, -16, 16, 99).is_err() && pif(b"2FIP").is_err() && pif(b"").is_err());
}

/// More than one player: this console's hero is the one OpenRAC names, and nothing is written into the game.
#[test]
fn only_shows_when_the_campaign_is_shared() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(Version::Ntsc, 22);
    // Another player's hero before his in the list, far away with another weapon in his hand.
    let other = 0x60_0000;
    let list = w.at(HEROES);
    let copy = w.mem().bytes(HERO, HERO_BYTES as usize);
    w.mem().write_bytes(other, &copy);
    for (o, v) in [(0, 15.0), (4, 5.0)] { w.f(other + HERO_POSITION + o, v); }
    for o in HERO_HELD { w.w(other + o, 4); }
    w.w(list, other as i32);
    let mut dl = w.dl();
    dl.own = Some([150.1, 75.0]);
    w.settle(&mut dl);
    let j = json(&dl.json);
    assert_eq!(j["held"], 2, "the other player's weapon");
    assert!(j["pages"][0]["slots"].as_array().unwrap().iter().all(|s| s["enabled"] != true));
    EQUIPPED.store(0, Ordering::Relaxed);
    let generation = dl.generation;
    dl.tick(&w.mem(), Phase::Playing, 22, Some((4, 4, generation)));
    assert_eq!(EQUIPPED.load(Ordering::Relaxed), 0);
    let mode = w.at(MODE);
    w.w(mode, MODE_PAUSE);
    for _ in 0..6 { dl.tick(&w.mem(), Phase::Menu, 22, None); }
    assert!(dl.menu_open && !dl.menu_up && !dl.choose(&w.mem(), 2));
}

/// Every campaign level's pictures and map on a real disc: `DS_RAC4_DISC=<image or OpenRAC's folder> cargo test -- --ignored`.
#[test]
#[ignore = "needs a disc"]
fn reads_a_real_disc() {
    let disc = std::env::var("DS_RAC4_DISC").expect("DS_RAC4_DISC");
    let mut bad = Vec::new();
    for level in (1..36).filter(|&l| campaign(l)) {
        match load_hud(&disc, level) {
            Ok(h) => {
                if level == 2 { for i in &h.icons { if let Some(p) = picture(&h, i.id, 0) { crate::art::tests_dump(&format!("dl_{:04X}.raw", i.id), &p); } } }
                let read = h.icons.iter().filter(|i| i.id != 0xFFFF && picture(&h, i.id, 0).is_some()).count();
                eprintln!("level {level}: {} pictures, {read} read", h.icons.len() - 1);
                if read == 0 || read + 1 < h.icons.len() { bad.push(format!("level {level}: {read} of {}", h.icons.len() - 1)); }
            }
            Err(e) => bad.push(format!("level {level}: {e}")),
        }
    }
    for image in 1..=20 {
        match load_map(&disc, image) {
            Ok(m) => eprintln!("map {image}: {} x {}, {} colours", m.width, m.height, m.pixels.iter().collect::<std::collections::HashSet<_>>().len()),
            Err(e) => eprintln!("map {image}: {e}"),
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// What the companion's canvas is given with a real disc's pictures, font and shapes, written to `DS_DUMP`/dl for a
/// look: `DS_RAC4_DISC=<image> DS_DUMP=<folder> cargo test -- --ignored`.
#[test]
#[ignore = "needs a disc"]
fn writes_a_preview() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(Version::Ntsc, 2);
    let names: [&[u8]; 8] = [b"Dual Vipers", b"Magma Cannon", b"The Arbiter", b"Fusion Rifle", b"Hunter Mine Launcher", b"B6-Obliterator", b"Holoshield Launcher", b"Miniturret Launcher"];
    for (i, name) in names.iter().enumerate() {
        let (i, id) = (i as u32, i as u32 + 2);
        let string = STRINGS + 0x1000 + i * 64;
        w.ram[string as usize..string as usize + name.len()].copy_from_slice(name);
        w.w(RECORDS + (20 + i) * 16, string as i32);
        w.h(RECORDS + (20 + i) * 16 + 4, 200 + i as i16);
        let item = INVENTORY + INVENTORY_ITEMS + id * ITEM_BYTES;
        w.h(item, if i == 6 { -1 } else { 2 });
        w.h(item + 2, 5 + i as i16 * 9);
        let row = w.at(WEAPONS) + id * 0xB0;
        w.h(row + 8, 200 + i as i16);
        w.h(row + 0x36, [0x7566, 0x7539, 0x7540, 0x754C, 0x753A, 0x7564, 0x7568, 0x7553][i as usize]);
        w.h(row + 0x42, 200);
        w.w(w.at(PAGES) + i * 4, id as i32);
    }
    for i in 0..15 { let r = w.at(SKILLS) + (16 + i) * 0x30; w.h(r + 0xC, 200 + i as i16 % 8); }
    w.w(w.at(TEXT_INFO) + 0x18, 40);
    for (kind, picture) in [(3, 0x7588), (5, 0x7589)] { w.w(w.at(MARK_KINDS) + kind * 0x10, picture); }
    w.w(w.at(COLOURS) + 16 + 12, 0x8020_40F0u32 as i32);
    w.w(w.at(MAP) + 4, 2);
    let mut dl = Dl::new(Version::Ntsc, Some(std::env::var("DS_RAC4_DISC").expect("DS_RAC4_DISC")), |_| 1);
    for _ in 0..4000 {
        dl.tick(&w.mem(), Phase::Playing, 2, None);
        if dl.art.is_some() && dl.map_key != 0 && dl.hud.is_some() { break; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    for _ in 0..6 { dl.tick(&w.mem(), Phase::Playing, 2, None); }
    assert!(json(&dl.json)["art"] == true && json(&dl.json)["ring"][2] == 1.5);
    let play = (dl.json.clone(), dl.companion.clone());
    w.w(w.at(MODE), MODE_PAUSE);
    for _ in 0..6 { dl.tick(&w.mem(), Phase::Menu, 2, None); }
    crate::art::tests_preview("dl", play, (dl.json.clone(), dl.companion.clone()), &dl.icons);
}
