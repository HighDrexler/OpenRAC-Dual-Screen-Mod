//! The game's data, read from the disc OpenRAC imported (`<data>/iso_data/rac1`, crate::image) with ReRAC's
//! own disc reader, in place of ReRAC's extracted data folder (`rc-engine/src/disc_source.rs`). What is built
//! here is what ReRAC's `menu_render.rs` and `hud_render::load` build for a level.

use anyhow::{Context, Result};
use rc_formats::save_game::{ChunkTables, ItemTables};
use rc_formats::texture::Texture;
use rc_formats::{font, hud, level, particle_tex, strings, wad};
use rc_game::hud::HudAssets;
use rc_game::menus::pause::PageMenu;
use rc_game::menus::quick_select::QuickSelect;
use rc_game::menus::{MenuAssets, Overlay};

pub struct DiscData {
    disc: rc_formats::disc::Disc<crate::image::DiscImage>,
    pub boot: Vec<u8>,
    pub tables: ChunkTables,
    /// Level 01's overlay: ReRAC names the menu records by their level-01 addresses (`Overlay::relocated`).
    reference: Vec<u8>,
    /// The global lumps (`global/<name>/NNN`): where each is on the disc.
    globals: Vec<rc_formats::toc::StreamLump>,
}

impl DiscData {
    pub fn open(path: &str) -> Result<DiscData> {
        let image = crate::image::DiscImage::open(path).with_context(|| format!("opening {path}"))?;
        let disc = rc_formats::disc::Disc::new(rc_formats::iso9660::IsoImage::new(image)?).with_context(|| format!("reading {path}"))?;
        let boot = disc.boot_elf().context("boot executable")?;
        let tables = ChunkTables::from_boot_elf(&boot).context("save chunk tables")?;
        let reference = disc.level(1).context("level 01")?.overlay.context("level 01 overlay")?;
        let globals = disc.global_lumps().context("global lumps")?;
        Ok(DiscData { disc, boot, tables, reference, globals })
    }

    fn hud(header: &[u8], banks_on_disc: &[Option<Vec<u8>>; 5]) -> Result<hud::Hud> {
        let h = hud::parse_header(header)?;
        let mut banks: [Vec<u8>; hud::BANKS] = Default::default();
        for (b, bank) in banks.iter_mut().enumerate() {
            if h.bank_size[b] != 0 {
                let bytes = banks_on_disc.get(b).and_then(|x| x.as_deref()).with_context(|| format!("hud bank {b}"))?;
                *bank = if wad::is_wad(bytes) { wad::decompress(bytes)? } else { bytes.to_vec() };
            }
        }
        Ok(hud::parse_hud(header, std::array::from_fn(|b| banks[b].as_slice()))?)
    }

    /// ReRAC's `companion_art::planet`: the blue-and-gold orbital planet symbol (HUD icon 59802, frame 3).
    pub fn planet(&self) -> Result<Texture> {
        let l = self.disc.level(1)?;
        let data = Self::hud(l.hud_header.as_deref().context("hud header")?, &l.hud_banks)?;
        let frame = data.icon_frame(59802, 3);
        anyhow::ensure!(frame != 0, "planet HUD icon unavailable");
        Ok(data.decode_frame_raw(frame)?)
    }

    /// Global lump `index` of the TOC field at `offset` (`disc_source::read(root, "global/<name>/NNN.bin")`),
    /// WAD-decompressed.
    fn global(&self, offset: u32, index: u32) -> Option<Vec<u8>> {
        let at = offset + 8 * index;
        let f = rc_formats::disc::RAC1_GLOBAL_FIELDS.iter().find(|f| (f.offset as u32..f.offset as u32 + 8 * f.count as u32).contains(&at))?;
        let index = (at - f.offset as u32) / 8;
        let name = if f.count == 1 { f.name.to_string() } else { format!("{}/{index:03}", f.name) };
        let lump = self.globals.iter().find(|l| l.name == name)?;
        let raw = self.disc.iso().read_bytes(lump.sector as u64 * 2048, lump.bytes).ok()?;
        Some(if wad::is_wad(&raw) { wad::decompress(&raw).ok()? } else { raw })
    }

    /// ReRAC's `gameplay::map_file`: map file `index` of the field 0x820.
    pub fn map_file(&self, index: usize) -> Option<rc_game::map::MapFile> {
        rc_game::map::MapFile::parse(self.global(rc_game::map::FIELD, index as u32)?)
    }

    /// ReRAC's `hud_images::read_lump_picture`.
    pub fn lump_picture(&self, field: u32, index: u32) -> Option<Texture> {
        rc_formats::pif::Pif::parse(&self.global(field, index)?).and_then(|p| p.decode_raw()).ok()
    }

    pub fn level(&self, id: u32, lang: u32) -> Result<Level> {
        let f = self.disc.level(id).with_context(|| format!("level {id:02}"))?;
        let overlay_bytes = f.overlay.as_deref().context("overlay")?;
        let overlay = Overlay::relocated(overlay_bytes, &self.reference).or_else(|_| Overlay::parse(overlay_bytes))?;
        let items = ItemTables::load(&self.boot, overlay_bytes).context("item tables")?;
        let qs = QuickSelect::load(&overlay, &items);
        let mut menu = PageMenu::load(&overlay);
        let map_tables = rc_game::map::Tables::read(&overlay);
        // menu_render's setup: the map's mission and marker lists from the level-01 overlay, the item definitions
        // for the Gadgets / Weapons grids and the Weapons page's ammo records.
        if let Some(m) = menu.as_mut() {
            if let Ok(ov1) = Overlay::parse(&self.reference) { m.map.tables = rc_game::menus::pause::map_page::MapTables::read(&ov1); }
            let n = rc_formats::save_game::ITEM_COUNT * rc_formats::save_game::ITEM_DEF_SIZE;
            if let Some(raw) = overlay.bytes(items.item_defs_addr, n) { m.items = Some(std::sync::Arc::new(rc_game::inventory::ItemInfos::from_raw(raw))); }
            let u = |r: &rc_formats::save_game::ItemRecord, o: usize| u16::from_le_bytes([r.0[o], r.0[o + 1]]);
            m.ammo_records = items.records.iter().map(|r| (u(r, 8), u(r, 0xe))).collect();
            m.lang = lang;
        }
        // The program's sections (where each is loaded, and how long), to read it back from memory.
        let sections = rc_formats::font::parse_overlay_sections(overlay_bytes)?
            .into_iter().map(|s| (s.dest, s.entry, s.data.len())).collect();
        let live_overlay = overlay.clone();

        // hud_render::load
        let hud = Self::hud(f.hud_header.as_deref().context("hud header")?, &f.hud_banks)?;
        let frames = (0..hud.frames.len()).map(|i| hud.decode_frame_raw(i)).collect::<rc_formats::buf::Result<Vec<_>>>()?;
        let (glyphs, _) = font::parse_glyph_tables(overlay_bytes).context("glyph tables")?;
        let core_index = f.core_index.as_deref().context("core index")?;
        let core_data = wad::decompress(f.core_data.as_deref().context("core data")?)?;
        let core = level::parse_level_core(core_index, core_data.len())?;
        let fx_entries = particle_tex::parse_particle_textures(&core, core_index, &core_data).context("fx textures")?.fx_entries;
        let fx_bank = core.blocks.iter().find(|b| b.name == "fx_bank").map(|b| &core_data[b.offset..b.offset + b.size]).unwrap_or(&[]);
        let fx = fx_entries
            .iter()
            .map(|e| {
                if !e.present() { return Ok(None); }
                let px = fx_bank.get(e.texture as usize..).context("fx pixels")?;
                let clut = fx_bank.get(e.palette as usize..).context("fx palette")?;
                Ok(Some(hud::decode_indexed8_raw(px, e.width as u32, e.height as u32, clut)?))
            })
            .collect::<Result<Vec<_>>>()?;
        let gameplay = wad::decompress(f.gameplay_ntsc.as_deref().context("gameplay")?)?;
        let messages = strings::parse_strings(&gameplay, lang).context("level text")?;
        let assets = MenuAssets::new(HudAssets::new(&hud, glyphs, messages), overlay);
        Ok(Level { id: id as i32, qs, menu, map_tables, overlay: live_overlay, sections, assets, frames, fx })
    }
}

/// One level's companion data: ReRAC's `install_wheel` inputs.
pub struct Level {
    pub id: i32,
    pub qs: Option<QuickSelect>,
    pub menu: Option<PageMenu>,
    /// The map's tables from the overlay (ReRAC's `gameplay::map_setup`).
    pub map_tables: Option<rc_game::map::Tables>,
    /// The level's program with its level-01 address maps, and its sections (load address, entry, length).
    pub overlay: Overlay,
    pub sections: Vec<(u32, u32, usize)>,
    pub assets: MenuAssets,
    pub frames: Vec<Texture>,
    pub fx: Vec<Option<Texture>>,
}

#[cfg(test)]
mod tests {
    /// With the first game's disc (NTSC-U, a set-up's folder or an image) in DS_RAC1_DISC: a level's data is read.
    #[test]
    fn reads_the_first_game() {
        let Ok(disc) = std::env::var("DS_RAC1_DISC") else { eprintln!("skipped: no DS_RAC1_DISC"); return };
        let disc = super::DiscData::open(&disc).unwrap();
        assert!(!disc.planet().unwrap().rgba.is_empty());
        disc.level(2, 0).unwrap();
        assert!((0..20).any(|i| disc.map_file(i).is_some()));
    }
}
