//! The quick-select feed, ported from ReRAC's `rc-engine/src/android.rs` (`install_wheel`, `wheel`,
//! `wheel_page`, `wheel_draws`, `argb`) with the same JSON, keys and textures, so ReRAC's WeaponWheel.java
//! reads it unchanged. What differs is where the game state comes from: ReRAC's own `Global` and hero, here
//! the original game's memory in OpenRAC ([`game_state`], [`hero_gate`]), and a selection is written back
//! to that memory as the game's own quick select writes it.

use crate::disc::Level;
use crate::mem::Mem;
use rc_formats::save_game::ChunkTables;
use rc_formats::texture::Texture;
use rc_game::game_state::{GameState, Scope, SessionState};
use rc_game::menus::quick_select::{HeroGate, QuickSelect};
use rc_game::map::{Mask, MapState};
use rc_game::menus::MenuAssets;
use crate::disc::DiscData;
use std::collections::HashMap;
use std::sync::Arc;

/// 0x141408: the hand request (`SessionState::temp_hand`); 0x141345: launch the Drone Device's drones.
const HAND_REQUEST: u32 = 0x141408;
const DRONE_REQUEST: u32 = 0x141345;

/// The persistent state (every global chunk the memory card saves) as ReRAC types it, read from the chunks'
/// own EE addresses (the descriptor table in the boot executable).
pub fn game_state(mem: &Mem, tables: &ChunkTables) -> GameState {
    let mut gs = GameState::zeroed(tables.clone());
    for d in &tables.global {
        let bytes = mem.bytes(d.addr, d.size as usize);
        gs.set_chunk_bytes(Scope::Global, d, &bytes);
    }
    gs
}

/// The hero-block conditions the quick select's open test reads (`HeroGate`'s documented addresses).
pub fn hero_gate(mem: &Mem) -> HeroGate {
    HeroGate {
        early_exit: false,
        swap_state: mem.u8(0x1403fc),
        f594: mem.i32(0x15f594),
        b13fc: mem.u8(0x1413fc),
        b13f7: mem.u8(0x1413f7),
        b13f4: mem.u8(0x1413f4),
        s3f502: mem.i16(0x13f502),
        held_item: mem.i32(0x140408),
    }
}

#[derive(Default)]
pub struct WheelState {
    pub json: String,
    pub icons: HashMap<i32, Arc<Vec<i32>>>,
    pub enabled: bool,
    pub(crate) names: HashMap<i32, String>,
    pub generation: u64,
    tick: u64,
    pub companion: serde_json::Value,
    extra_allowed: Vec<i32>,
    pub(crate) collectibles: rc_game::menus::pause::collectibles::Catalog,
    // The live map (ReRAC's `live_menu` .. `next_picture`).
    live_menu: Option<rc_game::menus::pause::PageMenu>,
    map_state: Option<MapState>,
    map_mask: Option<Mask>,
    map_level: Option<(i32, bool)>,
    picture_keys: HashMap<(u32, u64), i32>,
    pub picture_revision: u64,
    next_picture: i32,
    map_logged: Option<i32>,
    // The pause menu (crate::menu): ReRAC's publish throttle, and the panels' static noise's generator.
    pub publish_at: Option<std::time::Instant>,
    pub menu_rng: rc_game::rng::Rng,
    pub last_menu: String,
}

/// ReRAC's `MapView`: the companion's zoom and, unless it follows Ratchet, its centre (0..1 of the map).
#[derive(Clone, Copy)]
pub struct MapView { pub zoom: f32, pub centre: Option<[f32; 2]> }
impl Default for MapView { fn default() -> Self { MapView { zoom: 1.6, centre: None } } }

/// The level program's map globals (level-01 addresses, as ReRAC's `rc_game::map` names them): the pointer to the
/// live fog mask (0x18467c), the hook table of the markers' mobys (0x179638: global landmark slot -> moby, its x
/// +0x10, y +0x14, angle +0x48) and level 6's alternative-map flag (gp - 0x6e08, gp = 0x166c00).
const FOG_MASK: u32 = 0x18467c;
const HOOKS: u32 = 0x179638;
const LANDMARKS: u32 = 121;
const MAP_ALT: u32 = 0x166c00 - 0x6e08;
/// The hero block: position 0x13f3d0, Euler rotation 0x13f3e0 (yaw .z), movement group 0x1413dc.
const HERO_POS: u32 = 0x13f3d0;
const HERO_YAW: u32 = 0x13f3e8;
const HERO_GROUP: u32 = 0x1413dc;
/// EE memory: 32 MiB.
const RAM: u32 = 0x200_0000;

pub fn argb(tex: &Texture) -> Vec<i32> {
    let mut pixels = vec![tex.width as i32, tex.height as i32];
    pixels.extend(tex.rgba.chunks_exact(4).map(|c| {
        let alpha = (c[3] as u32 * 255 / 128).min(255);
        ((alpha << 24) | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32) as i32
    }));
    pixels
}

fn glyphs(assets: &MenuAssets) -> Vec<[i32; 4]> {
    assets.hud.glyphs[0].iter().map(|g| [g.u as i32, g.v as i32, g.y_off as i32, g.advance as i32]).collect()
}

impl WheelState {
    pub fn install(&mut self, level: &Level) {
        let (qs, assets, menu) = (level.qs.as_ref(), &level.assets, level.menu.as_ref());
        self.icons.clear();
        self.names.clear();
        self.generation += 1;
        self.enabled = false;
        self.collectibles = menu.map(|m| rc_game::menus::pause::collectibles::Catalog::read(m, assets)).unwrap_or_default();
        self.extra_allowed = menu.and_then(|m| m.items.as_ref()).map(|items| items.0.iter().enumerate()
            .filter(|(_, item)| item.slot == 0 && item.icon != 0).map(|(id, _)| id as i32).collect()).unwrap_or_default();
        self.companion = serde_json::json!({"menu":false,"map":[],"panels":[],"prims":[]});
        self.picture_keys.clear();
        self.picture_revision += 1;
        self.icons.retain(|&k, _| k < 20_000);
        self.next_picture = 20_000;
        self.map_mask = None;
        self.map_level = None;
        self.map_state = None;
        self.live_menu = menu.cloned();
        self.json = "{\"enabled\":false,\"slots\":[]}".into();
        let Some(qs) = qs else { return };
        // The companion uses the same decoded HUD textures and bitmap fonts as the game.
        for (frame, tex) in level.frames.iter().enumerate() {
            self.icons.insert(1000 + frame as i32, Arc::new(argb(tex)));
        }
        for (fx, tex) in level.fx.iter().enumerate() {
            if let Some(tex) = tex { self.icons.insert(-1 - fx as i32, Arc::new(argb(tex))); }
        }
        for (id, &icon) in qs.items.icon.iter().enumerate().filter(|(_, icon)| **icon != 0) {
            for gold in [false, true] {
                let key = id as i32 + if gold { 256 } else { 0 };
                let frame = assets.frame(icon, if gold { 4 } else { 0 });
                if let Some(tex) = level.frames.get(frame) {
                    self.icons.insert(key, Arc::new(argb(tex)));
                }
                let names = if gold { &qs.items.gold_name } else { &qs.items.name };
                let msg = assets.msg(names.get(id).copied().unwrap_or(0) as i32);
                self.names.insert(key, String::from_utf8_lossy(msg).chars()
                    .map(|c| if c == '\n' { ' ' } else { c }).filter(|c| !c.is_control()).collect());
            }
        }
        self.json = serde_json::json!({"enabled":false,"generation":self.generation,"pages":[],"glyphs":glyphs(assets)}).to_string();
    }

    pub fn disable(&mut self) {
        if !self.enabled { return; }
        self.enabled = false;
        if let Ok(mut data) = serde_json::from_str::<serde_json::Value>(&self.json) {
            if data["enabled"] == true {
                data["enabled"] = false.into();
                self.json = data.to_string();
            }
        }
    }

    /// ReRAC's `wheel`: every sixth tick (or at once for a request), the pages of the ring as the game would
    /// draw them. `paused`: the game is not in play (OpenRAC's menu, a scene), so nothing is selectable.
    pub fn tick(&mut self, level: &Level, disc: &Arc<DiscData>, mem: &Mem, paused: bool, request: Option<(usize, i32, u64)>, view: MapView, map_visible: bool) {
        let tables = &disc.tables;
        self.tick += 1;
        if self.tick % 6 != 1 && request.is_none() { return; }
        let Some(qs) = level.qs.as_ref() else { return };
        let mut gs = game_state(mem, tables);
        let gate = hero_gate(mem);
        let ids = qs.companion_pages(&gs.global, &self.extra_allowed);
        if let Some((slot, id, generation)) = request {
            let listed = ids.get(slot / 8).and_then(|page| page.get(slot % 8)) == Some(&id);
            if generation == self.generation && !paused && listed {
                select(qs, id, &gate, &mut gs, mem, tables);
            }
        }
        let pages: Vec<_> = ids.into_iter().map(|page| self.wheel_page(qs, &gate, &gs, &level.assets, page, paused)).collect();
        let origin = qs.origin();
        self.enabled = !paused;
        self.json = serde_json::json!({"enabled":self.enabled,"generation":self.generation,"pages":pages,
            "box":[origin.0,origin.1,qs.consts.size.0,qs.consts.size.1],
            "glyphs":glyphs(&level.assets)}).to_string();

        // The home page's progress header (ReRAC's `live_map` publishes it with the map).
        let progress = self.collectibles.progress(level.id, &gs);
        let skills: Vec<_> = progress.skills.iter().map(|(s, done)| serde_json::json!({
            "id":s.id,"name":s.name,"instruction":s.instruction,"complete":done,
        })).collect();
        let assets = &level.assets;
        self.companion["collectibles"] = serde_json::json!({"level":level.id,"goldFound":progress.gold_found,"goldTotal":progress.gold_total,
            "skillFound":progress.skills.iter().filter(|(_, done)| *done).count(),"skillTotal":skills.len(),"skills":skills,
            "boltIcon":1000 + assets.frame(30031,0),"skillIcon":1000 + assets.frame(59802,0),"checkIcon":1000 + assets.frame(59806,1)});
        if !paused { self.live_map(level, disc, mem, &gs, view, map_visible); }
    }

    pub(crate) fn wheel_page(&self, qs: &QuickSelect, gate: &HeroGate, gs: &GameState, assets: &MenuAssets, ids: [i32; 8], paused: bool) -> serde_json::Value {
        let global = &gs.global;
        let mut ring = qs.clone();
        ring.open = true;
        ring.command_page = false;
        ring.fade = qs.consts.steps.clamp(0, 255) as u8;
        ring.text_fade = ring.fade;
        ring.sel = ids.iter().position(|&id| id != 0 && id == gate.held_item).map_or(-1, |i| i as i32);
        // When the wrench is held, keep the first available weapon's name visible in the centre.
        if ring.sel < 0 { ring.sel = ids.iter().position(|&id| id > 0).map_or(-1, |i| i as i32); }
        for (i, e) in ring.entries.iter_mut().enumerate() {
            e.item = ids[i];
            e.icon = qs.items.icon.get(e.item.max(0) as usize).copied().unwrap_or(0) as i32;
        }
        let mut draws = Vec::new();
        // The cursor's pulse (0.75..1 over 30 ticks) at its peak: the companion samples the ring every sixth tick,
        // which turns the game's smooth glow into uneven steps on the second screen.
        const CURSOR_PEAK_TICK: u64 = 22;
        ring.draw(assets, global, CURSOR_PEAK_TICK, 0, &mut draws);
        let primitives = wheel_draws(&draws, assets);
        let slots: Vec<_> = ids.iter().enumerate().map(|(slot, &id)| {
            let i = id.max(0) as usize;
            let gold = global.gold_weapons.get(i).copied().unwrap_or(0) != 0;
            let key = id + if gold { 256 } else { 0 };
            let enabled = qs.can_select_item(id, gate, global) && !paused;
            serde_json::json!({"id": id, "key": key, "name": self.names.get(&key).cloned().unwrap_or_default(),
                "ammo": if qs.items.has_ammo.get(i).copied().unwrap_or(false) { global.ammo.get(i).copied().unwrap_or(0) } else { -1 },
                "enabled": enabled, "selected": gate.held_item == id,
                "x": ring.slot_pos(slot).0, "y": ring.slot_pos(slot).1})
        }).collect();
        serde_json::json!({"slots":slots,"draws":primitives})
    }
}

/// ReRAC's `QuickSelect::select_item` on the state read from memory, then what it changed written back: the
/// hand request (or the drones) and any global chunk it touched (the item's ammo clamp, the quick select's
/// help record). The game's own hand swap does the rest, as it does for the ring.
fn select(qs: &QuickSelect, item: i32, gate: &HeroGate, gs: &mut GameState, mem: &Mem, tables: &ChunkTables) {
    let before: Vec<Vec<u8>> = tables.global.iter().map(|d| gs.chunk_bytes(Scope::Global, d)).collect();
    let mut session = SessionState::default();
    session.temp_hand = mem.i32(HAND_REQUEST);
    session.drone = mem.u8(DRONE_REQUEST) != 0;
    if !qs.select_item(item, gate, &mut gs.global, &mut session) { return; }
    for (d, old) in tables.global.iter().zip(before) {
        let now = gs.chunk_bytes(Scope::Global, d);
        if now != old { mem.write_bytes(d.addr, &now); }
    }
    if session.drone { mem.write_u8(DRONE_REQUEST, 1); } else { mem.write_i32(HAND_REQUEST, session.temp_hand); }
}

/// Original quick-select sprites and glyph quads, in game pixels. Negative sizes mirror the ring's corners.
fn wheel_draws(draws: &[rc_game::menus::MenuDraw], assets: &MenuAssets) -> Vec<serde_json::Value> {
    use rc_game::{hud::Draw, menus::MenuDraw};
    let mut out = Vec::new();
    for draw in draws {
        match draw {
            MenuDraw::Hud(Draw::Sprite {frame,x,y,w,h,alpha,..}) => {
                let (tw,th) = assets.frame_size(*frame);
                out.push(serde_json::json!([1000 + *frame as i32,x,y,w,h,0,0,tw,th,0x7f,0x7f,0x7f,alpha]));
            }
            MenuDraw::Hud(Draw::Text {font,x,y,rgba,text}) => {
                let mut pen = *x;
                let glyphs = &assets.hud.glyphs[*font as usize];
                for &c in text.iter().take_while(|&&c| c != 0) {
                    if (8..16).contains(&c) { continue; }
                    let Some(g) = glyphs.get(c as usize).filter(|g| g.advance != 0) else { continue };
                    let mut glyph = |gx: i32, gy: i32, u: u8, v: u8, w: i32| out.push(serde_json::json!([
                        -1 - font.fx_texture() as i32,gx,gy,w,16,u,v,w,16,
                        rgba & 255,(rgba >> 8) & 255,(rgba >> 16) & 255,rgba >> 24]));
                    if (0x80..0xa8).contains(&c) {
                        let accent = &glyphs[c as usize + 0x40];
                        glyph(pen + accent.advance as i32,*y + accent.y_off as i32,accent.u,accent.v,16);
                    }
                    if c != b' ' { glyph(pen,*y + g.y_off as i32,g.u,g.v,if c < 32 {24} else {16}); }
                    pen += g.advance as i32;
                }
            }
            _ => {}
        }
    }
    out
}

fn f32_at(mem: &Mem, address: u32) -> f32 { f32::from_bits(mem.i32(address) as u32) }

impl WheelState {
    /// ReRAC's `companion_prims`: the menu draws as the companion's primitives, pictures decoded once and kept
    /// as icons from 20000 on.
    pub(crate) fn companion_prims(&mut self, draws: &[rc_game::menus::MenuDraw], assets: &MenuAssets, disc: &DiscData) -> Vec<serde_json::Value> {
        use crate::prims::{Hud2d, Tex};
        use rc_game::menus::ImageSrc;
        // Bounded decoded-image cache. Frames/fonts live in a separate key range.
        if self.picture_keys.len() > 48 {
            self.picture_keys.clear();
            self.icons.retain(|&k, _| k < 20_000);
            self.companion["map"] = serde_json::json!([]);
            self.map_mask = None;
            self.picture_revision += 1;
        }
        let mut resolve = |src: &ImageSrc| {
            let key = src.key();
            if let Some(&id) = self.picture_keys.get(&key) { return Some(id as usize); }
            // Live fog images replace their predecessor instead of keeping a history of explored pixels.
            if key.0 == u32::MAX && key.1 & 0xffff_ffff_0000_0000 == 0x6d61_7000_0000_0000 {
                let old: Vec<_> = self.picture_keys.iter().filter(|(k,_)| k.0 == u32::MAX && k.1 & 0xffff_ffff_0000_0000 == 0x6d61_7000_0000_0000).map(|(&k,&id)| (k,id)).collect();
                for (k,id) in old { self.picture_keys.remove(&k); self.icons.remove(&id); }
            }
            let tex = match src {
                ImageSrc::Pixels { tex, .. } => Some(tex.clone()),
                ImageSrc::Lump { field, index } => disc.lump_picture(*field, *index).map(Arc::new),
            }?;
            let id = self.next_picture;
            self.next_picture += 1;
            self.icons.insert(id, Arc::new(argb(&tex)));
            self.picture_keys.insert(key, id);
            self.picture_revision += 1;
            Some(id as usize)
        };
        let mut hud = Hud2d::default();
        hud.frame_sizes = assets.hud.frame_sizes.clone();
        crate::prims::convert(draws, &mut hud, &mut Default::default(), &mut Default::default(), &assets.hud.glyphs, &mut resolve);
        hud.prims.iter().map(|p| {
            let key = match p.tex { Tex::None => 0, Tex::Frame(n) => 1000 + n as i32, Tex::Fx(n) => -1 - n as i32, Tex::Dyn(n) => n as i32 };
            serde_json::json!([key, p.pos, p.uv, p.rgba, p.scissor, p.repeat, p.uv16])
        }).collect()
    }

    /// The level's map system as the game keeps it: ReRAC's `gameplay::map_setup` at the level entry (the map
    /// file, its zones and tables), then the game's own live fog mask from memory.
    fn map_system(&mut self, level: &Level, disc: &Arc<DiscData>, mem: &Mem, gs: &GameState) -> Option<MapState> {
        let map_o_matic = gs.global.owned.get(rc_game::map::MAP_O_MATIC).is_some_and(|&v| v != 0);
        if self.map_state.as_ref().is_none_or(|m| m.map_o_matic != map_o_matic) {
            let tables = level.map_tables.as_ref()?;
            let file = disc.map_file(rc_game::map::file_index(level.id.max(0) as usize, map_o_matic));
            self.map_state = Some(MapState::enter(tables, level.id, map_o_matic, file, &[]));
        }
        let mut map = self.map_state.clone()?;
        map.alt = mem.i32(MAP_ALT) != 0;
        // The live mask: the game's buffer, when it is one (a mask fogs only the map's own pixels).
        let at = mem.i32(FOG_MASK) as u32;
        let mut stray = usize::MAX;
        if map.file.is_some() && at != 0 && at.checked_add(rc_game::map::MASK_BYTES as u32).is_some_and(|end| end <= RAM) {
            let live = Mask(mem.bytes(at, rc_game::map::MASK_BYTES).into_boxed_slice());
            stray = (0..rc_game::map::SIZE).flat_map(|y| (0..rc_game::map::SIZE).map(move |x| (x, y)))
                .filter(|&(x, y)| live.get(x, y) && map.zone(x, y) == 0).count();
            if stray == 0 { map.mask = live; }
        }
        if self.map_logged != Some(level.id) {
            self.map_logged = Some(level.id);
            crate::log!("level {:02} map: file {} mask at {at:#x} ({} of {} fogged, {stray} outside the map), alt {}",
                level.id, map.file.is_some(), map.mask.fogged_count(), rc_game::map::SIZE * rc_game::map::SIZE, map.alt);
        }
        Some(map)
    }

    /// The current level's marker mobys (ReRAC's `menu.map.hooks`): global landmark slot -> x, y, angle.
    fn hooks(mem: &Mem) -> HashMap<i32, (f32, f32, f32)> {
        (0..LANDMARKS).filter_map(|slot| {
            let moby = mem.i32(HOOKS + 4 * slot) as u32;
            if moby == 0 || moby >= RAM - 0x100 { return None; }
            let (x, y, a) = (f32_at(mem, moby + 0x10), f32_at(mem, moby + 0x14), f32_at(mem, moby + 0x48));
            [x, y, a].iter().all(|v| v.is_finite()).then_some((slot as i32, (x, y, a)))
        }).collect()
    }

    /// ReRAC's `live_map`: a private view of the live map, recomposed when the fog changes (at most twice a
    /// second); the hero and the mission markers follow at 10 Hz.
    pub fn live_map(&mut self, level: &Level, disc: &Arc<DiscData>, mem: &Mem, gs: &GameState, requested: MapView, visible: bool) {
        use rc_game::menus::pause::{map_page, Data};
        let tick = self.tick;
        let Some(mut menu) = self.live_menu.take() else { return; };
        let assets = &level.assets;
        let lvl = level.id;
        // Hidden, the map only keeps the objective current (for the start page), twice a second.
        if !visible && tick % 30 != 0 { self.live_menu = Some(menu); return; }
        let Some(map) = self.map_system(level, disc, mem, gs) else {
            self.live_menu = Some(menu);
            return;
        };
        menu.map.available = map.file.is_some();
        if !menu.map.available {
            self.companion["map"] = serde_json::json!([]);
            self.live_menu = Some(menu);
            return;
        }
        let map_o_matic = map.map_o_matic;
        let changed_level = self.map_level != Some((lvl, map_o_matic));
        let compose = changed_level || self.map_mask.is_none() || (tick % 30 < 6 && self.map_mask.as_ref() != Some(&map.mask));
        menu.dest = lvl;
        menu.map.state = map.clone();
        let d = disc.clone();
        menu.map.loader = map_page::Loader(Some(Arc::new(move |i| d.map_file(i))));
        menu.map.hero = map_page::HeroMark {
            pos: [0, 4, 8].map(|o| f32_at(mem, HERO_POS + o)),
            yaw: f32_at(mem, HERO_YAW),
            group: mem.i32(HERO_GROUP),
        };
        menu.map.mirror = gs.global.cheats_active[rc_game::cheats::slot::MIRROR] != 0;
        // The hooks are keyed by global slot here: every level's range starts at 0.
        menu.saves.landmark_base = vec![0; rc_game::map::LEVELS + 1];
        menu.map.hooks = Self::hooks(mem);
        // The planet being played counts as visited: the game raises its saved `visited` only for the save
        // (`GameState::apply_level_start`), and its missions flagged 4 wait for it.
        let mut gs = gs.clone();
        if let Some(l) = gs.levels.get_mut(lvl.max(0) as usize) { if l.visited == 0 { l.visited = 1; } }
        let gs = &gs;
        map_page::enter(&mut menu, gs);
        let text = |id: i32| String::from_utf8_lossy(assets.msg(id)).chars().filter(|c| !c.is_control()).collect::<String>();
        let objectives: Vec<_> = menu.map.missions.iter().filter(|m| m.status == 1 && m.flags & 2 == 0).take(2).map(|m| text(m.name as i32)).collect();
        self.companion["objectives"] = serde_json::json!(objectives);
        if !visible { self.live_menu = Some(menu); return; }
        if compose {
            menu.map.shown = -2;
            map_page::compose(&mut menu, gs);
            self.map_mask = Some(map.mask.clone());
            self.map_level = Some((lvl, map_o_matic));
        }
        map_page::setup_markers(&mut menu, gs, lvl, true);
        let (u,v) = rc_game::map::world_to_map(&map.transforms, lvl, map.alt, menu.map.hero.pos[0], menu.map.hero.pos[1]);
        let [cu,cv] = requested.centre.unwrap_or([u,v]);
        if let Some(view) = menu.map.state.view.get_mut(lvl.max(0) as usize) {
            view.zoom = requested.zoom;
            view.pan = [((cu * 4096.0) as i32) << 16, ((cv * 4096.0) as i32) << 16];
        }
        let widget = menu.pages.get(&menu.addrs.map).and_then(|p| p.widgets.iter().find(|&&id| menu.widgets.get(&id).is_some_and(|w| matches!(w.data, Data::Map { .. })))).copied();
        let mut draws = Vec::new();
        if let Some(id) = widget {
            menu.widgets.get_mut(&id).unwrap().rect = [0,0,512,256];
            map_page::draw(&mut menu, id, assets, gs, &mut draws);
        }
        map_page::expand_live_view(&mut draws);
        let mut prims = self.companion_prims(&draws, assets, disc);
        for p in &mut prims {
            p[4] = serde_json::json!([0,511,0,383]);
        }
        let title = menu.level_names.get(lvl.max(0) as usize).map_or_else(|| "PLANET MAP".into(), |n| text(n.0 as i32));
        self.companion["map"] = serde_json::json!(prims);
        self.companion["mapLevel"] = lvl.into();
        self.companion["mapTitle"] = title.into();
        self.companion["mapCentre"] = serde_json::json!([cu,cv]);
        self.companion["mapZoom"] = requested.zoom.into();
        self.companion["mapHero"] = serde_json::json!([u,v]);
        self.companion["mapMirror"] = menu.map.mirror.into();
        self.live_menu = Some(menu);
    }
}
