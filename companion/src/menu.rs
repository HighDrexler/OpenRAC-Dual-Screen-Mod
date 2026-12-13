//! The pause menu on the companion: ReRAC's `publish_menu` (rc-engine/src/android.rs) and its touch path
//! (menu_render.rs: `take_menu_touch` → `PageMenu::touch_list` → Cross).
//!
//! ReRAC runs the page menu itself. Here the game runs it, so the companion's `PageMenu` is rebuilt from the
//! game's memory each time it is published: ReRAC's own loader reads the level program as it is loaded now
//! (`Overlay::with_sections`), so the pages' focus, the lists' cursors and scroll, the labels and every widget's
//! rect are the game's, and the menu's globals (0x1ba170..) are read beside it. ReRAC's draw then makes the
//! same draws its companion receives. A touch runs ReRAC's `touch_list` on that copy; the focus and cursor it
//! picks are written back into the game's records, and Cross is pressed, as ReRAC does.

use crate::disc::Level;
use crate::mem::Mem;
use crate::wheel::WheelState;
use rc_formats::font::OverlaySection;
use rc_game::game_state::GameState;
use rc_game::menus::pause::{Data, MenuEnv, PageMenu};
use rc_game::menus::Overlay;
use std::time::Instant;

/// The page menu's globals (level-01 addresses; `PageMenu`'s field docs).
const KIND: u32 = 0x1ba170;
const CURRENT: u32 = 0x1ba174;
const TARGET: u32 = 0x1ba178;
const POST: u32 = 0x1ba17c;
const TRANS: u32 = 0x1ba184;
const EQUIP: u32 = 0x1ba1a0;
const PREV: u32 = 0x1ba240;
const GOODIES: u32 = 0x1ba248;
const TICKS: u32 = 0x1ba280;
const DEST: u32 = 0x184894;
const VSYNC: u32 = 0x15f3f8;
const HERO_MODE: u32 = 0x1413f4;
/// The saved quick select ring: eight item ids (`Global::quick_select`).
const QUICK_SELECT: u32 = 0x141ea0;

/// This level's address of a menu global: its own mapping, else the menu block's (they move together).
fn global(ov: &Overlay, a: u32) -> u32 {
    if ov.maps(a) { ov.at(a) } else { ov.at(KIND).wrapping_add(a - KIND) }
}

/// OpenRAC's own region (runtime guest.h `GUEST_PORT`): the game's statics as the port placed them. Some menu
/// records point there (the Options list's entries, its descriptions' table and picture), where ReRAC's reader,
/// which knows the level program only, finds nothing.
const PORT: std::ops::Range<u32> = 0xe000_0000..0xe080_0000;
/// How much of the port region is read at each such pointer: a list's 64 entries of 12 bytes, a label's table.
const PORT_READ: u32 = 0x400;

/// The level's program as it is in memory now, with the level's address maps, plus the blocks of OpenRAC's
/// region at `port` (block starts).
fn live_overlay(level: &Level, mem: &Mem, port: &[u32]) -> Overlay {
    let mut sections: Vec<_> = level.sections.iter()
        .map(|&(dest, entry, len)| OverlaySection { dest, kind: 1, entry, data: mem.bytes(dest, len) })
        .collect();
    for &a in port {
        let len = (PORT.end - a).min(PORT_READ * 2) as usize;
        sections.push(OverlaySection { dest: a, kind: 1, entry: 0, data: mem.bytes(a, len) });
    }
    level.overlay.with_sections(sections)
}

/// The blocks of OpenRAC's region the menu's widget records point at (each pointer's block and the next, so a
/// table that crosses a block boundary is whole).
fn port_blocks(m: &PageMenu) -> Vec<u32> {
    let mut blocks: Vec<u32> = m.widgets.values().flat_map(|w| w.raw).filter(|v| PORT.contains(v))
        .map(|v| v & !(PORT_READ - 1)).collect();
    blocks.sort_unstable();
    blocks.dedup();
    blocks
}

extern "C" {
    /// mod.cpp: the game's msg_string (a guest address, 0 for none).
    fn ds_msg_string(id: i32) -> i32;
}

/// Asks the game for the text of list labels the disc does not have (OpenRAC's own rows, such as Video) and keeps
/// it where ReRAC's `MenuAssets::msg` finds it.
fn live_text(m: &PageMenu, level: &Level, mem: &Mem) {
    let messages = level.assets.messages();
    for w in m.widgets.values() {
        let Data::List(list) = &w.data else { continue };
        for item in &list.items {
            let id = item.label as i32;
            if id == 0 || messages.iter().any(|x| x.id == id) || rc_game::menus::pause::port::text::has_live(id) { continue; }
            let at = unsafe { ds_msg_string(id) } as u32;
            if at == 0 { continue; }
            let raw = mem.bytes(at, 128);
            let text: Vec<u8> = raw.iter().take_while(|&&b| b != 0).copied().collect();
            crate::log!("text {id}: {:?} (from the game)", String::from_utf8_lossy(&text));
            rc_game::menus::pause::port::text::set_live(id, text);
        }
    }
}

/// ReRAC's `PageMenu` holding the game's menu state now. None when the menu is not up (or not readable).
pub fn live_menu(level: &Level, mem: &Mem) -> Option<PageMenu> {
    let template = level.menu.as_ref()?;
    let ov = live_overlay(level, mem, &[]);
    let mut m = PageMenu::load(&ov)?;
    let port = port_blocks(&m);
    let ov = if port.is_empty() { ov } else { live_overlay(level, mem, &port) };
    if !port.is_empty() { m = PageMenu::load(&ov)?; }
    live_text(&m, level, mem);
    let g = |a: u32| mem.i32(global(&ov, a));
    m.kind = g(KIND);
    m.current = g(CURRENT) as u32;
    m.target = g(TARGET) as u32;
    m.post = g(POST);
    m.trans = g(TRANS);
    m.ticks = g(TICKS);
    m.prev = g(PREV) as u32;
    m.goodies = g(GOODIES) != 0;
    m.dest = mem.i32(global(&ov, DEST));
    m.equip = std::array::from_fn(|i| mem.i32(global(&ov, EQUIP) + 4 * i as u32));
    if !m.pages.contains_key(&m.current) { return None; }
    m.active = true;
    // What ReRAC's menu setup adds to the loaded menu (disc.rs).
    m.map.tables = template.map.tables.clone();
    m.items = template.items.clone();
    m.ammo_records = template.ammo_records.clone();
    m.lang = template.lang;
    Some(m)
}

/// The record field a touched widget's cursor lives in (`read_widget`'s raw words from +0x30): lists and the
/// sound rows +0x40 (raw[4]), toggles and the camera rows +0x38 (raw[2]).
fn cursor_field(data: &Data) -> Option<(u32, i32)> {
    match data {
        Data::List(l) => Some((0x40, l.cursor)),
        Data::Sound { cursor } => Some((0x40, *cursor)),
        Data::Toggle(t) => Some((0x38, t.cursor)),
        Data::Camera(c) => Some((0x38, c.cursor)),
        _ => None,
    }
}

impl WheelState {
    /// ReRAC's touch path: the touched row picked by `touch_list` on the game's menu, written back (the page's
    /// focus +0x40, the widget's cursor), and Cross pressed. Returns whether Cross should be pressed.
    ///
    /// The focus change goes through the page's `pending` (+0x80), as a list's Up/Down asks for it, so the game's
    /// own leave/enter callbacks and highlight run; the caller presses Cross once the game has taken it.
    pub fn menu_touch(&mut self, level: &Level, mem: &Mem, page: u32, x: f32, y: f32) -> bool {
        let Some(mut m) = live_menu(level, mem) else { crate::log!("menu touch: no menu"); return false };
        let before = m.pages.get(&m.current).map_or(0, |p| p.focus);
        if m.current != page || !m.touch_list(x, y) {
            crate::log!("menu touch ({x:.0}, {y:.0}) on page {page:#x} (menu on {:#x}): nothing there", m.current);
            return false;
        }
        let Some(p) = m.pages.get(&m.current) else { return false };
        let focus = p.focus;
        let Some(w) = m.widgets.get(&focus) else { return false };
        let Some((field, cursor)) = cursor_field(&w.data) else { crate::log!("menu touch: widget {focus:#x} has no cursor"); return false };
        mem.write_i32(w.addr + field, cursor);
        if focus != before { mem.write_i32(p.addr + 0x80, focus as i32); }
        true
    }

    /// The reworked pause Quick Select page (the page holding the game's slot ring): the companion's own ring
    /// with the eight saved slots, and the weapons and gadgets the game's two grids offer that are owned. Null on
    /// any other page.
    fn quick_select_page(&self, menu: &PageMenu, level: &Level, gs: &GameState, mem: &Mem) -> serde_json::Value {
        let null = serde_json::Value::Null;
        if menu.trans != 0 || menu.target != 0 { return null; }
        let Some(page) = menu.pages.get(&menu.current) else { return null };
        let widgets: Vec<_> = page.widgets.iter().filter_map(|a| menu.widgets.get(a)).collect();
        if !widgets.iter().any(|w| matches!(w.data, Data::Slots { .. })) { return null; }
        let Some(qs) = level.qs.as_ref() else { return null };
        let global = &gs.global;
        let mut items = Vec::new();
        for w in &widgets {
            let Data::Grid(grid) = &w.data else { continue };
            for cell in &grid.cells {
                let id = cell.item as i32;
                if cell.kind != 0 || id <= 0 || items.contains(&id) { continue; }
                if global.owned.get(id as usize).is_some_and(|&o| o != 0) && qs.items.icon.get(id as usize).copied().unwrap_or(0) != 0 { items.push(id); }
            }
        }
        let gate = crate::wheel::hero_gate(mem);
        let ring = self.wheel_page(qs, &gate, gs, &level.assets, global.quick_select, true);
        let weapons: Vec<_> = items.iter().map(|&id| {
            let gold = global.gold_weapons.get(id as usize).copied().unwrap_or(0) != 0;
            let key = id + if gold { 256 } else { 0 };
            serde_json::json!({"id": id, "key": key, "name": self.names.get(&key).cloned().unwrap_or_default(),
                "slot": global.quick_select.iter().position(|&q| q == id).map_or(-1, |s| s as i32)})
        }).collect();
        let origin = qs.origin();
        serde_json::json!({"ring": ring, "weapons": weapons, "box": [origin.0, origin.1, qs.consts.size.0, qs.consts.size.1]})
    }

    /// Puts `item` in quick select slot `slot` (0x141ea0), as the game's page does: an item already on the ring
    /// trades places with the one there. Only an owned item the page offers, while that page is up.
    pub fn assign_quick_select(&mut self, level: &Level, mem: &Mem, gs: &GameState, slot: usize, item: i32) -> bool {
        let Some(menu) = live_menu(level, mem) else { return false };
        let page = self.quick_select_page(&menu, level, gs, mem);
        let offered = page["weapons"].as_array().is_some_and(|w| w.iter().any(|w| w["id"] == item));
        if slot >= 8 || !offered { return false; }
        let mut q = gs.global.quick_select;
        if let Some(from) = q.iter().position(|&id| id == item) { q[from] = q[slot]; }
        q[slot] = item;
        for (i, &id) in q.iter().enumerate() { mem.write_i32(QUICK_SELECT + 4 * i as u32, id); }
        true
    }

    /// The reworked start page (the menu's root): its rows in screen order with their text and focus, and a status
    /// column (planet, bolts, this planet's gold bolts and skill points, the current objective). Null elsewhere.
    fn start_page(&self, menu: &PageMenu, level: &Level, gs: &GameState) -> serde_json::Value {
        if menu.current != menu.addrs.root || menu.trans != 0 || menu.target != 0 { return serde_json::Value::Null; }
        let Some(page) = menu.pages.get(&menu.current) else { return serde_json::Value::Null };
        let a = &level.assets;
        let text = |id: i32| String::from_utf8_lossy(a.msg(id)).chars().map(|c| if c == '\n' { ' ' } else { c }).filter(|c| !c.is_control()).collect::<String>();
        let mut rows: Vec<_> = page.widgets.iter().enumerate().filter_map(|(i, &addr)| {
            let w = menu.widgets.get(&addr)?;
            if w.dflags & 4 != 0 || w.draw == 0 || (i == 6 && !menu.goodies) || w.rect[2] <= 8 || w.rect[3] <= 8 { return None; }
            let Data::List(list) = &w.data else { return None };
            let item = list.items.first().filter(|_| list.items.len() == 1)?;
            Some((w.rect, item.label, addr))
        }).collect();
        rows.sort_by_key(|(r, _, _)| (r[1], r[0]));
        let rows: Vec<_> = rows.into_iter().map(|(r, label, addr)| serde_json::json!({
            "label": text(label as i32), "focus": page.focus == addr,
            "touch": [r[0] + r[2] / 2, r[1] + r[3] / 2],
        })).collect();
        let id = level.id.max(0) as usize;
        let names = menu.level_names.get(id).copied().unwrap_or((0, 0));
        let progress = self.collectibles.progress(level.id, gs);
        serde_json::json!({
            "rows": rows,
            "planet": text(names.1 as i32), "location": text(names.0 as i32),
            "bolts": gs.global.bolts,
            "goldFound": progress.gold_found, "goldTotal": progress.gold_total,
            "skillFound": progress.skills.iter().filter(|(_, d)| *d).count(), "skillTotal": progress.skills.len(),
            "objective": self.companion["objectives"].get(0).cloned().unwrap_or(serde_json::Value::Null),
            "boltIcon": 1000 + a.frame(30031, 0), "skillIcon": 1000 + a.frame(59802, 0),
        })
    }

    /// ReRAC's `publish_menu`: the menu's controls for the companion (the whole menu when it has none), at most
    /// every 50 ms.
    pub fn publish_menu(&mut self, active: bool, level: Option<&Level>, mem: &Mem, gs: Option<&GameState>, disc: &crate::disc::DiscData) -> bool {
        let menu = match (active, level) { (true, Some(l)) => live_menu(l, mem), _ => None };
        let active = menu.is_some();
        if !active { self.companion["start"] = serde_json::Value::Null; self.companion["quickSelect"] = serde_json::Value::Null; }
        let changed = self.companion["menu"] != active;
        self.companion["menu"] = active.into();
        self.companion["mode"] = if active { 3 } else { 0 }.into();
        let (Some(mut menu), Some(level), Some(gs)) = (menu, level, gs) else { return false };
        if !changed && self.publish_at.is_some_and(|t| t.elapsed().as_millis() < 50) { return true; }
        let started = Instant::now();
        self.publish_at = Some(started);
        let env = MenuEnv { vsync: mem.i32(VSYNC) as u32, b13f4: mem.u8(HERO_MODE), pal: false };
        let mut draws = Vec::new();
        menu.draw(&level.assets, gs, &env, &mut self.menu_rng, &mut draws);
        // Panels are re-laid out by the companion. Preserve their source bounds for exact hit testing.
        let mut panels: Vec<_> = draws.iter().filter_map(|d| match d {
            rc_game::menus::MenuDraw::PanelBegin { x,y,w,h,.. }
                if *w > 8 && *h > 8 && *x < 512 && *y < 416 && *x + *w > 0 && *y + *h > 0 => Some([*x,*y,*w,*h]),
            _ => None,
        }).collect();
        let controls = menu.companion_controls();
        let focused = !controls.is_empty();
        let lower;
        let draws = if focused {
            lower = rc_game::menus::pause::companion::split_panels(&draws, &controls).0;
            panels = controls;
            &lower
        } else { &draws };
        let prims = self.companion_prims(draws, &level.assets, disc);
        self.companion["focusedPanels"] = focused.into();
        self.companion["panels"] = serde_json::json!(panels);
        self.companion["prims"] = serde_json::json!(prims);
        self.companion["page"] = menu.current.into();
        self.companion["continuousArrows"] = menu.pages.get(&menu.current).and_then(|p| menu.widgets.get(&p.focus))
            .is_some_and(|w| matches!(w.data, Data::Sound { .. })).into();
        self.companion["transition"] = (menu.trans != 0 || menu.target != 0).into();
        self.companion["start"] = self.start_page(&menu, level, gs);
        self.companion["quickSelect"] = self.quick_select_page(&menu, level, gs, mem);
        let summary = format!("menu page {:#x} kind {} trans {} target {:#x}: {} panels{}, {} prims", menu.current, menu.kind, menu.trans,
            menu.target, panels.len(), if focused { " (controls)" } else { "" }, prims.len());
        if summary != self.last_menu {
            self.last_menu = summary;
        }
        true
    }
}
