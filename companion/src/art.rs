//! Up Your Arsenal's and Deadlocked's own font and menu shapes, read from the disc, for the companion to draw with.
//!
//! * The fonts are in the disc's boot program: its file's packed block (at 0x7080) unpacks to the program's sections.
//!   A font is a table of glyphs and a bank of paletted pictures.
//! * Up Your Arsenal's menus are flat models in one archive ("BE_HW3D"), some with two or more poses between which their
//!   corners slide apart.
//! * Deadlocked's menus are layouts in one file ("HBN_BEG"): pages of text, pictures and flat models.
//!
//! The companion's canvas takes the font's picture as texture -2, and the rest as one list of numbers, texture -3:
//! five colours; the glyphs, seven numbers each (u, v, w, h, then lead, top and advance in quarters of a pixel); the
//! shapes: their id, their box, their layers (colour, 0 triangles or 1 lines, points, indices). Lengths are in 1/16.

use crate::image::DiscImage;
use crate::uya::{argb, unpack, Read};
use std::collections::HashMap;
use std::sync::Arc;

pub const FONT_KEY: i32 = -2;
pub const ART_KEY: i32 = -3;

/// The shapes the companion knows.
const PANEL: i32 = 1;
const ROW: i32 = 2;
const ROW_ON: i32 = 3;
const HEADER: i32 = 4;
const RING: i32 = 5;
const CELL: i32 = 6;
const CORNER_TOP: i32 = 7;
const CORNER_BOTTOM: i32 = 8;
const FRAME: i32 = 9;

/// A font's glyphs and its pictures in the boot program's memory: Up Your Arsenal's (both discs), Deadlocked's NTSC-U
/// and PAL.
const UYA_FONT: [(usize, usize); 1] = [(0x143E40, 0x144440)];
const DL_FONT: [(usize, usize); 2] = [(0x17C740, 0x17CF80), (0x17C780, 0x17CFC0)];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layer { colour: i32, lines: bool, points: Vec<(f32, f32)>, indices: Vec<u8> }

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Glyph { u: i32, v: i32, w: i32, h: i32, lead: i32, top: i32, advance: i32 }

pub(crate) struct Font { pub(crate) glyphs: Vec<Glyph>, pub(crate) sheet: Vec<i32> }

/// The two textures' contents.
pub struct Art { font: Arc<Vec<i32>>, shapes: Arc<Vec<i32>> }

impl Art {
    pub fn insert(&self, icons: &mut HashMap<i32, Arc<Vec<i32>>>) {
        icons.insert(FONT_KEY, self.font.clone());
        icons.insert(ART_KEY, self.shapes.clone());
    }

    fn new(font: Font, colours: [i32; 5], shapes: Vec<(i32, Vec<Layer>)>) -> Art {
        let fixed = |v: f32| (v * 16.0).round() as i32;
        let mut out = colours.to_vec();
        out.push(font.glyphs.len() as i32);
        for g in &font.glyphs { out.extend([g.u, g.v, g.w, g.h, g.lead, g.top, g.advance]); }
        out.push(shapes.len() as i32);
        for (id, layers) in shapes {
            let points = || layers.iter().flat_map(|l| &l.points);
            let ends = |pick: fn(&(f32, f32)) -> f32| points().map(pick).fold((f32::MAX, f32::MIN), |b, v| (b.0.min(v), b.1.max(v)));
            let (x, y) = (ends(|p| p.0), ends(|p| p.1));
            out.extend([id, fixed(x.0), fixed(y.0), fixed(x.1), fixed(y.1), layers.len() as i32]);
            for l in &layers {
                out.extend([l.colour, l.lines as i32, l.points.len() as i32]);
                for p in &l.points { out.extend([fixed(p.0), fixed(p.1)]); }
                out.push(l.indices.len() as i32);
                out.extend(l.indices.iter().map(|&i| i as i32));
            }
        }
        Art { font: Arc::new(font.sheet), shapes: Arc::new(out) }
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> { Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?)) }
fn u32_at(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?)) }
fn i16_at(b: &[u8], at: usize) -> Option<f32> { u16_at(b, at).map(|v| v as i16 as f32) }
fn f32_at(b: &[u8], at: usize) -> Option<f32> { u32_at(b, at).map(f32::from_bits).filter(|v| v.is_finite()) }

/// The game's colour, 0xAABBGGRR with 0x80 as opaque, as 0xAARRGGBB.
fn colour(abgr: u32) -> i32 { argb(&abgr.to_le_bytes()) }

fn read(disc: &mut DiscImage, at: u64, len: usize) -> Read<Vec<u8>> { disc.read_at(at, len).map_err(|e| e.to_string()) }

/// The boot program: the root folder's file named like one (SCUS_974.65).
fn boot_program(disc: &mut DiscImage) -> Read<Vec<u8>> {
    let volume = read(disc, 16 * 2048, 2048)?;
    let (at, len) = (u32_at(&volume, 158), u32_at(&volume, 166));
    let (Some(at), Some(len @ 1..=0x1_0000)) = (at, len) else { return Err("no root folder".into()) };
    let folder = read(disc, at as u64 * 2048, len as usize)?;
    let mut i = 0;
    while i + 34 <= folder.len() {
        let size = folder[i] as usize;
        if size == 0 { i = (i / 2048 + 1) * 2048; continue; }
        let name = folder.get(i + 33..i + 33 + folder[i + 32] as usize).unwrap_or(&[]);
        if name.len() >= 11 && matches!(&name[..4], b"SCUS" | b"SCES") && name[4] == b'_' && name[8] == b'.' {
            let (Some(at), Some(len @ 0x7080..=0x100_0000)) = (u32_at(&folder, i + 2), u32_at(&folder, i + 10)) else { break };
            return read(disc, at as u64 * 2048, len as usize);
        }
        i += size;
    }
    Err("no boot program".into())
}

/// The boot program's memory: 16-byte headers (address, size, type, entry) with their bytes, all with the first's entry.
fn boot_memory(program: &[u8]) -> Read<Vec<u8>> {
    let data = unpack(program.get(0x7080..).ok_or("a short boot program")?.to_vec())?;
    let mut memory = vec![0u8; 0x20_0000];
    let entry = u32_at(&data, 12);
    let mut at = 0;
    while let (Some(to), Some(size), e @ Some(_)) = (u32_at(&data, at), u32_at(&data, at + 4), u32_at(&data, at + 12)) {
        let (to, size) = (to as usize, size as usize);
        let Some(bytes) = data.get(at + 16..(at + 16).saturating_add(size)).filter(|_| e == entry) else { break };
        // Only what is below the end: the fonts are.
        if let Some(room) = memory.len().checked_sub(to) { let n = size.min(room); memory[to..to + n].copy_from_slice(&bytes[..n]); }
        at += 16 + size;
    }
    Ok(memory)
}

/// The font whose glyphs are at `table` and pictures at `bank`: every glyph drawn with its own palette on a new sheet.
/// `swizzled`: the 4-bit pictures are laid out as the GS keeps them (Deadlocked's).
fn font(memory: &[u8], table: usize, bank: usize, swizzled: bool) -> Option<Font> {
    const WIDE: usize = 512;
    let count = u32_at(memory, table).filter(|n| (0x60..=0x200).contains(n))? as usize;
    let (palettes, images) = (*memory.get(bank)? as usize, *memory.get(bank + 1)? as usize);
    if !(1..=16).contains(&palettes) || !(1..=16).contains(&images) { return None; }
    let mut pictures = Vec::new();
    for i in 0..images {
        let size = |o: usize| u16_at(memory, bank + 0x50 + i * 4 + o).filter(|v| (3..=10).contains(v)).map(|v| 1usize << v);
        let (w, h) = (size(0)?, size(2)?);
        let at = bank.checked_add(u32_at(memory, bank + 0xD0 + i * 4)? as usize)?;
        let four = memory[bank + 0x40 + i] == 0x14;
        let raw = memory.get(at..at.checked_add(if four { w * h / 2 } else { w * h })?)?;
        let pixels = match (four, swizzled) {
            (true, true) => crate::dl::unswizzle4(raw, w, h),
            (true, false) => raw.iter().flat_map(|b| [b & 15, b >> 4]).collect(),
            _ => raw.to_vec(),
        };
        pictures.push((w, h, four, pixels));
    }
    let mut glyphs = vec![Glyph::default(); count];
    let mut sheet = Vec::new();
    let (mut x, mut y, mut tall) = (0, 0, 0);
    for (i, g) in glyphs.iter_mut().enumerate() {
        let (place, size) = (u32_at(memory, table + 4 + i * 8)?, u32_at(memory, table + 8 + i * 8)?);
        let (w, h) = ((size >> 23 & 63) as usize, (size >> 17 & 63) as usize);
        // Quarters of a pixel.
        g.advance = ((size >> 29) + 2 & 0xFC) as i32 + w as i32 * 4;
        g.lead = ((place >> 25) + 2 & 0xFC) as i32;
        g.top = (size >> 9) as u8 as i8 as i32;
        let page = (place & 15) as usize;
        let (image, palette) = (memory[bank + 0x10 + page * 2] as usize, memory[bank + 0x11 + page * 2] as usize);
        let Some((iw, ih, four, pixels)) = pictures.get(image).filter(|_| palette < palettes && w > 0 && h > 0) else { continue };
        let (u, v) = ((place >> 16 & 0x1FF) as usize, (size & 0x1FF) as usize);
        let colours = bank.checked_add(u32_at(memory, bank + 0x90 + palette * 4)? as usize)?;
        if x + w > WIDE { (x, y, tall) = (0, y + tall + 1, 0); }
        sheet.resize(sheet.len().max((y + h) * WIDE), 0);
        for (dy, dx) in (0..h).flat_map(|dy| (0..w).map(move |dx| (dy, dx))).filter(|&(dy, dx)| u + dx < *iw && v + dy < *ih) {
            let index = pixels[(v + dy) * iw + u + dx] as usize;
            let at = colours + if *four { index } else { rc_formats::texture::clut_index(index as u32) as usize } * 4;
            sheet[(y + dy) * WIDE + x + dx] = argb(memory.get(at..at + 4)?);
        }
        (g.u, g.v, g.w, g.h) = (x as i32, y as i32, w as i32, h as i32);
        (x, tall) = (x + w + 1, tall.max(h));
    }
    // The letters have to be there and to have ink.
    let inked = |c: u8| glyphs.get(c as usize).map_or(false, |g| g.w > 0 && (0..g.h * g.w).any(|i| (sheet[((g.v + i / g.w) * WIDE as i32 + g.u + i % g.w) as usize] as u32) >> 24 > 0x40));
    if !(b'A'..=b'Z').chain(b'0'..=b'9').all(inked) { return None; }
    let mut picture = vec![WIDE as i32, (sheet.len() / WIDE) as i32];
    picture.extend(sheet);
    Some(Font { glyphs, sheet: picture })
}

fn disc_font(disc: &mut DiscImage, places: &[(usize, usize)], swizzled: bool) -> Read<Font> {
    let memory = boot_memory(&boot_program(disc)?)?;
    places.iter().find_map(|&(table, bank)| font(&memory, table, bank, swizzled)).ok_or_else(|| "no font in the boot program".into())
}

/// A triangle's points, or a line's: all triangles turn the same way, so that together they fill without holes.
fn triangle(points: &[(f32, f32)], t: [u8; 3], out: &mut Vec<u8>) {
    let [a, b, c] = t.map(|i| points[i as usize]);
    let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if area != 0.0 { out.extend(if area > 0.0 { t } else { [t[0], t[2], t[1]] }); }
}

/// Up Your Arsenal's model `id` in its pose `pose`, in game pixels.
fn model(archive: &[u8], id: u32, pose: usize, abgr: u32) -> Option<Layer> {
    let count = u32_at(archive, 0x18)? as usize;
    let at = (0..count.min(0x1000)).map(|i| 0x1C + i * 8).find(|&e| u32_at(archive, e) == Some(id)).and_then(|e| u32_at(archive, e + 4))? as usize;
    let half = |o: usize| u16_at(archive, at + o).map(|v| v as usize);
    let word = |o: usize| u32_at(archive, at + o).map(|v| v as usize);
    let (vertices, quads, bones, textures, poses, pose_bytes) = (half(0)?, half(2)?, half(4)?, half(6)?, half(8)?, half(10)?);
    let (scale, vertices_at, quads_at, poses_at, packed) = (f32_at(archive, at + 12)?, word(0x10)?, word(0x14)?, word(0x20)?, word(0x24)? != 0);
    if vertices > 256 || bones > 64 { return None; }
    // A bone's place and size, its parent's before it. No menu piece used here turns one.
    let mut placed = vec![(0.0, 0.0, 1.0, 1.0); bones.max(1)];
    if poses > 0 {
        for b in 0..bones {
            let k = |i: usize| i16_at(archive, at + poses_at + pose.min(poses - 1) * pose_bytes + b * 24 + i * 2);
            let own = (k(8)?, k(10)?, k(4)? / 4096.0, k(6)? / 4096.0);
            let parent = k(11)?;
            placed[b] = if parent >= 0.0 { let p = *placed.get(parent as usize)?; (p.0 + own.0 * p.2, p.1 + own.1 * p.3, p.2 * own.2, p.3 * own.3) } else { own };
        }
    }
    let mut points = Vec::new();
    for i in 0..vertices {
        let (x, z, bone) = if packed {
            let w = u32_at(archive, at + vertices_at + i * 4)?;
            (((w << 2) as u16 as i16) as f32, ((w >> 12) as u16 as i16) as f32, (w >> 28) as usize)
        } else {
            let v = at + vertices_at + i * 16;
            (i16_at(archive, v)?, i16_at(archive, v + 4)?, u16_at(archive, v + 6)? as usize)
        };
        let b = placed.get(bone).copied().unwrap_or(placed[0]);
        // The archive's units are a tenth of the screen's pixels.
        points.push(((b.0 + x * b.2) * scale / 10.0, -(b.1 + z * b.3) * scale / 10.0));
    }
    let mut indices = Vec::new();
    let (mut q, mut left) = (at + quads_at + if textures > 0 { 0 } else { 4 }, quads);
    while left > 0 {
        let c: [u8; 4] = archive.get(q..q + 4)?.try_into().ok()?;
        q += 4;
        if textures > 0 && c[1..] == [0xFF; 3] { continue; }
        left -= 1;
        if c.iter().any(|&i| i as usize >= vertices) { return None; }
        triangle(&points, [c[0], c[1], c[2]], &mut indices);
        if c[2] != c[3] { triangle(&points, [c[0], c[2], c[3]], &mut indices); }
    }
    Some(Layer { colour: colour(abgr), lines: false, points, indices })
}

/// The disc's table of contents, sector 1001.
const TOC: u64 = 1001 * 2048;

/// Up Your Arsenal's font and shapes, in the colours its HUD and pause menu give them.
pub fn uya(disc: &str) -> Read<Art> {
    let mut disc = DiscImage::open(disc).map_err(|e| e.to_string())?;
    let archive = uya_archive(&mut disc)?;
    let shape = |id: i32, pieces: &[(u32, usize, u32)]| -> Read<(i32, Vec<Layer>)> {
        let layers: Option<_> = pieces.iter().map(|&(m, pose, c)| model(&archive, m, pose, c)).collect();
        Ok((id, layers.ok_or_else(|| format!("shape {id} not in the archive"))?))
    };
    let shapes = vec![
        shape(PANEL, &[(0x3F, 0, 0x3314_65B7), (0x40, 0, 0x3322_99DE), (0x3D, 0, 0x8022_99DE)])?,
        shape(FRAME, &[(0x3F, 0, 0x1A14_65B7), (0x3D, 0, 0x8022_99DE)])?,
        shape(ROW, &[(0x7C, 1, 0x3314_65B7), (0x7D, 1, 0x6022_99DE)])?,
        shape(ROW_ON, &[(0x7C, 1, 0x3322_99DE), (0x7D, 1, 0x8066_CCFF)])?,
        shape(HEADER, &[(0x20, 1, 0x3314_65B7), (0x1F, 1, 0x8022_99DE)])?,
        shape(RING, &[(0x5F, 0, 0x4014_65B7), (0x5E, 0, 0x8022_99DE)])?,
        shape(CELL, &[(0x5D, 0, 0x3322_99DE), (0x5C, 0, 0x8066_CCFF)])?,
    ];
    let font = disc_font(&mut disc, &UYA_FONT, false)?;
    // Text, text picked out, lines, a fill, the background.
    Ok(Art::new(font, [colour(0x8022_99DE), colour(0x8066_CCFF), colour(0x8022_99DE), colour(0x3314_65B7), 0xFF0E_0802u32 as i32], shapes))
}

fn uya_archive(disc: &mut DiscImage) -> Read<Vec<u8>> {
    let toc = read(disc, TOC, 0x6200)?;
    let place = |at: usize| u32_at(&toc, at).unwrap_or(0) as u64;
    let archive = read(disc, (place(0x61C8) + place(0x4954)) * 2048, place(0x61CC).min(0x400) as usize * 2048)?;
    if !archive.starts_with(b"BE_HW3D") { return Err("no menu shapes where the disc's table says".into()); }
    Ok(archive)
}

/// Deadlocked's layout file, read from `at`.
struct Layout<'a> { data: &'a [u8], at: usize }

/// A page's flat model.
struct Piece { id: u32, at: (f32, f32), size: (f32, f32), colour: u32, mesh: usize }

impl Layout<'_> {
    fn word(&mut self) -> Option<u32> { let v = u32_at(self.data, self.at)?; self.at += 4; Some(v) }

    fn actions(&mut self) -> Option<()> {
        if u16_at(self.data, self.at + 2)? != 9 { return Some(()); }
        for _ in 0..self.word()? & 0xFFFF {
            for _ in 0..2 { let count = self.word()? & 0xFFFF; self.at += count as usize * 12; }
        }
        Some(())
    }

    /// The elements to the group's end, `top` for a page's own.
    fn children(&mut self, out: &mut Vec<Piece>, top: bool, depth: usize) -> Option<()> {
        if depth > 16 { return None; }
        loop {
            let rest = self.data.get(self.at..)?;
            if [&b"HBD_END"[..], b"END_WIDGET_PCON", b"END_WIDGET_CONT"].iter().any(|e| rest.starts_with(e)) { return Some(()); }
            let head = u32_at(self.data, self.at)?;
            let kind = head >> 16;
            if kind == 9 { return Some(()); }
            if !matches!(kind, 1..=5 | 10) { return None; }
            self.at += 4;
            if kind == 5 && !top { return Some(()); }
            for _ in 0..head & 0xFFFF {
                self.word()?;
                let id = self.word()?;
                let at = (f32::from_bits(self.word()?), f32::from_bits(self.word()?));
                if kind == 1 { self.word()?; }
                let size = (f32::from_bits(self.word()?), f32::from_bits(self.word()?));
                self.at += 8;
                if matches!(kind, 4 | 5) { self.children(out, false, depth + 1)?; self.actions()?; continue; }
                let colour = self.word()?;
                match kind {
                    1 | 10 => { let end = self.data.get(self.at..)?.iter().position(|&b| b == 0)?; self.at = self.at + end + 4 & !3; }
                    3 => { out.push(Piece { id, at, size, colour, mesh: self.at }); self.at = mesh(self.data, self.at)?.3; }
                    _ => {}
                }
                self.actions()?;
            }
        }
    }
}

/// A mesh's index groups, bytes a group, first vertex and end: +0x10 the vertices, the groups, 0 triangles or 1 lines,
/// the poses; at +0x20 the groups, then every pose's vertices.
fn mesh(data: &[u8], at: usize) -> Option<(usize, usize, usize, usize)> {
    let (vertices, groups, poses) = (u16_at(data, at + 0x10)? as usize, u16_at(data, at + 0x12)? as usize, u16_at(data, at + 0x16)? as usize);
    let each = if *data.get(at + 0x14)? == 0 { 4 } else { 2 };
    let first = at + 0x20 + (groups * each + 3 & !3);
    Some((groups, each, first, first + vertices * poses * 4))
}

/// Page `n`'s models.
fn page(data: &[u8], n: usize) -> Option<Vec<Piece>> {
    if !data.starts_with(b"HBN_BEG") || u32_at(data, 0x10)? & 1 != 0 || n >= u32_at(data, 0x14)? as usize { return None; }
    let mut out = Vec::new();
    Layout { data, at: u32_at(data, 0x18 + n * 4)? as usize }.children(&mut out, true, 0)?;
    Some(out)
}

/// A piece in its last pose, in game pixels from `from`, in its own colour or `tint`'s (whose opacity it keeps).
fn piece(data: &[u8], p: &Piece, from: (f32, f32), tint: Option<u32>) -> Option<Layer> {
    let vertices = u16_at(data, p.mesh + 0x10)? as usize;
    let (groups, each, _, end) = mesh(data, p.mesh)?;
    let mut points = Vec::new();
    for i in 0..vertices {
        let v = end - (vertices - i) * 4;
        points.push((p.at.0 * 512.0 + i16_at(data, v)? / 16.0 * p.size.0 - from.0, p.at.1 * 416.0 + i16_at(data, v + 2)? / 16.0 * p.size.1 - from.1));
    }
    let raw = data.get(p.mesh + 0x20..p.mesh + 0x20 + groups * each)?;
    if raw.iter().any(|&i| i as usize >= vertices) { return None; }
    let mut indices = Vec::new();
    if each == 2 { indices.extend(raw) } else {
        for q in raw.chunks_exact(4) {
            triangle(&points, [q[0], q[1], q[2]], &mut indices);
            if q[2] != q[3] { triangle(&points, [q[1], q[2], q[3]], &mut indices); }
        }
    }
    let own = tint.map_or(p.colour, |t| p.colour & 0xFF00_0000 | t & 0xFF_FFFF);
    Some(Layer { colour: colour(own), lines: each == 2, points, indices })
}

/// The hero's blue, the first row of the game's menu colours, and the lighter one beside it.
const BLUE: u32 = 0x8073_4C00;
const BLUE_LIT: u32 = 0x80AC_7200;

fn dl_layouts(disc: &mut DiscImage) -> Read<Vec<u8>> {
    let toc = read(disc, TOC, 0xA00)?;
    let place = |at: usize| u32_at(&toc, at * 4).unwrap_or(0) as u64;
    read(disc, (place(590) + place(423)) * 2048, place(591).min(0x400) as usize * 2048)
}

/// Deadlocked's font and shapes, in the colours its HUD gives them.
pub fn dl(disc: &str) -> Read<Art> {
    let mut disc = DiscImage::open(disc).map_err(|e| e.to_string())?;
    let layouts = dl_layouts(&mut disc)?;
    let shape = |id: i32, n: usize, from: (f32, f32), pieces: &[(u32, Option<u32>)]| -> Read<(i32, Vec<Layer>)> {
        let page = page(&layouts, n).ok_or_else(|| format!("layout {n} not read"))?;
        let layers: Option<Vec<_>> = pieces.iter().map(|&(id, tint)| page.iter().find(|p| p.id == id).and_then(|p| piece(&layouts, p, from, tint))).collect();
        Ok((id, layers.ok_or_else(|| format!("layout {n} has not all its pieces"))?))
    };
    let middle = (256.0, 208.0);
    let own = |ids: &[u32]| -> Vec<(u32, Option<u32>)> { ids.iter().map(|&i| (i, None)).collect() };
    let shapes = vec![
        // The map's frame, the quick select's cells and frame about its middle cell, the mission's banner, the windows' corners.
        shape(PANEL, 3, middle, &[(2, Some(BLUE)), (3, Some(BLUE)), (4, None)])?,
        shape(ROW, 15, (70.0, 128.0), &[(0xA, Some(0x40_4040))])?,
        shape(ROW_ON, 15, (70.0, 128.0), &[(0xA, Some(BLUE_LIT))])?,
        shape(HEADER, 26, (0.0, 0.0), &own(&[2, 3, 5, 6, 7, 8, 9]))?,
        shape(RING, 15, (70.0, 128.0), &own(&[4, 5, 0x21, 0x22]))?,
        shape(CELL, 15, (70.0, 128.0), &[(0xA, Some(BLUE))])?,
        shape(CORNER_TOP, 0, middle, &own(&[8, 1, 9, 2, 3, 4, 5, 6, 7]))?,
        shape(CORNER_BOTTOM, 1, middle, &own(&[4, 1, 5, 2, 3, 7, 8, 9, 0xA, 0xC]))?,
    ];
    let font = disc_font(&mut disc, &DL_FONT, true)?;
    Ok(Art::new(font, [colour(0x80D0_D0D0), colour(0x8020_F0F0), colour(0x8096_9696), colour(BLUE), 0xFF08_080Au32 as i32], shapes))
}

#[cfg(test)]
#[path = "art_tests.rs"]
mod tests;
#[cfg(test)]
pub(crate) use tests::{dump as tests_dump, preview as tests_preview};
