//! Deadlocked (NTSC-U and PAL): the companion's quick select, map, pause list, missions and skill points, read from the
//! game's memory and disc.
//!
//! After OpenRAC's rac4 decomp (OpenRAC/rac4-decomp: src/game, config/names.tsv) and its port (port/game/rac4-ntsc/host),
//! both as OpenRAC 1.3.0 has them. Every program has a copy of the game's data, so one address, the boot program's,
//! serves all levels: OpenRAC's `relocate_data` gives the loaded level's. The words below [`Place`]'s first moved address
//! are the same in every program.
//!
//! A campaign online runs the same game on every console and shares only the pads (OpenRAC's coop.h): a word written on
//! one of them parts the games and ends the campaign. The mod interface does not say whether a campaign for two is
//! online, so in any of them the companion only shows, and writes nothing ([`Dl::shared`]).
//!
//! The JSON is Up Your Arsenal's (crate::uya), with `"dl": true` for the companion's titles.

use crate::art::{self, Art};
use crate::image::DiscImage;
use crate::mem::Mem;
use crate::uya::{argb, clean, drawn, finished, parse_hud, picture, planet_icon, star_icon, tinted, unpack, word, Loading, Phase, Read, Version};
use rc_formats::hud::Hud;
use std::collections::HashMap;
use std::sync::Arc;

const RAM: u32 = 0x0200_0000;

/// A global's address in the boot program, on the NTSC-U disc and on the PAL one (OpenRAC's rac4-pal
/// release/addresses.tsv).
#[derive(Clone, Copy)]
struct Place(u32, u32);
/// Where the data that moves with the level starts, on each disc (OpenRAC's hostgen.json, "relocate").
const MOVED: Place = Place(0x21E180, 0x21E200);

/// The mode the game's loop runs: 3 the pause menu.
const MODE: Place = Place(0x21DDB4, 0x21DE3C);
const MODE_PAUSE: i32 = 3;
/// 1 in an online match; the campaign with two players.
const ONLINE: Place = Place(0x21EDD4, 0x21EE54);
const SPLIT: Place = Place(0x21EDD8, 0x21EE58);
/// The save's block: +0 the bolts.
const PROGRESS: Place = Place(0x171B40, 0x171BC0);
/// Per level (level - 1): the skill points done, 15 bits.
const SKILLS_DONE: Place = Place(0x171BA8, 0x171C28);
/// Per level (level - 1), 0x304 bytes: 64 missions of 12 bytes, +10 the points earned.
const MISSIONS_DONE: Place = Place(0x1F87F0, 0x1F8878);
/// The mission played, by its number on the level.
const MISSION: Place = Place(0x21F198, 0x21F218);
/// The game's text table: a pointer to 16-byte records, +0 the string, +4 its id (a short); and its count at +0x18 here.
const TEXTS: Place = Place(0x221384, 0x221484);
const TEXT_INFO: Place = Place(0x23F280, 0x23F380);
/// The menus' list, player 1's: +0x24 open, +0x2C the row chosen, +0x30 the rows, +0x3C their 12-byte records (+0 can be
/// chosen, +4 the label's string).
const LIST: Place = Place(0x307254, 0x307354);
/// The map: +4 its picture's number, +0x10 its middle's x and y, its width and height in the world.
const MAP: Place = Place(0x308B60, 0x308C60);
/// Its marks: 64 records of 0x1C bytes, +0 the kind (a short, -1 none), +4 the colour's row (-1 the kind's), +8 x, +0xC
/// y, +0x14 the moby marked.
const MARKS: Place = Place(0x308460, 0x308560);
/// The kinds of mark, 0x10 bytes: +0 the picture, +4 the colour's row, +5 its column.
const MARK_KINDS: Place = Place(0x3D1848, 0x3D18B8);
const COLOURS: Place = Place(0x3D8D30, 0x3D8D90);
/// The heroes' pointers.
const HEROES: Place = Place(0x3367B8, 0x3367B8);
/// The quick select: two pages of eight items; the item of each of the wheel's nine sectors (4 the middle); the sector
/// of each of 32 directions of the stick, clockwise from its right.
const PAGES: Place = Place(0x3D17A0, 0x3D1810);
const SECTOR_SLOTS: Place = Place(0x3D1738, 0x3D17A8);
const DIRECTIONS: Place = Place(0x3D17E0, 0x3D1850);
/// The items, 0xB0 bytes: +8 the name's text, +0x36 the picture, +0x42 the most ammo; and what an ammo mod adds to it.
const WEAPONS: Place = Place(0x3DF150, 0x3DF190);
const AMMO_BONUS: Place = Place(0x3DDAD8, 0x3DDB18);
const ITEMS: i32 = 20;
/// The levels' sets of missions; a set, 0x38 bytes: +0x10 its first mission; a mission, 0x60 bytes: +8 the name's text,
/// +0x18 1 for one the game does not offer.
const LEVEL_SETS: Place = Place(0x3DFF10, 0x3DFF50);
const SETS: Place = Place(0x3DFF68, 0x3DFFA8);
const SET_COUNT: i32 = 13;
const MISSIONS: Place = Place(0x3E0240, 0x3E0280);
const MISSION_COUNT: i32 = 120;
const MISSION_POINTS: i32 = 445;
/// The skill points, 0x30 bytes: +0 the key (30 a level, 15 used), +0xC the name's text, +0x10 what to do.
const SKILLS: Place = Place(0x3E2F48, 0x3E2F88);
const SKILL_RECORDS: u32 = 189;
const SKILL_LEVELS: [i32; 11] = [1, 2, 4, 5, 6, 7, 8, 10, 11, 13, 14];

/// The hero: +0xA0 x, y, +0xB8 the facing angle, and the words below.
const HERO_POSITION: u32 = 0xA0;
const HERO_YAW: u32 = 0xB8;
const HERO_STATE: u32 = 0x25CC;
const HERO_LOCAL: u32 = 0x266D;
const HERO_HELD: [u32; 2] = [0x2674, 0x268C];
const HERO_INVENTORY: u32 = 0x26E4;
const HERO_HEALTH: u32 = 0x2E20;
const HERO_LOCKED: u32 = 0x2EE0;
const HERO_MOBY: u32 = 0x2EF0;
const HERO_VEHICLE: u32 = 0x2EF4;
const HERO_BYTES: u32 = 0x31F0;
/// The inventory's items, 0x44 bytes: +0 the level (its byte's top bit: not owned), +2 the ammo, +0x14 ten mods of 4 bytes.
const INVENTORY_ITEMS: u32 = 0xA30;
const ITEM_BYTES: u32 = 0x44;

const MAP_SIDE: usize = 512;
const POINTS_ICON: i32 = 0x7E00_0001;
const STAR_ICON: i32 = 0x7E00_0002;
const PLANET_ICON: i32 = 0x7E00_0003;
/// The game's pictures: a star (the missions' points), a bolt, a medal, a tick, two arrows on, the hero on the map, and
/// the winged mark for the companion's corner.
const STAR: i32 = 0x7546;
const BOLT: i32 = 0x7534;
const MEDAL: i32 = 0x7545;
const TICK: i32 = 0x754A;
const FORWARD: i32 = 0x755B;
const HERO_ARROW: i32 = 0x757B;
const WINGS: i32 = 0x7547;
/// The colours the game's menus draw their pictures and words in.
const PICTURE_TINT: u32 = 0xC8C8C8;
const TEXT_TINT: u32 = 0xD0D0D0;
const MAP_KEY: i32 = 0x7F00_0000;
const TINTED_KEY: i32 = 0x7C00_0000;
/// The other player's mark, and the most mark colours kept.
const OTHER_HERO: i32 = 0x7580;
const TINTS: usize = 256;

/// The ring's box (units the companion scales) and its slots' circle.
const BOX: f32 = 200.0;
const RADIUS: f32 = 72.0;
/// With the game's own shapes the wheel is its grid of three by three: the box, the middle cell in it, the size of a
/// game pixel, and the pixels from one cell to the next.
const GRID_BOX: (f32, f32) = (212.0, 250.0);
const GRID: (f32, f32, f32) = (94.0, 126.0, 1.5);
const GRID_STEP: f32 = 39.0;

/// The campaign's levels, alone and with two players (20 further on).
fn campaign(level: i32) -> bool { matches!(level, 1..=15 | 21..=35) && !level_name(level).is_empty() }

fn pointer(v: i32, bytes: u32) -> Option<u32> { let v = v as u32; (0x10_0000..RAM - bytes).contains(&v).then_some(v) }

struct Skill { bit: u32, name: String, instruction: String }

/// A map's picture as it is on the disc.
struct Picture { width: usize, height: usize, pixels: Vec<i32> }

pub struct Dl {
    pub json: String,
    pub companion: String,
    pub icons: HashMap<i32, Arc<Vec<i32>>>,
    /// The game's pause menu is up; one of its lists is (its taps are taken).
    pub menu_open: bool,
    pub menu_up: bool,
    version: Version,
    /// ui_player_try_equip_weapon for the first player, on the game's thread (mod.cpp). 1 when equipped.
    equip: fn(i32) -> i32,
    /// OpenRAC's folder of the disc.
    disc: Option<String>,
    /// Where OpenRAC says this console's own hero is (x, y): online every player's hero counts as local.
    pub own: Option<[f32; 2]>,
    level: i32,
    generation: u64,
    tick: u64,
    /// The game's own font and menu shapes: read once, kept from level to level.
    art: Option<Art>,
    art_loading: Option<Loading<Art>>,
    hud: Option<Hud>,
    hud_loading: Option<Loading<Hud>>,
    /// The number of the map's picture, the picture, its texture key and how many were made.
    image: i32,
    map: Option<Picture>,
    map_loading: Option<Loading<Picture>>,
    map_key: i32,
    map_made: i32,
    tints: HashMap<(i32, u32), i32>,
    /// The game's text table: where it was read, and id to string.
    texts_at: (u32, i32),
    texts: HashMap<u16, u32>,
    names: HashMap<u16, String>,
    skills: Vec<Skill>,
}

impl Dl {
    pub fn new(version: Version, disc: Option<String>, equip: fn(i32) -> i32) -> Dl {
        Dl { json: off(0), companion: String::new(), icons: HashMap::new(), menu_open: false, menu_up: false, version, equip, disc,
            own: None, level: -1, generation: 0, tick: 0, art: None, art_loading: None, hud: None, hud_loading: None, image: 0, map: None, map_loading: None, map_key: 0,
            map_made: 0, tints: HashMap::new(), texts_at: (0, 0), texts: HashMap::new(), names: HashMap::new(), skills: Vec::new() }
    }

    /// Where a global is in the program loaded now.
    fn at(&self, mem: &Mem, place: Place) -> u32 {
        let (address, moved) = match self.version { Version::Ntsc => (place.0, MOVED.0), Version::Pal => (place.1, MOVED.1) };
        if address < moved { return address; }
        // A table's end is far below memory's: an answer outside it is no answer.
        pointer(mem.relocate(address) as i32, 0x10_0000).unwrap_or(address)
    }

    fn enter(&mut self, level: i32) {
        self.level = level;
        self.generation += 1;
        self.icons.clear();
        self.tints.clear();
        self.texts_at = (0, 0);
        (self.hud, self.hud_loading, self.map, self.map_loading) = (None, None, None, None);
        (self.image, self.map_key) = (0, 0);
        (self.menu_open, self.menu_up) = (false, false);
        if level < 0 { return; }
        self.icons.insert(POINTS_ICON, Arc::new(points_icon()));
        self.icons.insert(STAR_ICON, Arc::new(star_icon()));
        self.icons.insert(PLANET_ICON, Arc::new(planet_icon()));
        match (&self.art, self.disc.clone()) {
            (Some(art), _) => art.insert(&mut self.icons),
            (None, Some(disc)) if self.art_loading.is_none() => {
                self.art_loading = Some(Loading::start(0, move || art::dl(&disc).map_err(|e| crate::log!("rac4 font and menu shapes not read ({e})")).ok()));
            }
            _ => {}
        }
        if let Some(disc) = self.disc.clone() {
            self.hud_loading = Some(Loading::start(level, move || load_hud(&disc, level)
                .map_err(|e| crate::log!("rac4 level {level}: pictures not read ({e})")).ok()));
        }
        crate::log!("Deadlocked companion: level {level}");
    }

    /// Each game tick: `level` the level played, -1 outside one; `request` a tap on the wheel (slot, item, generation).
    pub fn tick(&mut self, mem: &Mem, phase: Phase, level: i32, request: Option<(usize, i32, u64)>) {
        self.tick += 1;
        let on = phase != Phase::Away && campaign(level) && mem.i32(self.at(mem, ONLINE)) != 1;
        let level = if on { level } else { -1 };
        if level != self.level { self.enter(level); }
        if level < 0 {
            self.json = off(self.generation);
            self.companion = r#"{"menu":false,"mode":0}"#.into();
            return;
        }
        if let Some(Some(art)) = finished(&mut self.art_loading, 0) { art.insert(&mut self.icons); self.art = Some(art); }
        if let Some(Some(hud)) = finished(&mut self.hud_loading, level) { self.hud = Some(hud); }
        if let Some(Some(map)) = finished(&mut self.map_loading, self.image) { self.map = Some(map); }
        if self.tick % 6 != 1 && request.is_none() { return; }
        self.text_table(mem);

        let hero = self.hero(mem);
        let items = hero.and_then(|h| pointer(mem.i32(h + HERO_INVENTORY), INVENTORY_ITEMS + ITEMS as u32 * ITEM_BYTES)).map(|i| i + INVENTORY_ITEMS);
        let can_equip = phase == Phase::Playing && !self.shared(mem) && hero.map_or(false, |h| can_equip(mem, h));
        let split = mem.i32(self.at(mem, SPLIT)) != 0;
        let owned = |id: i32| items.map_or(false, |i| (1..ITEMS).contains(&id) && mem.u8(i + id as u32 * ITEM_BYTES) & 0x80 == 0
            && (split || !matches!(id, 11..=13 | 16))); // the multiplayer's own (func_00547A98)
        let pages = self.pages(mem, &owned);
        if let Some((slot, id, generation)) = request {
            let listed = id != 0 && pages.get(slot / 8).and_then(|p| p.get(slot % 8)) == Some(&id);
            if generation == self.generation && can_equip && listed { (self.equip)(id); }
        }
        let held = hero.map_or(0, |h| HERO_HELD.iter().map(|&o| mem.i32(h + o)).find(|&id| id != 0).unwrap_or(0));
        let places = self.places(mem);
        let pages: Vec<_> = pages.iter().map(|ids| {
            let slots: Vec<_> = ids.iter().zip(places).map(|(&id, (x, y))| {
                let Some(items) = items.filter(|_| id != 0) else { return serde_json::json!({"id": 0, "key": 0, "x": x, "y": y, "enabled": false}) };
                let (row, item) = (self.at(mem, WEAPONS) + id as u32 * 0xB0, items + id as u32 * ITEM_BYTES);
                let mut most = mem.i16(row + 0x42) as i32;
                if most > 0 {
                    let mods = (0..10).filter(|k| mem.u8(item + 0x14 + k * 4) == 2).count() as i32;
                    most = most.saturating_add(mods.saturating_mul(mem.i32(self.at(mem, AMMO_BONUS) + id as u32 * 4)));
                }
                let key = self.tinted(mem.i16(row + 0x36) as u16 as i32, PICTURE_TINT);
                let name = self.text(mem, mem.i16(row + 8));
                serde_json::json!({"id": id, "key": key, "name": name, "x": x, "y": y, "ammo": if most > 0 { mem.i16(item + 2) as i32 } else { -1 },
                    "max": most, "enabled": can_equip, "selected": held == id})
            }).collect();
            serde_json::json!({"slots": slots, "draws": []})
        }).collect();
        let map = self.map(mem, hero);
        self.companion(mem, phase);
        let (wide, high) = if self.art.is_some() { GRID_BOX } else { (BOX, BOX) };
        let (logo, forward) = (self.own_or(WINGS, PLANET_ICON), self.own_or(FORWARD, 0));
        // A scene leaves the companion to its Skip button.
        self.json = serde_json::json!({"enabled": phase != Phase::Scene, "gc": true, "dl": true, "generation": self.generation, "pages": pages,
            "box": [0, 0, wide, high], "ring": [GRID.0, GRID.1, GRID.2], "held": held, "logo": logo, "forward": forward, "map": map, "art": self.art.is_some(), "glyphs": []}).to_string();
    }

    /// A campaign with more than one player, on this console or online.
    fn shared(&self, mem: &Mem) -> bool { self.level > 20 || mem.i32(self.at(mem, SPLIT)) != 0 }

    /// This console's first hero, once the level has made his moby: with more players, the one where OpenRAC says he is.
    fn hero(&self, mem: &Mem) -> Option<u32> {
        let list = self.at(mem, HEROES);
        let mut heroes = (0..10).filter_map(|i| pointer(mem.i32(list + i * 4), HERO_BYTES)).filter(|&h| mem.u8(h + HERO_LOCAL) != 0 && mem.i32(h + HERO_MOBY) != 0);
        let Some([x, y]) = self.own.filter(|_| self.shared(mem)) else { return heroes.next() };
        let f = |a: u32| f32::from_bits(mem.i32(a) as u32);
        let away = |h: u32| (f(h + HERO_POSITION) - x).hypot(f(h + HERO_POSITION + 4) - y);
        heroes.min_by(|&a, &b| away(a).total_cmp(&away(b)))
    }

    /// The wheel's pages, with only what he owns, as the game shows them; an empty second page is left out.
    fn pages(&self, mem: &Mem, owned: &dyn Fn(i32) -> bool) -> Vec<Vec<i32>> {
        let at = self.at(mem, PAGES);
        let mut pages: Vec<Vec<i32>> = (0..2).map(|p| (0..8).map(|k| mem.i32(at + p * 0x20 + k * 4)).map(|id| if owned(id) { id } else { 0 }).collect()).collect();
        if pages[1].iter().all(|&id| id == 0) { pages.pop(); }
        pages
    }

    /// Where a page's eight items are on the ring: the way the stick points at each, from the game's own tables.
    fn places(&self, mem: &Mem) -> [(f32, f32); 8] {
        let (directions, slots) = (mem.bytes(self.at(mem, DIRECTIONS), 32), self.at(mem, SECTOR_SLOTS));
        let mut sums = [(0f32, 0f32); 8];
        for (i, &sector) in directions.iter().enumerate().filter(|d| *d.1 < 9 && *d.1 != 4) {
            let slot = mem.i32(slots + sector as u32 * 4);
            let Some(sum) = usize::try_from(slot).ok().and_then(|s| sums.get_mut(s)) else { continue };
            let a = (i as f32 + 0.5) * std::f32::consts::PI / 16.0;
            *sum = (sum.0 + a.cos(), sum.1 + a.sin());
        }
        // Eighths of the circle, clockwise from the right.
        let mut eighths = sums.map(|(x, y)| if x.hypot(y) < 0.5 { -1 } else { (y.atan2(x) / std::f32::consts::FRAC_PI_4).round().rem_euclid(8.0) as i32 });
        // Tables that do not lead to eight places: from the top, clockwise.
        if (0..8).any(|e| !eighths.contains(&e)) { eighths = std::array::from_fn(|i| (i as i32 + 6) % 8); }
        if self.art.is_some() {
            return eighths.map(|e| {
                let (x, y) = [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0), (-1.0, -1.0), (0.0, -1.0), (1.0, -1.0)][e as usize % 8];
                (GRID.0 + x * GRID_STEP * GRID.2, GRID.1 + y * GRID_STEP * GRID.2)
            });
        }
        eighths.map(|e| { let a = e as f32 * std::f32::consts::FRAC_PI_4; (BOX / 2.0 + RADIUS * a.cos(), BOX / 2.0 + RADIUS * a.sin()) })
    }

    /// The level's map with the hero and the game's marks. World x is to the picture's right, y up.
    fn map(&mut self, mem: &Mem, hero: Option<u32>) -> serde_json::Value {
        let f = |a: u32| f32::from_bits(mem.i32(a) as u32);
        let state = self.at(mem, MAP);
        let image = mem.i32(state + 4);
        if image != self.image {
            self.icons.remove(&self.map_key);
            (self.image, self.map, self.map_loading, self.map_key) = (image, None, None, 0);
            if let Some(disc) = self.disc.clone().filter(|_| (1..=20).contains(&image)) {
                self.map_loading = Some(Loading::start(image, move || load_map(&disc, image)
                    .map_err(|e| crate::log!("rac4 map {image}: not read ({e})")).ok()));
            }
        }
        let [cx, cy, width, height] = [0x10, 0x14, 0x18, 0x1C].map(|o| f(state + o));
        let sound = |v: f32| v.is_finite() && v.abs() < 1e6;
        let (Some(picture), Some(hero)) = (&self.map, hero) else { return serde_json::Value::Null };
        if ![cx, cy, width, height].into_iter().all(sound) || width < 1.0 || height < 1.0 { return serde_json::Value::Null; }
        // The companion's maps are square: the longer side fills it.
        let side = width.max(height);
        if self.map_key == 0 {
            self.map_made = (self.map_made + 1) & 0xFFFF;
            self.map_key = MAP_KEY | self.map_made << 8 | image;
            self.icons.insert(self.map_key, Arc::new(square(picture, side / width, side / height)));
        }
        let place = |x: f32, y: f32| (0.5 + (x - cx) / side, 0.5 - (y - cy) / side);
        let (x, y, yaw) = (f(hero + HERO_POSITION), f(hero + HERO_POSITION + 4), f(hero + HERO_YAW));
        if !sound(x) || !sound(y) { return serde_json::Value::Null; }
        let (u, v) = place(x, y);
        let yaw = if sound(yaw) { yaw } else { 0.0 };

        // Drawn from the last kind to the first, as the game does; the hero is the companion's own arrow.
        let (marks_at, kinds) = (self.at(mem, MARKS), self.at(mem, MARK_KINDS));
        let mut marks = Vec::new();
        for m in (0..64).map(|i| marks_at + i * 0x1C) {
            let (kind, x, y) = (mem.i16(m) as i32, f(m + 8), f(m + 0xC));
            let own = mem.i32(m + 0x14) == mem.i32(hero + HERO_MOBY);
            if !(0..20).contains(&kind) || (kind == 0 && own) || !sound(x) || !sound(y) { continue; }
            let (u, v) = place(x, y);
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) { continue; }
            let record = kinds + kind as u32 * 0x10;
            let picture = if kind == 0 { OTHER_HERO } else { mem.i32(record) };
            let row = mem.i32(m + 4);
            let (row, column) = (if row < 0 { mem.u8(record + 4) as i32 } else { row }, mem.u8(record + 5) as u32);
            let colour = if row < 64 && column < 4 { mem.i32(self.at(mem, COLOURS) + row as u32 * 16 + column * 4) as u32 } else { 0x8080_8080 };
            let key = self.tinted(picture, colour & 0xFF_FFFF);
            if key != 0 { marks.push((kind, serde_json::json!([key, u, v, false]))); }
        }
        marks.sort_by_key(|m| -m.0);
        let arrow = self.own_or(HERO_ARROW, 0);
        let marks: Vec<_> = marks.into_iter().map(|m| m.1).collect();
        serde_json::json!({"key": self.map_key, "hero": [u, v], "dir": [yaw.cos(), -yaw.sin()], "arrow": arrow, "marks": marks})
    }

    /// The pause page while the game's pause menu is up, the mission played, the missions' points and the skill points.
    fn companion(&mut self, mem: &Mem, phase: Phase) {
        if self.skills.is_empty() { self.read_skills(mem); }
        let done = |level: i32| mem.i32(self.at(mem, SKILLS_DONE) + ((level - 1) % 20) as u32 * 4) & 0x7FFF;
        let skill_found: u32 = SKILL_LEVELS.iter().map(|&l| done(l).count_ones()).sum();
        let skill_total = SKILL_LEVELS.len() * 15;
        let here = done(self.level);
        let rows: Vec<_> = self.skills.iter().map(|s| serde_json::json!({"id": s.bit, "name": s.name, "instruction": s.instruction,
            "complete": here >> s.bit & 1 != 0})).collect();
        let points = self.points(mem);
        let (star, medal) = (self.own_or(STAR, POINTS_ICON), self.own_or(MEDAL, STAR_ICON));
        let (tick, bolt) = (self.own_or(TICK, STAR_ICON), self.own_or(BOLT, 0));
        let collectibles = serde_json::json!({"level": self.level, "goldFound": points, "goldTotal": MISSION_POINTS, "skillFound": skill_found,
            "skillTotal": skill_total, "skills": rows, "boltIcon": star, "skillIcon": medal, "checkIcon": tick});

        self.menu_open = phase == Phase::Menu && mem.i32(self.at(mem, MODE)) == MODE_PAUSE;
        let list = self.list(mem).filter(|_| self.menu_open && !self.shared(mem));
        self.menu_up = list.is_some();
        let planet = level_name(self.level);
        let mission = mem.i32(self.at(mem, MISSION));
        let mission = self.mission(mem, self.level, mission).map_or(String::new(), |m| self.text(mem, mem.i16(m + 8)));
        let objectives: Vec<_> = Some(mission).filter(|m| !m.is_empty() && m != "#").into_iter().collect();
        let mode = if self.menu_open { 3 } else if phase == Phase::Scene { 1 } else { 0 };
        let mut out = serde_json::json!({"menu": self.menu_open, "mode": mode, "collectibles": collectibles, "objectives": objectives,
            "mapTitle": planet.to_uppercase()});
        if self.menu_open {
            let rows: Vec<_> = list.map_or(Vec::new(), |(rows, count, chosen)| (0..count).map(|i| {
                let label = pointer(mem.i32(rows + i as u32 * 12 + 4), 0).map_or(String::new(), |s| string(mem, s));
                serde_json::json!({"label": label, "focus": i == chosen, "touch": [i, 0]})
            }).collect());
            out["start"] = serde_json::json!({"rows": rows, "planet": planet, "location": "",
                "objective": objectives.first().cloned().unwrap_or_default(), "bolts": mem.i32(self.at(mem, PROGRESS)),
                "goldFound": points, "goldTotal": MISSION_POINTS, "skillFound": skill_found, "skillTotal": skill_total,
                "boltIcon": star, "skillIcon": medal, "moneyIcon": bolt, "sub": !self.menu_up, "title": "GAME MENU"});
        }
        self.companion = out.to_string();
    }

    /// The menu's list, while one is open: its rows, how many and the one chosen.
    fn list(&self, mem: &Mem) -> Option<(u32, i32, i32)> {
        let list = self.at(mem, LIST);
        let (count, rows) = (mem.i32(list + 0x30), pointer(mem.i32(list + 0x3C), 12 * 12)?);
        (mem.u8(list + 0x24) != 0 && (1..=12).contains(&count)).then(|| (rows, count, mem.i32(list + 0x2C)))
    }

    /// A tap on row `row` of the menu's list: moves the game's choice there. False when the row cannot be chosen.
    pub fn choose(&self, mem: &Mem, row: i32) -> bool {
        let Some((rows, count, _)) = self.list(mem).filter(|_| self.menu_up && !self.shared(mem)) else { return false };
        if !(0..count).contains(&row) || mem.u8(rows + row as u32 * 12) == 0 { return false; }
        mem.write_i32(self.at(mem, LIST) + 0x2C, row);
        true
    }

    /// The record of mission `index` of `level`.
    fn mission(&self, mem: &Mem, level: i32, index: i32) -> Option<u32> {
        let set = mem.i32(self.at(mem, LEVEL_SETS) + (level % 20) as u32 * 4);
        if !(0..64).contains(&index) || !(0..SET_COUNT).contains(&set) { return None; }
        let id = mem.i32(self.at(mem, SETS) + set as u32 * 0x38 + 0x10).checked_add(index)?;
        (1..MISSION_COUNT).contains(&id).then(|| self.at(mem, MISSIONS) + id as u32 * 0x60)
    }

    /// The missions' points earned (func_004FC518).
    fn points(&self, mem: &Mem) -> i32 {
        let at = self.at(mem, MISSIONS_DONE);
        (1..16).map(|level| {
            let done = mem.bytes(at + (level as u32 - 1) * 0x304, 0x300);
            (if level == 1 { 9 } else { 0 }..64).filter(|&i| done[i * 12 + 10] != 0)
                .filter(|&i| self.mission(mem, level, i as i32).map_or(false, |m| mem.i32(m + 0x18) == 0)).map(|i| done[i * 12 + 10] as i32).sum::<i32>()
        }).sum()
    }

    /// The level's own skill points.
    fn read_skills(&mut self, mem: &Mem) {
        let level = (self.level - 1) % 20;
        if !SKILL_LEVELS.contains(&(level + 1)) { return; }
        let mut skills = Vec::new();
        let table = self.at(mem, SKILLS);
        for r in (0..SKILL_RECORDS).map(|i| table + i * 0x30) {
            let bit = mem.i32(r).wrapping_sub(level * 30);
            if !(0..15).contains(&bit) { continue; }
            let name = self.text(mem, mem.i16(r + 0xC));
            if name.is_empty() { return; }
            let instruction = self.text(mem, mem.i16(r + 0x10));
            skills.push(Skill { bit: bit as u32, name, instruction });
        }
        self.skills = skills;
    }

    /// Reads the game's text table, again when the game has loaded another.
    fn text_table(&mut self, mem: &Mem) {
        let (at, count) = (mem.i32(self.at(mem, TEXTS)), mem.i32(self.at(mem, TEXT_INFO) + 0x18));
        if !(1..=0x8000).contains(&count) { return; }
        let Some(records) = pointer(at, count as u32 * 16).filter(|&r| (r, count) != self.texts_at) else { return };
        self.texts_at = (records, count);
        self.texts.clear();
        self.names.clear();
        self.skills.clear();
        for r in mem.bytes(records, count as usize * 16).chunks_exact(16) {
            // The game takes the first record of an id.
            if let Some(text) = pointer(word(r, 0), 0) { self.texts.entry(u16::from_le_bytes([r[4], r[5]])).or_insert(text); }
        }
    }

    /// The game's text `id`, without its colour and button codes.
    fn text(&mut self, mem: &Mem, id: i16) -> String {
        let id = id as u16;
        if let Some(n) = self.names.get(&id) { return n.clone(); }
        let Some(&at) = self.texts.get(&id).filter(|_| id != 0) else { return String::new() };
        let text = string(mem, at);
        self.names.insert(id, text.clone());
        text
    }

    /// The texture key of a HUD picture, 0 while it cannot be read.
    fn icon(&mut self, key: i32) -> i32 {
        if !(1..0xFFFF).contains(&key) { return 0; }
        if self.icons.contains_key(&key) { return key; }
        match self.hud.as_ref().and_then(|h| picture(h, key as u16, 0)) { Some(p) => { self.icons.insert(key, Arc::new(p)); key } None => 0 }
    }

    /// The game's picture `picture` in its text's colour, or while there is none the companion's own `instead`.
    fn own_or(&mut self, picture: i32, instead: i32) -> i32 { match self.tinted(picture, TEXT_TINT) { 0 => instead, key => key } }

    /// A HUD picture in the colour `tint` (0xBBGGRR, 0x80 as it is).
    fn tinted(&mut self, picture: i32, tint: u32) -> i32 {
        if let Some(&key) = self.tints.get(&(picture, tint)) { return key; }
        let plain = self.icon(picture);
        if plain == 0 || self.tints.len() >= TINTS { return plain; }
        let out = tinted(&self.icons[&plain], tint);
        let key = TINTED_KEY | self.tints.len() as i32;
        self.icons.insert(key, Arc::new(out));
        self.tints.insert((picture, tint), key);
        key
    }
}

fn off(generation: u64) -> String { serde_json::json!({"enabled": false, "gc": true, "dl": true, "generation": generation, "pages": []}).to_string() }

/// Whether the game lets the hero open the quick select (hero_can_open_weapon_panel).
fn can_equip(mem: &Mem, hero: u32) -> bool {
    mem.i32(hero + HERO_LOCKED) == 0 && f32::from_bits(mem.i32(hero + HERO_HEALTH) as u32) > 0.0 && mem.i32(hero + HERO_VEHICLE) == 0
        && !matches!(mem.i32(hero + HERO_STATE), 0x39 | 0x68 | 0x6A | 0x76 | 0x7A | 0x7B | 0x7E | 0x7F | 0x94 | 0x99)
}

fn string(mem: &Mem, at: u32) -> String {
    let raw = mem.bytes(at, 600.min(RAM - at) as usize);
    clean(&raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())])
}

/// `picture` in the middle of a square, which is `across` and `down` times its width and height: [w, h, ARGB...].
fn square(picture: &Picture, across: f32, down: f32) -> Vec<i32> {
    let mut out = vec![MAP_SIDE as i32, MAP_SIDE as i32];
    let along = |i: usize, times: f32, size: usize| {
        let at = ((i as f32 + 0.5) / MAP_SIDE as f32 - 0.5) * times + 0.5;
        (0.0..1.0).contains(&at).then(|| ((at * size as f32) as usize).min(size - 1))
    };
    let columns: Vec<_> = (0..MAP_SIDE).map(|x| along(x, across, picture.width)).collect();
    for y in 0..MAP_SIDE {
        let row = along(y, down, picture.height);
        out.extend(columns.iter().map(|&x| match (x, row) { (Some(x), Some(y)) => picture.pixels[y * picture.width + x], _ => 0 }));
    }
    out
}

/// The disc's table of contents, sector 1001.
const TOC: u64 = 1001 * 2048;
/// In it, the levels: 24 bytes each, three (header sector, sectors) pairs.
const TOC_LEVELS: u64 = 0xC430;
/// The maps: their first sector, and a (sector, sectors) pair each.
const TOC_BASE: u64 = 0xB444;
const TOC_MAPS: u64 = 0xB8C8;

/// The level's HUD pictures. A level's header is 0xC68 bytes: +4 its file's first sector, +8 the level, +0x18 the data's
/// sector in it. The data opens with (offset, size) pairs; the HUD's header is the fifth, its five banks follow.
fn load_hud(disc: &str, level: i32) -> Read<Hud> {
    let mut disc = DiscImage::open(disc).map_err(|e| e.to_string())?;
    let mut read = |at: u64, len: usize| disc.read_at(at, len).map_err(|e| e.to_string());
    let table = read(TOC + TOC_LEVELS, 100 * 24)?;
    let data = table.chunks_exact(8).map(|p| word(p, 0)).filter(|&sector| sector > 1001).find_map(|sector| {
        let header = read(sector as u64 * 2048, 0x1C).ok()?;
        (word(&header, 0) == 0xC68 && word(&header, 8) == level).then(|| (word(&header, 4) as u32 as u64 + word(&header, 0x18) as u32 as u64) * 2048)
    }).ok_or("level not on the disc")?;
    let sections = read(data, 0x70)?;
    let mut section = |i: usize| -> Read<Vec<u8>> {
        let (at, size) = (word(&sections, i * 8), word(&sections, i * 8 + 4));
        if size == 0 { return Ok(Vec::new()); }
        if at <= 0 || !(0..0x100_0000).contains(&size) { return Err(format!("section {i} at {at:#x}, {size:#x} bytes")); }
        read(data + at as u64, size as usize)
    };
    let header = unpack(section(4)?)?;
    let mut banks: [Vec<u8>; rc_formats::hud::BANKS] = Default::default();
    for (i, bank) in banks.iter_mut().enumerate() { *bank = unpack(section(5 + i)?)?; }
    dl_hud(header, &banks)
}

/// Up Your Arsenal's tables but for the first: a picture has one frame, so its record is only (number, frame).
fn dl_hud(mut header: Vec<u8>, banks: &[Vec<u8>; rc_formats::hud::BANKS]) -> Read<Hud> {
    let icons = word(&header, 4) as usize;
    for icon in header.get_mut(icons..).ok_or("no pictures' table")?.chunks_exact_mut(8).take_while(|i| i[..2] != [0xFF, 0xFF]) {
        icon[2..4].copy_from_slice(&1u16.to_le_bytes());
    }
    for (i, bank) in banks.iter().enumerate() {
        header.get_mut(0x54 + i * 4..0x58 + i * 4).ok_or("the pictures' header is cut short")?.copy_from_slice(&(bank.len() as u32).to_le_bytes());
    }
    parse_hud(header, banks)
}

/// Map picture `image`, 1 to 20.
fn load_map(disc: &str, image: i32) -> Read<Picture> {
    let mut disc = DiscImage::open(disc).map_err(|e| e.to_string())?;
    let mut read = |at: u64, len: usize| disc.read_at(at, len).map_err(|e| e.to_string());
    let base = word(&read(TOC + TOC_BASE, 4)?, 0);
    let pair = read(TOC + TOC_MAPS + (image as u64 - 1) * 8, 8)?;
    let (sector, count) = (word(&pair, 0), word(&pair, 4));
    if base <= 0 || sector < 0 || !(1..0x1000).contains(&count) { return Err(format!("no picture (sector {base} + {sector}, {count})")); }
    pif(&unpack(read((base as u64 + sector as u64) * 2048, count as usize * 2048)?)?)
}

/// A picture file: "2FIP", +8 the width, height and the GS' format (0x13 a byte a pixel, 0x14 half of one; 0x80 more:
/// laid out as the GS keeps it), at +0x20 the palette, then the pixels.
fn pif(data: &[u8]) -> Read<Picture> {
    if data.get(..4) != Some(b"2FIP") || data.len() < 0x20 { return Err("not a picture file".into()); }
    let [width, height, kind] = [8, 12, 16].map(|at| word(data, at));
    if ![width, height].iter().all(|v| (16..=1024).contains(v) && v % 16 == 0) { return Err(format!("a picture of {width} x {height}")); }
    let (width, height) = (width as usize, height as usize);
    let (colours, bytes) = match kind & 0x7F { 0x13 => (256, width * height), 0x14 => (16, width * height / 2), _ => return Err(format!("picture format {kind:#x}")) };
    let start = 0x20 + colours * 4;
    let (palette, stored) = (data.get(0x20..start), data.get(start..start + bytes));
    let (Some(palette), Some(stored)) = (palette, stored) else { return Err("a picture cut short".into()) };
    let indices = match (colours, kind & 0x80 != 0) {
        (256, false) => stored.to_vec(),
        (256, true) => unswizzle8(stored, width),
        (_, false) => stored.iter().flat_map(|b| [b & 15, b >> 4]).collect(),
        (_, true) => unswizzle4(stored, width, height),
    };
    // A palette of 256 has every other eight colours changed over.
    let colour = |i: u8| { let i = if colours == 256 { rc_formats::texture::clut_index(i as u32) as usize } else { i as usize } * 4; argb(&palette[i..i + 4]) };
    Ok(Picture { width, height, pixels: indices.into_iter().map(colour).collect() })
}

/// OpenRAC's extractor/pictures.py, unswizzle4: a 4-bit picture stored as the 16-bit one of half its size that the game
/// uploads it as.
pub(crate) fn unswizzle4(stored: &[u8], width: usize, height: usize) -> Vec<u8> {
    const NIBBLES: [[usize; 8]; 4] = [[0, 8, 32, 40, 64, 72, 96, 104], [16, 24, 48, 56, 80, 88, 112, 120],
        [65, 73, 97, 105, 1, 9, 33, 41], [81, 89, 113, 121, 17, 25, 49, 57]];
    const HALVES: [[usize; 16]; 2] = [[0, 2, 8, 10, 16, 18, 24, 26, 1, 3, 9, 11, 17, 19, 25, 27],
        [4, 6, 12, 14, 20, 22, 28, 30, 5, 7, 13, 15, 21, 23, 29, 31]];
    let mut half = [(0, 0); 32];
    for (y, row) in HALVES.iter().enumerate() { for (x, &n) in row.iter().enumerate() { half[n] = (x, y); } }
    (0..width * height).map(|i| {
        let (x, y) = (i % width, i / width);
        let (bx, by) = (x % 32, y % 16);
        let nibble = NIBBLES[by % 4][(bx + 4 * (by / 4 % 2)) % 8] + 2 * (bx / 8);
        let (across, down) = half[nibble / 4];
        let at = ((y / 16 * 8 + by / 4 * 2 + down) * (width / 2) + x / 32 * 16 + across) * 4 + nibble % 4;
        stored.get(at / 2).map_or(0, |b| if at % 2 != 0 { b >> 4 } else { b & 15 })
    }).collect()
}

/// OpenRAC's extractor/level.py, unswizzle: an 8-bit picture as the GS lays it out.
fn unswizzle8(stored: &[u8], width: usize) -> Vec<u8> {
    let mut out = vec![0; stored.len()];
    for (i, &value) in stored.iter().enumerate() {
        let pair = i / (width * 2);
        let row = if pair % 2 == 0 { pair * 2 } else { (pair - 1) * 2 + 1 };
        let turn = (i / 16 + pair / 2) % 2;
        let odd = i % 2;
        let lane = if odd == 0 { i % 4 + turn } else { i % 4 + 4 - turn } % 4;
        let x = i / 4 % 4 + (lane + i % (width * 2) / 32 * 4) * 4;
        let at = (x % width + (row + odd * 2) * width).min(stored.len() - 1);
        out[at] = value;
    }
    out
}

fn level_name(level: i32) -> &'static str {
    match level % 20 {
        1 => "DreadZone Station", 2 => "Catacrom Graveyard", 4 => "Sarathos Swamp", 5 => "Dark Cathedral", 6 => "Temple of Shaar",
        7 => "Valix Lighthouse", 8 => "Mining Facility", 10 => "Torval Ruins", 11 => "Tempus Station", 13 => "Maraxus Prison",
        14 => "Ghost Station", 15 => "Control Level", _ => "",
    }
}

/// The missions' points: a target.
fn points_icon() -> Vec<i32> {
    drawn(|x, y| {
        let r = (x * x + y * y).sqrt();
        ((14.5 - r).clamp(0.0, 1.0), if r < 4.0 || (7.0..10.5).contains(&r) { [230.0, 60.0, 40.0] } else { [240.0, 230.0, 210.0] })
    })
}

#[cfg(test)]
#[path = "dl_tests.rs"]
mod tests;
