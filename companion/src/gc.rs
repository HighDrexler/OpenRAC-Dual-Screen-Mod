//! Going Commando (NTSC-U v2.00): the companion's quick select, from the game's memory.
//!
//! ReRAC has no Going Commando code, so this is the companion's own reading of the game, after OpenRAC's
//! rac2 decomp (OpenRAC/rac2-decomp: symbol_addrs/usa-v2, src/game/0028E640-g8.c, 0028E440.c) and the
//! v2.00 executable. Addresses are v2.00's. The ones a level's program carries a copy of (the item table,
//! the HUD's texture tables, the game state) are asked of OpenRAC's `relocate_data` each time.
//!
//! The wheel's JSON has the shape of ReRAC's (pages of eight slots in a box) with `"gc": true` and no draws:
//! the companion draws Going Commando's ring itself, with the icons decoded here from the game's memory.

use crate::mem::Mem;
use std::collections::HashMap;
use std::sync::Arc;

/// The map cache (MapCache, 0x1C4F20 in the executable; a level has its own copy): +0x230 the map's level.
const MAP_CACHE: u32 = 0x1C4F20;
/// The map shown (`g_current_map_index`): the HUD's map backdrop frame and the map's coefficients.
const MAP_INDEX: u32 = 0x1A79F8;
/// Per map: f32 x0, x scale, y0, y scale. The map position of world (x, y) is ((x0 + xs x) / 512, (y0 + ys y) / 512).
const MAP_COEFFICIENTS: u32 = 0x255E50;
/// The hero: +0x80 x, +0x84 y, +0x98 the facing angle.
const HERO: u32 = 0x189E20;
/// The disc table of contents (RC2.HDR in memory): the global WAD's sector, the maps' tables (primary, secondary).
const WAD_BASE: u32 = 0x14B8AC;
const MAP_TOC: [u32; 2] = [0x14CA30, 0x14CB10];
const MAP_SET: u32 = 0x1A7B05;
/// The HUD key of the map backdrops (a frame per map), whose palette the map picture is drawn with.
const MAP_BACKDROP: u16 = 0xE999;
/// The map markers: a static list per planet (0x28-byte records); the live objects by id (their position at +0x10)
/// and the positions kept per id (16 bytes: x, y, angle, flags with 1 present).
const MARK_LISTS: u32 = 0x258B90;
const MARK_OBJECTS: u32 = 0x1C11A0;
const MARK_SAVED: u32 = 0x149A28;
/// The map's marker tints: (frame of 0xE99A, 0xBBGGRR), -1 ends it.
const MARK_TINTS: u32 = 0x1A9630;
/// The markers at fixed spots on their planet's map (the game's map code places these ids itself).
const FIXED_MARKS: [(i32, f32, f32); 87] = [
(-1000, 0.415, 0.39),
    (-998, 0.253, 0.66),
    (-996, 0.422, 0.1),
    (-995, 0.405, 0.081),
    (-994, 0.42292, 0.20047),
    (-993, 0.4615, 0.69332),
    (-992, 0.435, 0.9),
    (-991, 0.415, 0.195),
    (-990, 0.486, 0.865),
    (-989, 0.188, 0.51),
    (-988, 0.8, 0.75),
    (-987, 0.485, 0.755),
    (-986, 0.5, 0.083),
    (-984, 0.697, 0.465),
    (-983, 0.58, 0.61),
    (-982, 0.76, 0.775),
    (-981, 0.365, 0.3),
    (-980, 0.342, 0.645),
    (-979, 0.29598, 0.16702),
    (-978, 0.565, 0.91),
    (-977, 0.465, 0.695),
    (-976, 0.285, 0.115),
    (-975, 0.65519, 0.73443),
    (-974, 0.865, 0.73),
    (-973, 0.683, 0.945),
    (-972, 0.633, 0.665),
    (-971, 0.718, 0.615),
    (-970, 0.80234, 0.26487),
    (-969, 0.43668, 0.05949),
    (-968, 0.43668, 0.05949),
    (-967, 0.24665, 0.30165),
    (-966, 0.805, 0.788),
    (-965, 0.766, 0.752),
    (-964, 0.46784, 0.2526),
    (-963, 0.71312, 0.72318),
    (-962, 0.547, 0.665),
    (-961, 0.465, 0.68),
    (-960, 0.71, 0.4),
    (-959, 0.77, 0.895),
    (-958, 0.545, 0.585),
    (-957, 0.18, 0.33),
    (-956, 0.687, 0.523),
    (-955, 0.555, 0.287),
    (-954, 0.554, 0.5),
    (-953, 0.573, 0.51),
    (-952, 0.2, 0.62),
    (-951, 0.67, 0.48),
    (-950, 0.37, 0.8),
    (-949, 0.565, 0.915),
    (-948, 0.71, 0.515),
    (-947, 0.12, 0.92),
    (-946, 0.103, 0.897),
    (-945, 0.23, 0.403),
    (-944, 0.23, 0.45),
    (-943, 0.703, 0.38),
    (-942, 0.4, 0.65),
    (-941, 0.63, 0.58),
    (-940, 0.373, 0.795),
    (-939, 0.375, 0.78),
    (-938, 0.115, 0.635),
    (-937, 0.268, 0.53),
    (-936, 0.46, 0.628),
    (-935, 0.785, 0.26),
    (-934, 0.586, 0.365),
    (-933, 0.627, 0.769),
    (-932, 0.688, 0.705),
    (-931, 0.613, 0.71),
    (-930, 0.424, 0.465),
    (-929, 0.537, 0.61),
    (-928, 0.394, 0.558),
    (-927, 0.395, 0.625),
    (-926, 0.422, 0.582),
    (-925, 0.412, 0.605),
    (-924, 0.445, 0.695),
    (-923, 0.337, 0.284),
    (-922, 0.615, 0.658),
    (-921, 0.515, 0.647),
    (-920, 0.505, 0.402),
    (-919, 0.39, 0.275),
    (-918, 0.635, 0.065),
    (-7, 0.625, 0.72266),
    (-6, 0.48047, 0.57031),
    (-5, 0.86719, 0.23047),
    (-4, 0.7207, 0.72852),
    (-3, 0.58203, 0.6875),
    (-2, 0.53906, 0.36523),
    (-1, 0.23438, 0.30078)
];
/// The effect textures (16-byte entries: +8 picture and +10 palette offsets in 16-byte units, +12/+13 log2 size),
/// the base those offsets count from, and the text font's glyph table.
const FX_TEXTURES: u32 = 0x1B96C0;
const FX_DATA: u32 = 0x1B1584;
const FONT_GLYPHS: u32 = 0x263B10;
/// The current planet's objective list (`g_menu_active_entries`).
const OBJECTIVES: u32 = 0x1B19D8;

/// Bolts (u32).
const BOLTS: u32 = 0x1A7A00;
/// Platinum bolts: a byte per bolt, four per level (CountPlatinumBolts), and four more for level 2.
const PLATINUM: u32 = 0x19B278;
const PLATINUM_EXTRA: u32 = 0x19B2E0;
const PLATINUM_TOTAL: usize = 40;
/// Skill points: a byte each, and their names' and descriptions' text ids (u16 name, u16 description, u16 hint).
const SKILLS: u32 = 0x1A7A68;
const SKILL_TABLE: u32 = 0x26CF18;
const SKILL_TOTAL: u32 = 30;
/// The pause menu: the current menu screen (g_pCurrentMenuScreen; a level has its own copy) and the cursor of its
/// seven buttons (found on the device: a byte that follows the D-pad on the pause list).
const MENU_SCREEN: u32 = 0x1F27D4;
pub const PAUSE_CURSOR: u32 = 0x1FF160C;
const PAUSE_ROWS: [&str; 7] = ["Weapons", "Gadgets", "Quick Select", "Items", "Help", "Options", "Special"];
/// The companion's own platinum bolt icon (drawn here: the HUD has none, its bolt is a model).
const PLATINUM_ICON: i32 = 0x7E00_0001;
/// The HUD's map markers: frame 0 is the skill point's star.
const SKILL_ICON: i32 = 0xE99A;

/// `g_equippedItemSlots`: the quick select ring, eight item ids, slot 0 up then clockwise.
const RING: u32 = 0x1A73B8;
/// The item in the hero's hand (follows each swap).
const HELD: u32 = 0x1A7398;
/// `g_inventoryOwned`: a byte per item.
const OWNED: u32 = 0x1A7B00;
/// `g_weaponAmmo`: an s32 per item.
const AMMO: u32 = 0x139688;
/// `g_itemEquippedSlot`: item id to its row of the item table (its version).
const ITEM_ROW: u32 = 0x139568;
/// `g_weaponTable`: rows of 0xE0 bytes; +0x08 the caption's text id, +0x3C the icon key, +0x8E the ammo capacity.
const ITEM_TABLE: u32 = 0x239B20;
const ITEM_ROW_BYTES: u32 = 0xE0;
/// `g_nGameState`: 0 play.
const GAME_STATE: u32 = 0x1A8BB0;
/// The HUD's pictures (GetFrameTexture, 0x28EEA8): the icon keys' rows (u16 key, frames, first picture, -),
/// the pictures' (palette, image) pairs, the images' and the palettes' entries (u32 data, u16 VRAM, u8 log2 w, h).
const HUD_BANK: u32 = 0x1B1808;
const HUD_KEYS: u32 = 0x1B180C;
const HUD_PAIRS: u32 = 0x1B1810;
const HUD_IMAGES: u32 = 0x1B1814;
const HUD_PALETTES: u32 = 0x1B1818;
const ITEMS: u32 = 0x38;
/// The HUD's Megacorp logo (key 0xE99A, frame 11), the companion's top-left icon; texture key (frame << 16) | key.
const LOGO: i32 = (11 << 16) | 0xE99A;
const RAM: u32 = 0x0200_0000;

/// The ring's box (game-independent units the companion scales) and its slots' circle.
const BOX: f32 = 200.0;
const RADIUS: f32 = 72.0;

extern "C" {
    /// mod.cpp: OpenRAC's Item_Equip hook entry (puts an item in the hand). 1 when a request was made.
    fn ds_rac2_equip(item: i32) -> i32;
    /// mod.cpp: OpenRAC's Text_ById hook entry (a guest address, 0 for none).
    fn ds_rac2_text(id: i32) -> i32;
}

#[derive(Default)]
pub struct Gc {
    pub json: String,
    pub icons: HashMap<i32, Arc<Vec<i32>>>,
    generation: u64,
    level: i32,
    tick: u64,
    names: HashMap<i32, String>,
    logged: String,
    /// The disc image (OpenRAC's disc.iso), for the planets' map pictures.
    pub iso: Option<String>,
    /// The map being read from the disc (its level) and the read: the picture's colour indices.
    map_loading: Option<(i32, std::sync::mpsc::Receiver<Option<Vec<u8>>>)>,
    map: Option<(i32, Vec<u8>)>,
    map_key: i32,
    /// The HUD bank's group 4 (the map screen's art, the backdrops' palettes among it), unpacked from the disc.
    map_art: Option<Arc<Vec<u8>>>,
    map_art_loading: Option<std::sync::mpsc::Receiver<Option<Vec<u8>>>>,
    map_art_tried: bool,
    /// The companion's other JSON (nativeCompanion): the pause page and the collectibles.
    pub companion: String,
    /// The pause list is up (its taps are taken).
    pub menu_up: bool,
    /// The game's pause menu is up, on the list or one of its pages.
    pub menu_open: bool,
    /// The game's text font: per character [u, v, top, advance] in its 16x16 cells (texture -2).
    glyphs: Vec<[i32; 4]>,
    skills: Vec<(String, String)>,
    planet: Option<(i32, String, String)>,
}

impl Gc {
    pub fn new() -> Gc {
        Gc { json: r#"{"enabled":false,"gc":true,"pages":[]}"#.into(), level: -1, ..Default::default() }
    }

    fn reloc(mem: &Mem, a: u32) -> u32 { mem.relocate(a) }

    /// The item table row of `item` (its current version).
    fn row(mem: &Mem, item: u32) -> u32 {
        Self::reloc(mem, ITEM_TABLE) + mem.u8(ITEM_ROW + item) as u32 * ITEM_ROW_BYTES
    }

    /// Every sixth frame (or at once for a tap), the ring and the owned weapons; a tap equips its item.
    pub fn tick(&mut self, mem: &Mem, playing: bool, level: i32, request: Option<(usize, i32, u64)>) {
        self.tick += 1;
        if level != self.level {
            self.level = level;
            self.generation += 1;
            self.icons.clear();
            self.names.clear();
        }
        if level < 0 {
            self.json = serde_json::json!({"enabled": false, "gc": true, "generation": self.generation, "pages": []}).to_string();
            return;
        }
        if self.tick % 6 != 1 && request.is_none() { return; }
        let state = mem.i32(Self::reloc(mem, GAME_STATE));
        let enabled = playing && state == 0;
        let ring: Vec<i32> = (0..8).map(|k| mem.i32(RING + 4 * k)).map(|id| if (1..ITEMS as i32).contains(&id) { id } else { 0 }).collect();
        let owned = |id: i32| id > 0 && (id as u32) < ITEMS && mem.u8(OWNED + id as u32) != 0;
        // The second page: owned weapons (an ammo capacity) that are not on the ring.
        let mut extra: Vec<i32> = (1..ITEMS as i32).filter(|&id| owned(id) && !ring.contains(&id)
            && mem.i16(Self::row(mem, id as u32) + 0x8E) > 0).collect();
        extra.truncate(8);
        let mut pages = vec![ring.clone()];
        if !extra.is_empty() { let mut p = extra; p.resize(8, 0); pages.push(p); }

        if let Some((slot, id, generation)) = request {
            let listed = pages.get(slot / 8).and_then(|p| p.get(slot % 8)) == Some(&id);
            if generation == self.generation && enabled && listed && owned(id) {
                unsafe { ds_rac2_equip(id) };
            }
        }

        let map = self.map(mem, level);
        self.companion(mem, level, state);
        let held = mem.i32(HELD);
        let pages: Vec<_> = pages.iter().map(|ids| {
            let slots: Vec<_> = ids.iter().enumerate().map(|(i, &id)| {
                let angle = i as f32 * std::f32::consts::FRAC_PI_4;
                let (x, y) = (BOX / 2.0 + RADIUS * angle.sin(), BOX / 2.0 - RADIUS * angle.cos());
                if id == 0 { return serde_json::json!({"id": 0, "key": 0, "x": x, "y": y, "enabled": false}); }
                let row = Self::row(mem, id as u32);
                let capacity = mem.i16(row + 0x8E) as i32;
                let key = self.icon(mem, mem.i16(row + 0x3C) as u16 as i32);
                let name = self.name(mem, mem.i32(row + 0x08));
                serde_json::json!({"id": id, "key": key, "name": name, "x": x, "y": y,
                    "ammo": if capacity > 0 { mem.i32(AMMO + 4 * id as u32) } else { -1 }, "max": capacity,
                    "enabled": enabled && owned(id), "selected": held == id})
            }).collect();
            serde_json::json!({"slots": slots, "draws": []})
        }).collect();
        // The companion stays up while the game is paused in the level (its map, menus, vendors): only taps wait for play.
        let visible = playing_level(level) && state != 6;
        if self.glyphs.is_empty() { self.font(mem); }
        self.json = serde_json::json!({"enabled": visible, "gc": true, "generation": self.generation, "pages": pages,
            "box": [0, 0, BOX, BOX], "held": held, "logo": self.icon(mem, LOGO), "map": map, "glyphs": self.glyphs}).to_string();
        if self.logged.is_empty() { crate::log!("Going Commando companion: level {level}"); self.logged = "started".into(); }
    }

    /// The level's map picture (read from the disc once, coloured with the HUD backdrop's palette) and the hero on it.
    fn map(&mut self, mem: &Mem, level: i32) -> serde_json::Value {
        let cache = mem.relocate(MAP_CACHE);
        let map_level = mem.i32(cache + 0x230);
        let index = mem.i32(mem.relocate(MAP_INDEX));
        let set = (mem.u8(MAP_SET) != 0) as usize;
        let toc = MAP_TOC[set] + map_level.clamp(0, 27) as u32 * 8;
        if !(0..28).contains(&map_level) || !(0..21).contains(&index) { return serde_json::Value::Null; }
        if self.map.as_ref().map_or(true, |m| m.0 != map_level) {
            if let Some((l, rx)) = &self.map_loading {
                if *l == map_level {
                    if let Ok(read) = rx.try_recv() {
                        self.map_loading = None;
                        match read { Some(px) => self.map = Some((map_level, px)), None => crate::log!("rac2 map {map_level}: not read") }
                    }
                } else { self.map_loading = None; }
            }
            if self.map_loading.is_none() && self.map.as_ref().map_or(true, |m| m.0 != map_level) {
                let (sector, count) = (mem.i32(WAD_BASE) as u64 + mem.i32(toc) as u64, mem.i32(toc + 4) as u64);
                let Some(iso) = self.iso.clone() else { return serde_json::Value::Null };
                if mem.i32(toc) <= 0 || count == 0 { return serde_json::Value::Null; }
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || { let _ = tx.send(read_map(&iso, sector, count)); });
                self.map_loading = Some((map_level, rx));
                self.map_key = 0;
            }
            return serde_json::Value::Null;
        }
        // The picture, once its palette can be read (the backdrop is the HUD's).
        let key = 0x7F00_0000 | (map_level << 8) | index;
        if self.map_key != key {
            // The backdrop's palette is in memory only while the game's map is open: kept on the device once seen.
            // Its palette is in memory only while the game's map is open; otherwise from the map art on the disc.
            let palette = match hud_palette(mem, MAP_BACKDROP, index as u32, None) {
                Some(p) => p,
                None => match self.map_art(mem) {
                    Some(art) => match hud_palette(mem, MAP_BACKDROP, index as u32, Some(&art)) { Some(p) => p, None => return serde_json::Value::Null },
                    None => return serde_json::Value::Null,
                },
            };
            let px = &self.map.as_ref().unwrap().1;
            let mut out = vec![512, 512];
            out.extend(px.iter().map(|&p| palette[p as usize]));
            self.icons.retain(|k, _| *k < 0 || k & 0x7F00_0000 != 0x7F00_0000);
            self.icons.insert(key, Arc::new(out));
            self.map_key = key;
        }
        let hero = mem.relocate(HERO);
        let f = |a: u32| f32::from_bits(mem.i32(a) as u32);
        let c = mem.relocate(MAP_COEFFICIENTS) + index as u32 * 16;
        let (x, y) = (f(hero + 0x80), f(hero + 0x84));
        let (u, v) = ((f(c) + f(c + 4) * x) / 512.0, (f(c + 8) + f(c + 12) * y) / 512.0);
        let _ = level;
        // The facing on the map: the world direction through the map's axes.
        let a = f(hero + 0x98);
        let (dx, dy) = (f(c + 4) * a.cos(), f(c + 12) * a.sin());
        let n = (dx * dx + dy * dy).sqrt().max(1e-6);
        let marks = self.marks(mem, map_level, c);
        let out = serde_json::json!({"key": key, "hero": [u, v], "dir": [dx / n, dy / n], "marks": marks});
        out
    }

    /// The map screen's art: the HUD bank's group 4, which the game unpacks only for its map. Every level file holds
    /// the same bank; on the disc its header is followed (at +0x1000) by its five groups, each a WAD block. Found once
    /// in the background and kept on the device.
    fn map_art(&mut self, mem: &Mem) -> Option<Arc<Vec<u8>>> {
        if let Some(a) = &self.map_art { return Some(a.clone()); }
        if let Some(rx) = &self.map_art_loading {
            match rx.try_recv() {
                Ok(read) => {
                    self.map_art_loading = None;
                    match read { Some(a) => { let a = Arc::new(a); self.map_art = Some(a.clone()); return Some(a) }
                        None => crate::log!("rac2 map art: not found on the disc") }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => self.map_art_loading = None,
            }
            return None;
        }
        if self.map_art_tried { return None; }
        let bank = mem.i32(mem.relocate(HUD_BANK)) as u32;
        if bank == 0 || bank >= RAM { return None; }
        let size = mem.i32(bank + 0x64) as usize;
        let header = mem.bytes(bank, 0x28);
        let Some(iso) = self.iso.clone() else { return None };
        self.map_art_tried = true;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(find_map_art(&iso, &header, size)); });
        self.map_art_loading = Some(rx);
        None
    }

    /// The map's markers, as the game's map works them out when it opens: the planet's static list (0x28-byte records,
    /// +0 id, +2 its objective (-1 none), +4 flags (1 hidden, 4 the end, 0x80 big, 0x1000 needs its object), +6 the HUD
    /// key, +8 its frame). A record shows while its objective is open; it sits at a fixed spot (negative ids) or at its
    /// object, through the map's transform.
    fn marks(&mut self, mem: &Mem, map_level: i32, c: u32) -> Vec<serde_json::Value> {
        let list = mem.i32(mem.relocate(MARK_LISTS) + map_level.clamp(0, 27) as u32 * 4) as u32;
        if list == 0 || list >= RAM { return Vec::new(); }
        let f = |a: u32| f32::from_bits(mem.i32(a) as u32);
        let objectives = mem.i32(mem.relocate(OBJECTIVES)) as u32;
        let (objects, saved) = (mem.relocate(MARK_OBJECTS), mem.relocate(MARK_SAVED));
        let mut out = Vec::new();
        for i in 0..64u32 {
            let r = list + i * 0x28;
            let flags = mem.i16(r + 4) as u16;
            if flags & 4 != 0 { break; }
            if flags & 1 != 0 { continue; }
            let (id, objective) = (mem.i16(r) as i32, mem.i16(r + 2) as i32);
            let mut active = objective == -1
                || (objectives != 0 && objectives < RAM && mem.i16(objectives + objective as u32 * 0x28 + 0x24) == 1);
            if flags & 0x1000 != 0 && id >= 0 && mem.i32(saved + id as u32 * 16 + 12) & 1 == 0 { active = false; }
            if !active { continue; }
            let (x, y) = if id < 0 {
                match FIXED_MARKS.iter().find(|m| m.0 == id) { Some(m) => (m.1, m.2), None => continue }
            } else {
                let moby = mem.i32(objects + id as u32 * 4) as u32;
                let (wx, wy) = if moby != 0 && moby < RAM { (f(moby + 0x10), f(moby + 0x14)) }
                    else { (f(saved + id as u32 * 16), f(saved + id as u32 * 16 + 4)) };
                ((f(c) + f(c + 4) * wx) / 512.0, (f(c + 8) + f(c + 12) * wy) / 512.0)
            };
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) { continue; }
            let hud = mem.i16(r + 6) as u16 as i32;
            let frame = mem.i16(r + 8).max(0) as i32;
            let key = self.mark_icon(mem, hud, frame);
            if key != 0 { out.push(serde_json::json!([key, x, y, flags & 0x80 != 0])); }
        }
        out
    }

    /// The pause page (while the game's pause list is up) and the collectibles, in the JSON of RaC1's companion.
    fn companion(&mut self, mem: &Mem, level: i32, state: i32) {
        if self.skills.is_empty() && self.tick % 120 == 1 {
            let table = mem.relocate(SKILL_TABLE);
            for i in 0..SKILL_TOTAL {
                let row = table + i * 6;
                let (name, desc) = (mem.i16(row) as u16 as i32, mem.i16(row + 2) as u16 as i32);
                if name == 0xFFFF { break; }
                let (name, desc) = (self.name(mem, name), self.name(mem, desc));
                self.skills.push((name, desc));
            }
            if self.skills.iter().all(|(n, _)| n.is_empty()) { self.skills.clear(); }
        }
        if !self.icons.contains_key(&PLATINUM_ICON) { self.icons.insert(PLATINUM_ICON, Arc::new(platinum_icon())); }
        let skill_icon = self.icon(mem, SKILL_ICON);
        let platinum = (0..0x68).map(|i| mem.u8(PLATINUM + i)).chain((0..4).map(|i| mem.u8(PLATINUM_EXTRA + i)))
            .filter(|&b| b != 0).count().min(PLATINUM_TOTAL);
        let done: Vec<bool> = (0..SKILL_TOTAL).map(|i| mem.u8(SKILLS + i) != 0).collect();
        let skill_found = done.iter().filter(|&&d| d).count();
        let rows: Vec<_> = self.skills.iter().enumerate().map(|(i, (name, desc))|
            serde_json::json!({"id": i, "name": name, "instruction": desc, "complete": done.get(i).copied().unwrap_or(false)})).collect();
        let collectibles = serde_json::json!({"level": level, "goldFound": platinum, "goldTotal": PLATINUM_TOTAL,
            "skillFound": skill_found, "skillTotal": SKILL_TOTAL, "skills": rows,
            "boltIcon": PLATINUM_ICON, "skillIcon": skill_icon, "checkIcon": skill_icon});
        // The pause list: its screen has seven 0xCB x 0x23 buttons.
        let screen = mem.i32(mem.relocate(MENU_SCREEN)) as u32;
        let cursor = mem.u8(PAUSE_CURSOR) as usize;
        // Any other screen while paused is one of its pages (Weapons, Options, ...): driven with the menu buttons.
        self.menu_open = state == 3 && screen != 0 && screen < RAM;
        self.menu_up = self.menu_open && cursor < 7
            && (0..7).all(|i| mem.i32(screen + i * 16 + 8) == 0xCB && mem.i32(screen + i * 16 + 12) == 0x23);
        let (planet, location) = self.planet(level);
        let objectives = self.objectives(mem);
        let mut out = serde_json::json!({"menu": self.menu_open, "mode": if self.menu_open { 3 } else { 0 }, "collectibles": collectibles,
            "objectives": objectives, "mapTitle": if planet.is_empty() { "PLANET MAP".to_string() } else { planet.to_uppercase() }});
        if self.menu_open {
            let rows: Vec<_> = if !self.menu_up { Vec::new() } else { PAUSE_ROWS.iter().enumerate().map(|(i, label)|
                serde_json::json!({"label": label, "focus": i == cursor, "touch": [i, 0]})).collect() };
            out["start"] = serde_json::json!({"rows": rows, "planet": planet, "location": location,
                "objective": objectives.first().cloned().unwrap_or_default(),
                "bolts": mem.i32(BOLTS), "goldFound": platinum, "goldTotal": PLATINUM_TOTAL,
                "skillFound": skill_found, "skillTotal": SKILL_TOTAL, "boltIcon": PLATINUM_ICON, "skillIcon": skill_icon,
                "sub": !self.menu_up, "title": if self.menu_up { "" } else { PAUSE_ROWS.get(cursor).copied().unwrap_or("GAME MENU") }});
        }
        self.companion = out.to_string();
    }

    /// The planet's open objectives, as the game's map lists them: its list (0x28-byte entries, id 0 ends it: +0x10 flags
    /// (2 hidden, 1 done), +0x14 eight name ids, +0x24 state (0 none, 2 complete), +0x26 the name in use).
    fn objectives(&mut self, mem: &Mem) -> Vec<String> {
        let list = mem.i32(mem.relocate(OBJECTIVES)) as u32;
        let mut out = Vec::new();
        if list == 0 || list >= RAM { return out; }
        for i in 0..32u32 {
            let e = list + i * 0x28;
            if mem.i16(e) == 0 { break; }
            let (flags, kind, index) = (mem.i16(e + 0x10) as u16, mem.i16(e + 0x24), mem.i16(e + 0x26));
            if flags & 3 != 0 || kind == 0 || kind == 2 || !(0..8).contains(&index) { continue; }
            let name = self.name(mem, mem.i16(e + 0x14 + index as u32 * 2) as i32);
            if !name.is_empty() { out.push(name); }
        }
        out
    }

    /// The game's text font (`FontPrint`'s effect texture 1, an 8-bit picture with its palette, and the glyph
    /// table `g_font_print_data`: u, v, top, advance per character), as texture -2 like RaC1's.
    fn font(&mut self, mem: &Mem) {
        let base = mem.i32(mem.relocate(FX_DATA)) as u32;
        let entry = mem.relocate(FX_TEXTURES) + 16;
        let (first, second) = (mem.i16(entry + 8) as u16 as u32, mem.i16(entry + 10) as u16 as u32);
        let (ws, hs) = (mem.u8(entry + 12) as u32, mem.u8(entry + 13) as u32);
        if base == 0 || base >= RAM || ws == 0 || ws > 10 || hs > 10 { return; }
        let (w, h) = (1u32 << ws, 1u32 << hs);
        let (image, clut) = (base + first * 16, base + second * 16);
        if image + w * h > RAM || clut + 1024 > RAM { return; }
        let clut = mem.bytes(clut, 1024);
        let colour = |i: usize| {
            let i = (i & !0x18) | ((i & 0x08) << 1) | ((i & 0x10) >> 1);
            let c = &clut[i * 4..i * 4 + 4];
            let a = (c[3] as u32 * 255 / 128).min(255);
            ((a << 24) | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32) as i32
        };
        let mut out = vec![w as i32, h as i32];
        out.extend(mem.bytes(image, (w * h) as usize).iter().map(|&p| colour(p as usize)));
        self.icons.insert(-2, Arc::new(out));
        let table = mem.bytes(mem.relocate(FONT_GLYPHS), 256 * 4);
        self.glyphs = table.chunks_exact(4).map(|g| [g[0] as i32, g[1] as i32, g[2] as i8 as i32, g[3] as i8 as i32]).collect();
    }

    /// The level's planet (the game's level order, NTSC-U names).
    fn planet(&mut self, level: i32) -> (String, String) {
        // The level order (the decomp's src/levels); the space, orbit and other non-planet levels go by name alone.
        const LEVELS: [(&str, bool); 31] = [("Aranos", true), ("Oozla", true), ("Maktar Nebula", false), ("Endako", true),
            ("Barlow", true), ("Feltzin System", false), ("Notak", true), ("Siberius", true), ("Tabora", true), ("Dobbo", true),
            ("Hrugis Cloud", false), ("Joba", true), ("Todano", true), ("Boldan", true), ("Aranos", true), ("Gorn", false),
            ("Snivelak", true), ("Smolg", true), ("Damosel", true), ("Grelbin", true), ("Yeedil", true), ("", false),
            ("Dobbo Orbit", false), ("Damosel Orbit", false), ("Ship Shack", false), ("Wupash Nebula", false),
            ("Jamming Array", false), ("", false), ("", false), ("", false), ("Insomniac Museum", false)];
        if self.planet.as_ref().map_or(true, |p| p.0 != level) {
            let name = match LEVELS.get(level as usize) {
                Some((n, _)) if n.is_empty() => String::new(),
                Some((n, true)) => format!("Planet {n}"),
                Some((n, false)) => n.to_string(),
                None => String::new(),
            };
            self.planet = Some((level, name, String::new()));
        }
        let p = self.planet.as_ref().unwrap();
        (p.1.clone(), p.2.clone())
    }

    /// The caption of a text id, asked of the game once.
    fn name(&mut self, mem: &Mem, id: i32) -> String {
        if id <= 0 { return String::new(); }
        if let Some(n) = self.names.get(&id) { return n.clone(); }
        let at = unsafe { ds_rac2_text(id) } as u32;
        let text = if at == 0 || at >= RAM { String::new() } else {
            let raw = mem.bytes(at, 600);
            String::from_utf8_lossy(&raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())])
                .chars().map(|c| if c == '\n' { ' ' } else { c }).filter(|c| !c.is_control()).collect()
        };
        self.names.insert(id, text.clone());
        text
    }

    /// The companion's texture key of a HUD icon key (its first frame), decoding it from memory once: 0 when it
    /// cannot be read (not loaded).
    /// A marker's picture as the map draws it: the Megacorp logo frames (0xE99A 11-14) tinted from the map's colour
    /// table (frame, 0xBBGGRR at 0x80 = 1), over a dark outline standing in for the shadow it draws first.
    fn mark_icon(&mut self, mem: &Mem, hud: i32, frame: i32) -> i32 {
        let plain = self.icon(mem, (frame << 16) | hud);
        if plain == 0 || hud != 0xE99A || !(11..=14).contains(&frame) { return plain; }
        let key = 0x7C00_0000 | frame;
        if self.icons.contains_key(&key) { return key; }
        let table = mem.relocate(MARK_TINTS);
        let tint = (0..8u32).map(|k| (mem.i32(table + k * 8), mem.i32(table + k * 8 + 4) as u32))
            .take_while(|e| e.0 != -1).find(|e| e.0 == frame).map_or(0x7F7F7F, |e| e.1);
        let src = self.icons[&plain].clone();
        let (w, h) = (src[0] as usize, src[1] as usize);
        let px = |x: isize, y: isize| if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0u32 } else { src[2 + y as usize * w + x as usize] as u32 };
        let mut out = vec![w as i32, h as i32];
        for y in 0..h as isize {
            for x in 0..w as isize {
                let c = px(x, y);
                let a = c >> 24;
                let ch = |shift: u32, t: u32| ((((c >> shift) & 0xFF) * ((tint >> t) & 0xFF) / 0x80).min(255)) << shift;
                let tinted = (a << 24) | ch(16, 0) | ch(8, 8) | ch(0, 16);
                // The outline: the strongest neighbour's alpha, darkened, under the picture.
                let around = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)].iter()
                    .map(|(dx, dy)| px(x + dx, y + dy) >> 24).max().unwrap_or(0);
                let shadow = around * 3 / 4;
                let out_a = a + shadow * (255 - a) / 255;
                let blend = |shift: u32| if out_a == 0 { 0 } else { ((tinted >> shift) & 0xFF) * a / out_a } << shift;
                out.push(((out_a << 24) | blend(16) | blend(8) | blend(0)) as i32);
            }
        }
        self.icons.insert(key, Arc::new(out));
        key
    }

    fn icon(&mut self, mem: &Mem, key: i32) -> i32 {
        if key <= 0 { return 0; }
        if self.icons.contains_key(&key) { return key; }
        match decode_icon(mem, key as u16, (key >> 16) as u32) {
            Some(pixels) => { self.icons.insert(key, Arc::new(pixels)); key }
            None => 0,
        }
    }
}

/// GetIconFrame(key, 0) and the picture GetFrameTexture would send: its 8-bit image and 256-colour palette
/// (CSM1 order, alpha 0..0x80), as [w, h, ARGB...].
fn decode_icon(mem: &Mem, key: u16, frame: u32) -> Option<Vec<i32>> {
    let ptr = |a: u32| { let v = mem.i32(mem.relocate(a)) as u32; (v != 0 && v < RAM).then_some(v) };
    let keys = ptr(HUD_KEYS)?;
    let mut row = keys;
    for _ in 0..4096 {
        let k = mem.i16(row) as u16;
        if k == 0xFFFF { return None; }
        if k == key { break; }
        row += 8;
    }
    if mem.i16(row) as u16 != key || mem.i16(row + 2) as i32 <= frame as i32 { return None; }
    decode_picture(mem, mem.i16(row + 4) as u16 as u32 + frame)
}

/// Picture `picture` of the HUD's pair table, decoded.
fn decode_picture(mem: &Mem, picture: u32) -> Option<Vec<i32>> {
    let ptr = |a: u32| { let v = mem.i32(mem.relocate(a)) as u32; (v != 0 && v < RAM).then_some(v) };
    let (pairs, images, palettes) = (ptr(HUD_PAIRS)?, ptr(HUD_IMAGES)?, ptr(HUD_PALETTES)?);
    let palette = mem.i16(pairs + picture * 4) as i32;
    let image = mem.i16(pairs + picture * 4 + 2) as i32;
    if palette < 0 || image < 0 { return None; }
    let image = images + image as u32 * 8;
    let palette = palettes + palette as u32 * 8;
    let (image_data, palette_data) = (mem.i32(image) as u32, mem.i32(palette) as u32);
    if image_data & 0x8000_0000 != 0 || palette_data & 0x8000_0000 != 0 { return None; }
    let (w, h) = (1u32 << mem.u8(image + 6).min(9), 1u32 << mem.u8(image + 7).min(9));
    if image_data == 0 || palette_data == 0 || image_data + w * h > RAM || palette_data + 1024 > RAM { return None; }
    let clut = mem.bytes(palette_data, 1024);
    let colour = |i: usize| {
        // CSM1: within each 32 entries, the second and third groups of eight trade places.
        let i = (i & !0x18) | ((i & 0x08) << 1) | ((i & 0x10) >> 1);
        let c = &clut[i * 4..i * 4 + 4];
        let a = (c[3] as u32 * 255 / 128).min(255);
        ((a << 24) | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32) as i32
    };
    let mut out = vec![w as i32, h as i32];
    out.extend(mem.bytes(image_data, (w * h) as usize).iter().map(|&p| colour(p as usize)));
    Some(out)
}


/// The colours of HUD picture `frame` of `key` (its palette alone, the image may not be in memory). A palette of a
/// group that is not loaded (its entry an offset with the top bit set) is read from `group`, that group unpacked.
fn hud_palette(mem: &Mem, key: u16, frame: u32, group: Option<&[u8]>) -> Option<Vec<i32>> {
    let ptr = |a: u32| { let v = mem.i32(mem.relocate(a)) as u32; (v != 0 && v < RAM).then_some(v) };
    let (keys, pairs, palettes) = (ptr(HUD_KEYS)?, ptr(HUD_PAIRS)?, ptr(HUD_PALETTES)?);
    let mut row = keys;
    for _ in 0..4096 {
        let k = mem.i16(row) as u16;
        if k == 0xFFFF { return None; }
        if k == key { break; }
        row += 8;
    }
    if mem.i16(row) as u16 != key || mem.i16(row + 2) as i32 <= frame as i32 { return None; }
    let picture = mem.i16(row + 4) as u16 as u32 + frame;
    let palette = mem.i16(pairs + picture * 4) as i32;
    if palette < 0 { return None; }
    let data = mem.i32(palettes + palette as u32 * 8) as u32;
    let clut = match group {
        None if data != 0 && data & 0x8000_0000 == 0 && data + 1024 <= RAM => mem.bytes(data, 1024),
        Some(g) if data & 0x8000_0000 != 0 => g.get((data & 0x7FFF_FFFF) as usize..(data & 0x7FFF_FFFF) as usize + 1024)?.to_vec(),
        _ => return None,
    };
    Some((0..256usize).map(|i| {
        let i = (i & !0x18) | ((i & 0x08) << 1) | ((i & 0x10) >> 1);
        let c = &clut[i * 4..i * 4 + 4];
        let a = (c[3] as u32 * 255 / 128).min(255);
        ((a << 24) | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32) as i32
    }).collect())
}

/// A planet's map from the disc: a WAD block whose eight offsets lead to (third) the 512x512 picture.
fn read_map(iso: &str, sector: u64, count: u64) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(iso).ok()?;
    f.seek(SeekFrom::Start(sector * 2048)).ok()?;
    let mut raw = vec![0u8; (count * 2048) as usize];
    f.read_exact(&mut raw).ok()?;
    let data = rc_formats::wad::decompress(&raw).ok()?;
    let at = u32::from_le_bytes(data.get(8..12)?.try_into().ok()?) as usize;
    Some(data.get(at..at + 512 * 512)?.to_vec())
}

fn playing_level(level: i32) -> bool { level >= 0 }

/// The HUD bank's group 4 from the disc (see [`Gc::map_art`]), cached on the device once found.
fn find_map_art(iso: &str, header: &[u8], size: usize) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let cache = "/data/data/dev.openrac.launcher/cache/ds-gc-map-art.bin";
    if let Ok(b) = std::fs::read(cache) { if b.len() == size { return Some(b); } }
    let started = std::time::Instant::now();
    let mut f = std::fs::File::open(iso).ok()?;
    const CHUNK: usize = 8 << 20;
    let mut buf = vec![0u8; CHUNK + header.len()];
    let mut at = 0u64;
    let found = loop {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut n = 0;
        while n < buf.len() { match f.read(&mut buf[n..]) { Ok(0) => break, Ok(k) => n += k, Err(_) => return None } }
        if n < header.len() { return None; }
        if let Some(i) = buf[..n].windows(header.len()).position(|w| w == header) { break at + i as u64; }
        if n < buf.len() { return None; }
        at += CHUNK as u64;
    };
    // The groups: WAD blocks from the bank's +0x1000, 0x40 apart at least; the fifth is group 4.
    f.seek(SeekFrom::Start(found + 0x1000)).ok()?;
    let mut area = vec![0u8; 1 << 20];
    let n = f.read(&mut area).ok()?;
    let mut blocks = Vec::new();
    let mut i = 0;
    while i + 7 <= n && blocks.len() < 5 {
        if &area[i..i + 3] == b"WAD" {
            let len = u32::from_le_bytes(area[i + 3..i + 7].try_into().ok()?) as usize;
            blocks.push((i, len));
            i = (i + len.max(1) + 0x3F) & !0x3F;
        } else { i += 0x10; }
    }
    let &(start, len) = blocks.get(4)?;
    let art = rc_formats::wad::decompress(area.get(start..start + len)?).ok()?;
    crate::log!("rac2 map art: {} bytes from disc {:#x} in {} ms", art.len(), found + 0x1000 + start as u64, started.elapsed().as_millis());
    if art.len() != size { return None; }
    let _ = std::fs::write(cache, &art);
    Some(art)
}





/// A 32x32 platinum bolt (a hexagonal nut, lit from the top left) in the companion's [w, h, ARGB...] form.
fn platinum_icon() -> Vec<i32> {
    let mut out = vec![32, 32];
    for y in 0..32 {
        for x in 0..32 {
            let (px, py) = (x as f32 - 15.5, y as f32 - 15.5);
            // Hexagon (flat top), radius 14; the hole, radius 5.5.
            let hex = (px.abs() * 0.866 + py.abs() * 0.5).max(py.abs());
            let r = (px * px + py * py).sqrt();
            let a = if hex <= 13.0 && r >= 5.5 { 255 } else if hex <= 14.0 && r >= 4.5 { 140 } else { 0 };
            if a == 0 { out.push(0); continue; }
            let light = (0.75 - (px + py) / 60.0).clamp(0.35, 1.0);
            let rim = if hex > 11.5 || r < 7.0 { 0.75 } else { 1.0 };
            let c = |base: f32| ((base * light * rim).min(255.0)) as u32;
            out.push((((a as u32) << 24) | (c(225.0) << 16) | (c(232.0) << 8) | c(240.0)) as i32);
        }
    }
    out
}
