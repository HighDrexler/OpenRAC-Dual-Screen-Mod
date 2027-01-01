//! Up Your Arsenal (NTSC-U and PAL): the companion's quick select, map, pause list and collectibles, read from the
//! game's memory and disc.
//!
//! After OpenRAC's rac3 decomp (OpenRAC/rac3-decomp: src/levels/shared, config/names.tsv) and the port's own reading of
//! the game (port/game/rac3-pal/host). Three kinds of place:
//!
//! * globals below the level programs (the hero, the items, the bolts), the same address on both discs;
//! * tables each level's program carries ([`crate::uya_addr`]): the level's own address on NTSC-U, Veldin's asked of
//!   OpenRAC's `relocate_level_data` on PAL;
//! * the HUD's pictures and the maps, read from the disc.
//!
//! The JSON is Going Commando's (crate::gc), with `"uya": true` for the companion's titles.

use crate::art::{self, Art};
use crate::image::DiscImage;
use crate::mem::Mem;
use crate::uya_addr::{Table, NTSC, PAL_VELDIN};
use rc_formats::hud::Hud;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

const RAM: u32 = 0x0200_0000;
/// The single-player levels are 1 to 36; the vid-comics, where Qwark is played, 30 to 36.
const LEVELS: std::ops::RangeInclusive<i32> = 1..=36;
const FIRST_VIDCOMIC: i32 = 30;

/// The hero: +0x80 x, +0x84 y, +0x98 the facing angle, +0x25C4 his state, +0x25CC its type, +0x25E4 the body played
/// (0 Ratchet, 1 Clank, 2 Giant Clank, 3 the Tyhrra-Guise, 5 Qwark).
const HERO: u32 = 0x1A4BE0;
const HERO_STATE: u32 = HERO + 0x25C4;
const HERO_STATE_TYPE: u32 = HERO + 0x25CC;
const HERO_BODY: u32 = HERO + 0x25E4;
const HELD: u32 = 0x1A5E08;
/// The two quick select rings, eight item ids each, slot 0 up then clockwise.
const RINGS: [u32; 2] = [0x1D4C60, 0x1D4C80];
/// Per item: its row of the weapon table (its version), owned, ammo.
const ITEM_ROW: u32 = 0x1425C0;
const OWNED: u32 = 0x142CA0;
const AMMO: u32 = 0x1427F0;
const ITEMS: i32 = 0xA0;
/// The weapon table's rows: +4 the name's text id, +8 the slot (0 the hand), +0x38 the icon, +0x8A the ammo capacity.
const ROW_BYTES: u32 = 0xF0;
/// The Map-o-Matic, which changes the maps read.
const MAP_O_MATIC: u32 = 5;
const BOLTS: u32 = 0x142660;
/// Titanium bolts: a byte each, eight a level.
const TITANIUM: u32 = 0x1BBB18;
const TITANIUM_BYTES: usize = 37 * 8;
const TITANIUM_TOTAL: usize = 40;
const SKILLS: u32 = 0x1D54B0;
const SKILL_TOTAL: u32 = 30;

/// The disc's table of contents in memory: the maps' first sector, and per level (offset, size) in sectors, without
/// and with the Map-o-Matic.
const TOC: u32 = 0x160C40;
const TOC_BASE: u32 = TOC + 0x4954;
const TOC_MAPS: [u32; 2] = [TOC + 0x5DC8, TOC + 0x5FA8];

/// The map screen's state: +0xC the fog mask, +0x20 the icons, +0x28 the map is loaded, +0x410 its level.
const MAP_FOG: u32 = 0xC;
const MAP_ICONS: u32 = 0x20;
const MAP_LOADED: u32 = 0x28;
const MAP_LEVEL: u32 = 0x410;
const MAP_SIDE: usize = 512;
const FOG_BYTES: usize = MAP_SIDE * MAP_SIDE / 8;

/// The HUD's map backdrops (a frame a level, whose palette the map is drawn with) and map markers.
const BACKDROP: u16 = 0xE999;
const MARKERS: i32 = 0xE99A;

/// The pause menu's pages after its main one: weapons, gadgets, quick select and items (their first word is 1 while up).
const PAUSE_PAGES: [u32; 4] = [0x148, 0x1C8, 0x1E8, 0x278];
const PAUSE_ROW_BYTES: u32 = 0x14;

/// The companion's own pictures and the map's, by texture key.
const BOLT_ICON: i32 = 0x7E00_0001;
const STAR_ICON: i32 = 0x7E00_0002;
const PLANET_ICON: i32 = 0x7E00_0003;
/// The game's pictures: a bolt, a titanium bolt, a star, the hero on the map (a frame of the markers), an arrow back,
/// and the ringed mark for the companion's corner; and the colours it draws them in.
const BOLT: i32 = 0xED26;
const TITANIUM_BOLT: i32 = 0x7567;
const STAR: i32 = MARKERS;
const HERO_ARROW: i32 = 3 << 16 | MARKERS;
const RINGED: i32 = 0xED5C;
const TEXT_TINT: u32 = 0x66CCFF;
/// A skill point still to be earned.
const DIM_TINT: u32 = 0x14_3C66;
const ARROW_TINT: u32 = 0xE0FFE0;
const PLAIN_TINT: u32 = 0x808080;
const COLOURED_KEY: i32 = 0x7A00_0000;
const MAP_KEY: i32 = 0x7F00_0000;
const TINTED_KEY: i32 = 0x7C00_0000;

/// The ring's box (units the companion scales) and its slots' circle.
const BOX: f32 = 200.0;
const RADIUS: f32 = 72.0;
/// The size of a pixel of the game's own ring, whose places are 39 from its middle.
const RING_PIXEL: f32 = RADIUS / 39.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Version { Ntsc, Pal }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase { Playing, Scene, Menu, Away }

/// The game's own functions the companion calls on the game's thread (mod.cpp).
pub struct Calls {
    /// hero_item_request: asks for an item in the slot it belongs to. 1 when asked.
    pub equip: fn(i32) -> i32,
    /// map_transform_get: the level's world to map transform (x offset, x scale, y offset, y scale), where the hero is.
    pub transform: fn(i32) -> Option<[f32; 4]>,
    /// map_icons_setup: places the level's map icons and marks which are shown. False when it cannot be called.
    pub place_icons: fn(i32) -> bool,
}

/// A read of the disc in the background, for a level.
pub(crate) struct Loading<T> { level: i32, rx: Receiver<Option<T>> }

impl<T: Send + 'static> Loading<T> {
    pub(crate) fn start(level: i32, read: impl FnOnce() -> Option<T> + Send + 'static) -> Loading<T> {
        let (tx, rx) = channel();
        std::thread::spawn(move || { let _ = tx.send(read()); });
        Loading { level, rx }
    }
}

/// `loading`'s answer for `level`, once: Some(None) when the read failed or was another level's.
pub(crate) fn finished<T>(loading: &mut Option<Loading<T>>, level: i32) -> Option<Option<T>> {
    let l = loading.as_ref()?;
    let answer = match l.rx.try_recv() { Ok(v) => v, Err(TryRecvError::Empty) => return None, Err(_) => None };
    let answer = answer.filter(|_| l.level == level);
    *loading = None;
    Some(answer)
}

/// A level's map: its picture where it is not explored yet and where it is, as the backdrop palette's indices.
struct Map { fogged: Vec<u8>, explored: Vec<u8> }

pub struct Uya {
    pub json: String,
    pub companion: String,
    pub icons: HashMap<i32, Arc<Vec<i32>>>,
    /// The game's pause menu is up, on its list or one of its pages; the list itself is up (its taps are taken).
    pub menu_open: bool,
    pub menu_up: bool,
    version: Version,
    calls: Calls,
    /// OpenRAC's folder of the disc.
    disc: Option<String>,
    level: i32,
    generation: u64,
    tick: u64,
    /// The game's own font and menu shapes: read once, kept from level to level.
    art: Option<Art>,
    art_loading: Option<Loading<Art>>,
    hud: Option<Hud>,
    hud_loading: Option<Loading<Hud>>,
    map: Option<Map>,
    map_loading: Option<Loading<Map>>,
    /// The map picture's texture key, how many were made, and the fog it was made with.
    map_key: i32,
    map_made: i32,
    fog: Option<Vec<u8>>,
    marks: Vec<serde_json::Value>,
    /// The game's text table: id to string.
    texts: HashMap<i32, u32>,
    names: HashMap<i32, String>,
    /// Pictures in a colour: the picture and the colour to the texture key.
    coloured: HashMap<(i32, u32), i32>,
    skills: Vec<Skill>,
}

struct Skill { flag: u32, name: String, instruction: String }

fn pointer(v: i32) -> Option<u32> { let v = v as u32; (0x10_0000..RAM).contains(&v).then_some(v) }

impl Uya {
    pub fn new(version: Version, disc: Option<String>, calls: Calls) -> Uya {
        Uya { json: r#"{"enabled":false,"gc":true,"uya":true,"pages":[]}"#.into(), companion: String::new(), icons: HashMap::new(),
            menu_open: false, menu_up: false, version, calls, disc, level: -1, generation: 0, tick: 0, art: None, art_loading: None, hud: None, hud_loading: None,
            map: None, map_loading: None, map_key: 0, map_made: 0, fog: None, marks: Vec::new(), texts: HashMap::new(),
            names: HashMap::new(), coloured: HashMap::new(), skills: Vec::new() }
    }

    /// Where the loaded level's program keeps `table`.
    fn table(&self, mem: &Mem, table: Table) -> Option<u32> {
        let at = match self.version {
            Version::Ntsc => NTSC.iter().find(|l| l.0 == self.level)?.1[table as usize],
            Version::Pal => mem.relocate_level(1, PAL_VELDIN[table as usize]),
        };
        pointer(at as i32)
    }

    fn enter(&mut self, mem: &Mem, level: i32) {
        self.level = level;
        self.generation += 1;
        self.icons.clear();
        self.coloured.clear();
        self.names.clear();
        self.texts.clear();
        self.skills.clear();
        self.marks.clear();
        (self.hud, self.hud_loading, self.map, self.map_loading, self.fog) = (None, None, None, None, None);
        self.map_key = 0;
        (self.menu_open, self.menu_up) = (false, false);
        if level < 0 { return; }
        self.icons.insert(BOLT_ICON, Arc::new(crate::gc::platinum_icon()));
        self.icons.insert(STAR_ICON, Arc::new(star_icon()));
        self.icons.insert(PLANET_ICON, Arc::new(planet_icon()));
        match (&self.art, self.disc.clone()) {
            (Some(art), _) => art.insert(&mut self.icons),
            (None, Some(disc)) if self.art_loading.is_none() => {
                self.art_loading = Some(Loading::start(0, move || art::uya(&disc).map_err(|e| crate::log!("rac3 font and menu shapes not read ({e})")).ok()));
            }
            _ => {}
        }
        if let Some(disc) = self.disc.clone() {
            self.hud_loading = Some(Loading::start(level, move || match load_hud(&disc, level) {
                Ok(h) => Some(h),
                Err(e) => { crate::log!("rac3 level {level}: pictures not read ({e})"); None }
            }));
        }
        let set = (mem.u8(OWNED + MAP_O_MATIC) != 0) as usize;
        let entry = |set: usize| { let at = TOC_MAPS[set] + level as u32 * 8; (mem.i32(at), mem.i32(at + 4)) };
        let (base, map) = (mem.i32(TOC_BASE), [set, 0].into_iter().map(entry).find(|m| m.1 > 0));
        if let (Some(disc), Some((sector, count))) = (self.disc.clone(), map) {
            if base > 0 && sector >= 0 && count < 0x1000 {
                self.map_loading = Some(Loading::start(level, move || match load_map(&disc, base as u64 + sector as u64, count as usize) {
                    Ok(m) => Some(m),
                    Err(e) => { crate::log!("rac3 level {level}: map not read ({e})"); None }
                }));
            }
        }
        crate::log!("Up Your Arsenal companion: level {level}");
    }

    /// Each game tick: `level` the level played, -1 outside one; `request` a tap on the wheel (slot, item, generation).
    pub fn tick(&mut self, mem: &Mem, phase: Phase, level: i32, request: Option<(usize, i32, u64)>) {
        self.tick += 1;
        let level = if phase != Phase::Away && LEVELS.contains(&level) { level } else { -1 };
        if level != self.level { self.enter(mem, level); }
        if level < 0 {
            self.json = serde_json::json!({"enabled": false, "gc": true, "uya": true, "generation": self.generation, "pages": []}).to_string();
            self.companion = r#"{"menu":false,"mode":0}"#.into();
            return;
        }
        if let Some(Some(art)) = finished(&mut self.art_loading, 0) { art.insert(&mut self.icons); self.art = Some(art); }
        if let Some(Some(hud)) = finished(&mut self.hud_loading, level) { self.hud = Some(hud); }
        if let Some(Some(map)) = finished(&mut self.map_loading, level) { self.map = Some(map); }
        if self.tick % 6 != 1 && request.is_none() { return; }
        self.text_table(mem);

        let on_foot = phase == Phase::Playing && level < FIRST_VIDCOMIC && self.on_foot(mem);
        let owned = |id: i32| (1..ITEMS).contains(&id) && mem.u8(OWNED + id as u32) != 0;
        let pages = self.pages(mem, &owned);
        if let Some((slot, id, generation)) = request {
            let listed = pages.get(slot / 8).and_then(|p| p.get(slot % 8)) == Some(&id);
            if generation == self.generation && on_foot && listed && owned(id) { (self.calls.equip)(id); }
        }
        let held = mem.i32(HELD);
        let pages: Vec<_> = pages.iter().map(|ids| {
            let slots: Vec<_> = ids.iter().enumerate().map(|(i, &id)| {
                let angle = i as f32 * std::f32::consts::FRAC_PI_4;
                let (x, y) = (BOX / 2.0 + RADIUS * angle.sin(), BOX / 2.0 - RADIUS * angle.cos());
                let Some(row) = self.row(mem, id).filter(|_| id != 0) else {
                    return serde_json::json!({"id": 0, "key": 0, "x": x, "y": y, "enabled": false});
                };
                let capacity = mem.i16(row + 0x8A) as i32;
                let key = self.coloured(mem.i16(row + 0x38) as u16 as i32, TEXT_TINT);
                let name = self.text(mem, mem.i32(row + 4));
                serde_json::json!({"id": id, "key": key, "name": name, "x": x, "y": y,
                    "ammo": if capacity > 0 { mem.i32(AMMO + 4 * id as u32) } else { -1 }, "max": capacity,
                    "enabled": on_foot && owned(id), "selected": held == id})
            }).collect();
            serde_json::json!({"slots": slots, "draws": []})
        }).collect();
        let map = self.map(mem, phase);
        self.companion(mem, phase);
        let logo = self.own_or(RINGED, PLAIN_TINT, PLANET_ICON);
        // A scene leaves the companion to its Skip button.
        self.json = serde_json::json!({"enabled": phase != Phase::Scene, "gc": true, "uya": true, "generation": self.generation, "pages": pages,
            "box": [0, 0, BOX, BOX], "ring": [BOX / 2.0, BOX / 2.0, RING_PIXEL], "held": held, "logo": logo, "map": map, "art": self.art.is_some(), "glyphs": []}).to_string();
    }

    /// Ratchet on his own feet, as OpenRAC's own weapon keys ask: his body, not in a vehicle, swimming or grinding.
    fn on_foot(&self, mem: &Mem) -> bool {
        mem.u8(HERO_BODY) == 0 && !matches!(mem.i32(HERO_STATE), 0x12 | 0x27..=0x2A | 0x31..=0x35 | 0x3E)
    }

    /// The weapon table's row of `item`, its current version.
    fn row(&self, mem: &Mem, item: i32) -> Option<u32> {
        if !(0..ITEMS).contains(&item) { return None; }
        let row = self.table(mem, Table::Weapons)? + mem.u8(ITEM_ROW + item as u32) as u32 * ROW_BYTES;
        (row + ROW_BYTES <= RAM).then_some(row)
    }

    /// The wheel's pages: the game's rings, then the weapons owned that are on neither.
    fn pages(&self, mem: &Mem, owned: &dyn Fn(i32) -> bool) -> Vec<Vec<i32>> {
        let mut pages: Vec<Vec<i32>> = RINGS.iter().map(|&ring| (0..8).map(|k| mem.i32(ring + 4 * k))
            .map(|id| if (1..ITEMS).contains(&id) { id } else { 0 }).collect()).collect();
        if pages[1].iter().all(|&id| id == 0) { pages.pop(); }
        // By row, so that a weapon listed under two ids shows once.
        let mut rows: Vec<u8> = pages.iter().flatten().filter(|&&id| id != 0).map(|&id| mem.u8(ITEM_ROW + id as u32)).collect();
        let mut extra = Vec::new();
        for id in (1..ITEMS).filter(|&id| owned(id)) {
            let Some(row) = self.row(mem, id) else { continue };
            let index = mem.u8(ITEM_ROW + id as u32);
            if index == 0 || mem.i32(row + 8) != 0 || mem.i16(row + 0x8A) <= 0 || rows.contains(&index) { continue; }
            rows.push(index);
            extra.push(id);
        }
        for chunk in extra.chunks(8).take(4) { let mut p = chunk.to_vec(); p.resize(8, 0); pages.push(p); }
        pages
    }

    /// The level's map, explored where the game's fog is lifted, with the hero and the markers on it.
    fn map(&mut self, mem: &Mem, phase: Phase) -> serde_json::Value {
        let Some(state) = self.table(mem, Table::Map) else { return serde_json::Value::Null };
        self.map_picture(mem, state);
        if self.map_key == 0 { return serde_json::Value::Null; }
        let Some(t) = (self.calls.transform)(self.level).filter(|t| t.iter().all(|v| v.is_finite()) && t[1] != 0.0 && t[3] != 0.0) else {
            return serde_json::Value::Null;
        };
        let f = |a: u32| f32::from_bits(mem.i32(a) as u32);
        let (u, v) = ((t[0] + t[1] * f(HERO + 0x80)) / 512.0, (t[2] + t[3] * f(HERO + 0x84)) / 512.0);
        if !u.is_finite() || !v.is_finite() { return serde_json::Value::Null; }
        // The facing on the map: the world direction through the map's axes, turned as the game's own arrow is.
        let mut a = f(HERO + 0x98);
        if mem.i32(HERO_STATE_TYPE) == 0xF { a += std::f32::consts::FRAC_PI_2; }
        if self.level == 12 { a += std::f32::consts::PI; }
        let a = if a.is_finite() { a } else { 0.0 };
        let (dx, dy) = (t[1] * a.cos(), t[3] * a.sin());
        let n = (dx * dx + dy * dy).sqrt().max(1e-6);
        // Only in play: with the game's map open its icons are the ones of the map looked at.
        if phase == Phase::Playing && self.tick % 30 < 6 { self.place_marks(mem, state); }
        let arrow = self.own_or(HERO_ARROW, ARROW_TINT, 0);
        serde_json::json!({"key": self.map_key, "hero": [u, v], "dir": [dx / n, dy / n], "arrow": arrow, "marks": self.marks})
    }

    /// Makes the map's picture: at first, then every three seconds when the hero has explored more.
    fn map_picture(&mut self, mem: &Mem, state: u32) {
        if self.map_key != 0 && self.tick % 180 >= 6 { return; }
        let (Some(map), Some(hud)) = (&self.map, &self.hud) else { return };
        // The mask has a bit for each pixel still hidden. Without one the map shows as explored.
        let fog = pointer(mem.i32(state + MAP_FOG)).filter(|&p| mem.i32(state + MAP_LOADED) != 0 && mem.i32(state + MAP_LEVEL) == self.level
            && p + FOG_BYTES as u32 <= RAM).map(|p| mem.bytes(p, FOG_BYTES));
        if self.map_key != 0 && (fog.is_none() || fog == self.fog) { return; }
        let Some(palette) = backdrop_palette(hud, self.level) else { return };
        let hidden = |i: usize| fog.as_ref().map_or(false, |f| f[i / 8] >> (i % 8) & 1 != 0);
        let mut out = vec![MAP_SIDE as i32, MAP_SIDE as i32];
        out.extend((0..MAP_SIDE * MAP_SIDE).map(|i| palette[(if hidden(i) { map.fogged[i] } else { map.explored[i] }) as usize]));
        self.icons.remove(&self.map_key);
        self.map_made = (self.map_made + 1) & 0xFFFF;
        self.map_key = MAP_KEY | self.map_made << 8 | self.level;
        self.icons.insert(self.map_key, Arc::new(out));
        self.fog = fog;
    }

    /// The map's markers. The game places them (map_icons_setup) in its list of 0x28-byte records: +4 flags (1 hidden,
    /// 4 the end, 0x80 big), +6 the HUD key, +8 its frame, +0x18 x, +0x1C y, +0x24 shown.
    fn place_marks(&mut self, mem: &Mem, state: u32) {
        let Some(own) = self.table(mem, Table::IconLists).and_then(|t| pointer(mem.i32(t + self.level as u32 * 4))) else { self.marks.clear(); return };
        if !(self.calls.place_icons)(self.level) || pointer(mem.i32(state + MAP_ICONS)) != Some(own) { self.marks.clear(); return; }
        let f = |a: u32| f32::from_bits(mem.i32(a) as u32);
        let mut marks = Vec::new();
        for r in (0..128u32).map(|i| own + i * 0x28).take_while(|r| r + 0x28 <= RAM) {
            let flags = mem.i16(r + 4) as u16;
            if flags & 4 != 0 { break; }
            let (x, y) = (f(r + 0x18), f(r + 0x1C));
            if flags & 1 != 0 || mem.i32(r + 0x24) == 0 || !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) { continue; }
            let key = self.mark_icon(mem, mem.i16(r + 6) as u16 as i32, mem.i16(r + 8).max(0) as i32);
            if key != 0 { marks.push(serde_json::json!([key, x, y, flags & 0x80 != 0])); }
        }
        self.marks = marks;
    }

    /// The pause page while the game's pause menu is up, the collectibles and the objectives.
    fn companion(&mut self, mem: &Mem, phase: Phase) {
        if self.skills.is_empty() { self.read_skills(mem); }
        let titanium = mem.bytes(TITANIUM, TITANIUM_BYTES).iter().filter(|&&b| b != 0).count().min(TITANIUM_TOTAL);
        let skill_found = (0..SKILL_TOTAL).filter(|i| mem.u8(SKILLS + i) != 0).count();
        let rows: Vec<_> = self.skills.iter().enumerate().map(|(i, s)| serde_json::json!({"id": i, "name": s.name, "instruction": s.instruction,
            "complete": mem.u8(SKILLS + s.flag) != 0})).collect();
        let (titanium_bolt, star) = (self.own_or(TITANIUM_BOLT, PLAIN_TINT, BOLT_ICON), self.own_or(STAR, TEXT_TINT, STAR_ICON));
        let (bolt, todo) = (self.own_or(BOLT, TEXT_TINT, 0), self.own_or(STAR, DIM_TINT, STAR_ICON));
        let collectibles = serde_json::json!({"level": self.level, "goldFound": titanium, "goldTotal": TITANIUM_TOTAL,
            "skillFound": skill_found, "skillTotal": SKILL_TOTAL, "skills": rows, "boltIcon": titanium_bolt, "skillIcon": star, "checkIcon": star, "todoIcon": todo});

        let pause = self.table(mem, Table::Pause);
        let running = |at: u32| pause.map_or(false, |p| mem.i32(p + at) == 1);
        let list = self.pause_list(mem);
        // The list opens the menu; its other pages (Options, Help, ...) follow until the game is played again.
        self.menu_up = phase == Phase::Menu && running(0) && list.is_some();
        self.menu_open = phase == Phase::Menu && (self.menu_open || self.menu_up || PAUSE_PAGES.iter().any(|&p| running(p)));
        let planet = self.planet(mem);
        let objectives = self.objectives(mem);
        let mode = if self.menu_open { 3 } else if phase == Phase::Scene { 1 } else { 0 };
        let mut out = serde_json::json!({"menu": self.menu_open, "mode": mode, "collectibles": collectibles, "objectives": objectives,
            "mapTitle": if planet.is_empty() { "PLANET MAP".to_string() } else { planet.to_uppercase() }});
        if self.menu_open {
            let (labels, cursor) = list.unwrap_or_default();
            let title = if self.menu_up { "" } else { labels.get(cursor).map_or("GAME MENU", |l| l.as_str()) };
            let rows: Vec<_> = labels.iter().enumerate().filter(|_| self.menu_up).map(|(i, label)|
                serde_json::json!({"label": label, "focus": i == cursor, "touch": [i, 0]})).collect();
            out["start"] = serde_json::json!({"rows": rows, "planet": planet, "location": "",
                "objective": objectives.first().cloned().unwrap_or_default(), "bolts": mem.i32(BOLTS),
                "goldFound": titanium, "goldTotal": TITANIUM_TOTAL, "skillFound": skill_found, "skillTotal": SKILL_TOTAL,
                "boltIcon": titanium_bolt, "skillIcon": star, "moneyIcon": bolt, "sub": !self.menu_up, "title": title});
        }
        self.companion = out.to_string();
    }

    /// The pause list's rows and count: 0x14 bytes each, +4 the label's text id, +8 enabled. The cursor follows the
    /// rows' pointer in the program, then their count.
    fn pause_rows(&self, mem: &Mem) -> Option<(u32, u32, i32)> {
        let at = self.table(mem, Table::Rows)?;
        let (rows, count) = (pointer(mem.i32(at))?, mem.i32(at + 0xC));
        ((1..=12).contains(&count) && rows + count as u32 * PAUSE_ROW_BYTES <= RAM).then_some((at + 8, rows, count))
    }

    fn pause_list(&mut self, mem: &Mem) -> Option<(Vec<String>, usize)> {
        let (cursor, rows, count) = self.pause_rows(mem)?;
        let labels = (0..count as u32).map(|i| self.text(mem, mem.i32(rows + i * PAUSE_ROW_BYTES + 4))).collect();
        Some((labels, usize::try_from(mem.i32(cursor)).ok()?))
    }

    /// A tap on row `row` of the pause list: moves the game's cursor there. False when the row cannot be chosen.
    pub fn choose(&self, mem: &Mem, row: i32) -> bool {
        let Some((cursor, rows, count)) = self.pause_rows(mem).filter(|_| self.menu_up) else { return false };
        if !(0..count).contains(&row) || mem.u8(rows + row as u32 * PAUSE_ROW_BYTES + 8) == 0 { return false; }
        mem.write_i32(cursor, row);
        true
    }

    /// The level's open objectives: 0x30-byte records, id 0 ends them; +0x18 flags (2 hidden, 1 done and hidden), +0x1C
    /// eight text ids, +0x2C state (1 open), +0x2E the text in use.
    fn objectives(&mut self, mem: &Mem) -> Vec<String> {
        let Some(list) = self.table(mem, Table::Objectives).and_then(|t| pointer(mem.i32(t + self.level as u32 * 4))) else { return Vec::new() };
        let mut out = Vec::new();
        for r in (0..32u32).map(|i| list + i * 0x30).take_while(|r| r + 0x30 <= RAM) {
            if mem.i16(r) == 0 { break; }
            let index = mem.i16(r + 0x2E);
            if mem.i16(r + 0x18) & 3 != 0 || mem.i16(r + 0x2C) != 1 || !(0..8).contains(&index) { continue; }
            let text = self.text(mem, mem.i16(r + 0x1C + index as u32 * 2) as i32);
            if !text.is_empty() { out.push(text); }
        }
        out
    }

    /// The skill points' names: rows of (place, name, description, flag, picture).
    fn read_skills(&mut self, mem: &Mem) {
        let Some(table) = self.table(mem, Table::Skills) else { return };
        let mut skills = Vec::new();
        for i in 0..SKILL_TOTAL {
            let row = table + i * 0x14;
            let flag = mem.i32(row + 12);
            if !(0..32).contains(&flag) { return; }
            let (name, instruction) = (self.text(mem, mem.i32(row + 4)), self.text(mem, mem.i32(row + 8)));
            if name.is_empty() { return; }
            skills.push(Skill { flag: flag as u32, name, instruction });
        }
        self.skills = skills;
    }

    /// The level's name: the game's own (its second name on the levels the galaxy map gives that one), else in English.
    fn planet(&mut self, mem: &Mem) -> String {
        let second = matches!(self.level, 1 | 2 | 4 | 5 | 8 | 9 | 10 | 13 | 14 | 18 | 23 | 27 | 28 | 29) as u32;
        let id = self.table(mem, Table::Names).map_or(0, |t| mem.i32(t + self.level as u32 * 8 + second * 4));
        let text = self.text(mem, id);
        if text.is_empty() { level_name(self.level).to_string() } else { text }
    }

    /// Reads the game's text table once a level: 16-byte records, +0 the string, +4 its id.
    fn text_table(&mut self, mem: &Mem) {
        if !self.texts.is_empty() { return; }
        let (Some(at), Some(info)) = (self.table(mem, Table::Text), self.table(mem, Table::TextInfo)) else { return };
        let (Some(records), count) = (pointer(mem.i32(at)), mem.i32(info + 0x2C)) else { return };
        if !(1..=0x8000).contains(&count) || records + count as u32 * 16 > RAM { return; }
        let word = |b: &[u8]| i32::from_le_bytes(b.try_into().unwrap());
        for r in mem.bytes(records, count as usize * 16).chunks_exact(16) {
            // The game takes the first record of an id.
            if let Some(text) = pointer(word(&r[0..4])) { self.texts.entry(word(&r[4..8])).or_insert(text); }
        }
    }

    /// The game's text `id`, without its colour and button codes.
    fn text(&mut self, mem: &Mem, id: i32) -> String {
        if let Some(n) = self.names.get(&id) { return n.clone(); }
        let Some(&at) = self.texts.get(&id).filter(|_| id > 0) else { return String::new() };
        let raw = mem.bytes(at, 600.min(RAM - at) as usize);
        let text = clean(&raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())]);
        self.names.insert(id, text.clone());
        text
    }

    /// The texture key of a HUD picture ((frame << 16) | HUD key), 0 while it cannot be read.
    fn icon(&mut self, key: i32) -> i32 {
        if key <= 0 { return 0; }
        if self.icons.contains_key(&key) { return key; }
        let picture = self.hud.as_ref().and_then(|h| picture(h, key as u16, key >> 16));
        match picture { Some(p) => { self.icons.insert(key, Arc::new(p)); key } None => 0 }
    }

    /// A marker's picture in its colour on the map (map_icon_color: 0xBBGGRR, 0x80 as it is).
    fn mark_icon(&mut self, mem: &Mem, hud: i32, frame: i32) -> i32 {
        let plain = self.icon(frame << 16 | hud);
        if plain == 0 || hud != MARKERS { return plain; }
        let tint = match frame {
            0 | 1 => 0x2020E0,
            5..=8 => match self.table(mem, Table::Tints) {
                Some(t) => (0..8).map(|k| (mem.i32(t + k * 8), mem.i32(t + k * 8 + 4))).take_while(|e| e.0 != -1)
                    .find(|e| e.0 == frame).map_or(0x7F7F7F, |e| e.1),
                None => 0x7F7F7F,
            },
            _ => return plain,
        };
        let key = TINTED_KEY | frame;
        if !self.icons.contains_key(&key) {
            let out = tinted(&self.icons[&plain], tint as u32);
            self.icons.insert(key, Arc::new(out));
        }
        key
    }

    /// A HUD picture in the colour `tint`.
    fn coloured(&mut self, picture: i32, tint: u32) -> i32 {
        if let Some(&key) = self.coloured.get(&(picture, tint)) { return key; }
        let plain = self.icon(picture);
        if plain == 0 || self.coloured.len() >= 256 { return plain; }
        let key = COLOURED_KEY | self.coloured.len() as i32;
        self.icons.insert(key, Arc::new(tinted(&self.icons[&plain], tint)));
        self.coloured.insert((picture, tint), key);
        key
    }

    /// The game's picture, or while there is none the companion's own `instead`.
    fn own_or(&mut self, picture: i32, tint: u32, instead: i32) -> i32 { match self.coloured(picture, tint) { 0 => instead, key => key } }
}

/// A picture in the colour `tint` (0xBBGGRR, 0x80 as it is).
pub(crate) fn tinted(picture: &[i32], tint: u32) -> Vec<i32> {
    let mut out = picture.to_vec();
    for p in out.iter_mut().skip(2) {
        let c = *p as u32;
        let channel = |at: u32, t: u32| (((c >> at) & 0xFF) * ((tint >> t) & 0xFF) / 0x80).min(255) << at;
        *p = (c & 0xFF00_0000 | channel(16, 0) | channel(8, 8) | channel(0, 16)) as i32;
    }
    out
}

/// The game's text bytes as text: its control codes dropped, line breaks as spaces. A byte from 0x80 starts a character
/// of two (font_decode_char), one of the game's own order past the plain letters: U+E000 and its glyph's number here.
pub(crate) fn clean(raw: &[u8]) -> String {
    let mut text = String::new();
    let mut bytes = raw.iter();
    while let Some(&b) = bytes.next() {
        match b {
            b'\n' => text.push(' '),
            0x20..=0x7E => text.push(b as char),
            0x80.. => { let Some(&low) = bytes.next() else { break }; text.extend(char::from_u32(0xE000 + ((b as u32 & 0x7F) << 8 | low as u32) + 0x7F).filter(|&c| c < '\u{E200}')); }
            _ => {}
        }
    }
    text.trim().to_string()
}

/// `0xAARRGGBB` of a palette entry, whose alpha is 0x80 for opaque.
pub(crate) fn argb(c: &[u8]) -> i32 {
    let a = (c[3] as u32 * 255 / 128).min(255);
    (a << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32) as i32
}

/// Frame `frame` of the HUD's picture `key`, as [w, h, ARGB...].
pub(crate) fn picture(hud: &Hud, key: u16, frame: i32) -> Option<Vec<i32>> {
    let t = hud.decode_frame_raw(picture_index(hud, key, frame)?).ok()?;
    let mut out = vec![t.width as i32, t.height as i32];
    out.extend(t.rgba.chunks_exact(4).map(argb));
    Some(out)
}

fn picture_index(hud: &Hud, key: u16, frame: i32) -> Option<usize> {
    let icon = hud.icons.iter().find(|e| e.id == key && key != 0xFFFF)?;
    (0..icon.frame_count as i32).contains(&frame).then_some(icon.first_frame as usize + frame as usize)
}

/// The colours of `level`'s map: its backdrop's palette.
fn backdrop_palette(hud: &Hud, level: i32) -> Option<Vec<i32>> {
    let palette = usize::try_from(hud.frames.get(picture_index(hud, BACKDROP, level)?)?.palette).ok()?;
    let at = hud.palettes.get(palette)?.offset();
    let clut = hud.banks[hud.palette_bank(palette)?].get(at..at + 1024)?;
    Some((0..256).map(|i| { let i = rc_formats::texture::clut_index(i) as usize * 4; argb(&clut[i..i + 4]) }).collect())
}

pub(crate) type Read<T> = Result<T, String>;

pub(crate) fn unpack(raw: Vec<u8>) -> Read<Vec<u8>> {
    if rc_formats::wad::is_wad(&raw) { rc_formats::wad::decompress(&raw).map_err(|e| e.to_string()) } else { Ok(raw) }
}

pub(crate) fn word(b: &[u8], at: usize) -> i32 { b.get(at..at + 4).map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap())) }

/// The first byte of `level`'s data on the disc (OpenRAC's rac3_level_program): the table of contents from sector 1001
/// has global headers, each sized by its first word, then the level table: three (header sector, sectors) pairs a level.
/// A level's header is 0x60 bytes: +4 its file's first sector, +8 the level, +0x10 the data's sector in the file.
fn level_data(disc: &mut DiscImage, level: i32) -> Read<u64> {
    const TOC_SECTOR: i32 = 1001;
    const PAIR: usize = 24;
    let toc = disc.read_at(TOC_SECTOR as u64 * 2048, 0x20_0000).map_err(|e| e.to_string())?;
    let place = |lba: i32| (lba > TOC_SECTOR).then(|| (lba - TOC_SECTOR) as usize * 2048).filter(|&at| at + 0x60 <= toc.len());
    let header = |lba: i32| place(lba).filter(|&at| matches!(word(&toc, at), 0x60 | 0xC68 | 0x1018 | 0x1818 | 0x2A0 | 0x137C | 0x26F0));
    let mut table = 0;
    loop {
        if table + PAIR > toc.len() { return Err("no level table".into()); }
        let [a, b, c] = [0, 8, 16].map(|k| word(&toc, table + k));
        if header(a).is_some() && header(b).is_some() && (c == 0 || header(c).is_some()) { break; }
        match a {
            0 => table += 4,
            8..=0x10000 if a % 4 == 0 => table += a as usize,
            _ => return Err("no level table".into()),
        }
    }
    (0..300).filter_map(|k| header(word(&toc, table + k * 8))).find(|&at| word(&toc, at) == 0x60 && word(&toc, at + 8) == level)
        .map(|at| (word(&toc, at + 4) as u64 + word(&toc, at + 0x10) as u64) * 2048).ok_or_else(|| "level not on the disc".into())
}

/// The level's HUD pictures. The level's data opens with (offset, size) pairs: its program, core index, GS memory, the
/// HUD's header, its five banks.
fn load_hud(disc: &str, level: i32) -> Read<Hud> {
    let io = |e: std::io::Error| e.to_string();
    let mut disc = DiscImage::open(disc).map_err(io)?;
    let data = level_data(&mut disc, level)?;
    let sections = disc.read_at(data, 0x48).map_err(io)?;
    let mut section = |i: usize| -> Read<Vec<u8>> {
        let (at, size) = (word(&sections, i * 8), word(&sections, i * 8 + 4));
        if size == 0 { return Ok(Vec::new()); }
        if at <= 0 || !(0..0x100_0000).contains(&size) { return Err(format!("section {i} at {at:#x}, {size:#x} bytes")); }
        disc.read_at(data + at as u64, size as usize).map_err(|e| e.to_string())
    };
    let header = section(3)?;
    let mut banks: [Vec<u8>; rc_formats::hud::BANKS] = Default::default();
    for (i, bank) in banks.iter_mut().enumerate() { *bank = unpack(section(4 + i)?)?; }
    parse_hud(header, &banks)
}

/// The header's counts are worked out from its tables: the icons to their 0xFFFF, the frames to the palettes.
pub(crate) fn parse_hud(mut header: Vec<u8>, banks: &[Vec<u8>; rc_formats::hud::BANKS]) -> Read<Hud> {
    let (icons, frames, palettes) = (word(&header, 4) as usize, word(&header, 8) as usize, word(&header, 12) as usize);
    let count = header.get(icons..).and_then(|t| t.chunks_exact(8).position(|e| e[..2] == [0xFF, 0xFF])).ok_or("the pictures' table has no end")? + 1;
    let pairs = palettes.checked_sub(frames).ok_or("the pictures' tables are out of order")? / 4;
    header[0..2].copy_from_slice(&u16::try_from(count).map_err(|e| e.to_string())?.to_le_bytes());
    header[2..4].copy_from_slice(&u16::try_from(pairs).map_err(|e| e.to_string())?.to_le_bytes());
    rc_formats::hud::parse_hud(&header, std::array::from_fn(|b| banks[b].as_slice())).map_err(|e| e.to_string())
}

/// A level's map: a WAD block whose first offsets lead to the fog's tiles and their places, then the 512x512 pictures.
fn load_map(disc: &str, sector: u64, count: usize) -> Read<Map> {
    let mut disc = DiscImage::open(disc).map_err(|e| e.to_string())?;
    parse_map(&unpack(disc.read_at(sector * 2048, count * 2048).map_err(|e| e.to_string())?)?)
}

fn parse_map(data: &[u8]) -> Read<Map> {
    let picture = |i: usize| {
        let at = word(data, i * 4) as usize;
        data.get(at..at.saturating_add(MAP_SIDE * MAP_SIDE)).filter(|_| at >= 12).map(|p| p.to_vec()).ok_or_else(|| format!("picture {i} at {at:#x}"))
    };
    Ok(Map { fogged: picture(2)?, explored: picture(3)? })
}

fn level_name(level: i32) -> &'static str {
    match level {
        1 => "Veldin", 2 => "Florana", 3 => "Starship Phoenix", 4 => "Marcadia", 5 => "Daxx", 6 => "Phoenix Under Attack",
        7 => "Annihilation Nation", 8 => "Aquatos", 9 => "Tyhrranosis", 10 => "Zeldrin Starport", 11 => "Obani Gemini",
        12 => "Blackwater City", 13 | 23 => "Holostar Studios", 14 => "Koros", 16 => "Metropolis", 17 => "Crash Site", 18 => "Aridia",
        19 => "Thran Asteroid Belt", 20 => "Final Boss", 21 => "Obani Draco", 22 => "Mylon", 24 => "Insomniac Museum",
        26 => "Metropolis", 27 => "Aquatos Base", 28 => "Aquatos Sewers", 29 => "Tyhrranosis", 30..=36 => "Qwark Vid-Comic", _ => "",
    }
}

/// A 32x32 picture from `shade`, (how much of the pixel is covered, its r, g, b) by its place from the centre.
pub(crate) fn drawn(shade: impl Fn(f32, f32) -> (f32, [f32; 3])) -> Vec<i32> {
    let mut out = vec![32, 32];
    for i in 0..32 * 32 {
        let (a, c) = shade((i % 32) as f32 - 15.5, (i / 32) as f32 - 15.5);
        let b = |v: f32| v.clamp(0.0, 255.0) as u32;
        out.push((b(a * 255.0) << 24 | b(c[0]) << 16 | b(c[1]) << 8 | b(c[2])) as i32);
    }
    out
}

pub(crate) fn star_icon() -> Vec<i32> {
    drawn(|x, y| {
        // A fifth of the star, folded: its edge runs from the point (radius 14.5) to the notch (radius 6).
        let step = std::f32::consts::PI / 5.0;
        let a = (x.atan2(-y).rem_euclid(2.0 * step) - step).abs();
        let (r, a) = ((x * x + y * y).sqrt(), step - a);
        let (px, py) = (r * a.cos(), r * a.sin());
        let (nx, ny) = (6.0 * step.cos(), 6.0 * step.sin());
        let (ex, ey) = (nx - 14.5, ny);
        let inside = (ex * py - ey * (px - 14.5)) / (ex * ex + ey * ey).sqrt();
        ((inside + 0.5).clamp(0.0, 1.0), if inside < 1.5 { [190.0, 130.0, 20.0] } else { [255.0, 214.0, 70.0] })
    })
}

pub(crate) fn planet_icon() -> Vec<i32> {
    drawn(|x, y| {
        let r = (x * x + y * y).sqrt();
        let light = (0.8 - (x + y) / 32.0).clamp(0.3, 1.2);
        let globe = (10.5 - r).clamp(0.0, 1.0);
        // The ring, tilted, passing behind the globe's upper half.
        let (rx, ry) = (x * 0.94 + y * 0.34, (y * 0.94 - x * 0.34) * 3.2);
        let ring = (1.6 - ((rx * rx + ry * ry).sqrt() - 14.0).abs()).clamp(0.0, 1.0) * if ry < 0.0 { 1.0 - globe } else { 1.0 };
        let c = [60.0 * light, 150.0 * light, 220.0 * light];
        if ring > 0.0 { (ring.max(globe), [255.0, 170.0, 50.0]) } else { (globe, c) }
    })
}

#[cfg(test)]
#[path = "uya_tests.rs"]
mod tests;
