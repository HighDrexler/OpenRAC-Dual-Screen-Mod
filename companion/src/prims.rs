//! ReRAC's 2D primitives, as its companion receives them: `Hud2d`, `Prim` and `Tex` (rc-engine/src/hud_render.rs),
//! the menu draw converter `convert` (menu_render.rs), the picture quad (hud_images.rs) and the text drawing
//! (text_render.rs), copied unchanged; only their module paths differ. ReRAC's engine renders these with Bevy;
//! its companion, here as there, receives them as JSON.
#![allow(dead_code, clippy::all)]

use rc_game::hud::{Draw, Rot};
use rc_game::menus::pause::DARKEN;
use rc_game::menus::screen_static::{StaticDraw, StaticTex};
use rc_game::menus::MenuDraw;
pub use text_render::TextState;

/// The GS draw buffer (NTSC).
pub const W: i32 = 512;
pub const H: i32 = 416;

/// A texture a primitive samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tex {
    None,
    /// HUD frame (`GetFrameTex`).
    Frame(usize),
    /// FX texture n (`GetEffectTex(n)`: 1..3 fonts, 4 the Gadgetron logo).
    Fx(usize),
    /// A streamed picture's atlas slot (crate::hud_images).
    Dyn(usize),
}

/// One GS primitive: four corners in strip order (v0 v1 v2 v3: triangles 012, 123), game pixels, with texel UVs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prim {
    pub tex: Tex,
    pub pos: [[i32; 2]; 4],
    pub uv: [[i32; 2]; 4],
    pub rgba: u32,
    /// x0, x1, y0, y1, inclusive.
    pub scissor: [i32; 4],
    /// CLAMP_1 WMS = WMT = REPEAT (`CLAMP_1 = 0`): texel coordinates wrap at the texture's size instead of clamping to
    /// its edge (the CLAMP the 2D pass inherits from the AA blit). The screens' static sets it
    /// (rc_game::menus::screen_static; [`Hud2dHook::statics`]).
    pub repeat: bool,
    /// TEX1_1 MMAG = MMIN = NEAREST (point sampling) instead of the bilinear the 2D pass inherits: the vendor's ticker,
    /// drawn right after the hologram cone's `FastDrawQuadReal` wrote TEX1_1 = 1 (crate::vendor_render).
    pub nearest: bool,    /// Port-only: clipped to the 512×416 screen even in a 16:9 frame (crate::display): the page menus, whose unused
    /// panels lie off the screen. Other primitives with the full screen's scissor reach the frame's edges there.
    pub boxed: bool,
    /// The texel coordinates are in 1/16 texels (the GS's UV precision): sub-texel scrolls (the planet globe).
    pub uv16: bool,
}

impl Prim {
    /// Bounding rectangle `[x, y, w, h]` (tests).
    #[allow(dead_code)]
    pub fn rect(&self) -> [i32; 4] {
        let (x0, x1) = (self.pos.iter().map(|p| p[0]).min().unwrap(), self.pos.iter().map(|p| p[0]).max().unwrap());
        let (y0, y1) = (self.pos.iter().map(|p| p[1]).min().unwrap(), self.pos.iter().map(|p| p[1]).max().unwrap());
        [x0, y0, x1 - x0, y1 - y0]
    }
}

const FULL_SCISSOR: [i32; 4] = [0, W - 1, 0, H - 1];

/// The frame's 2D primitive list, in draw order.
#[derive(Clone, Debug)]
pub struct Hud2d {
    pub prims: Vec<Prim>,
    scissor: [i32; 4],
    /// Texture size of every HUD frame.
    pub frame_sizes: Vec<(i32, i32)>,
    /// The primitives sent with 1/16-pixel corners (`fun_00200080`, `fun_00200e08(…, 1)`): their index in
    /// [`Hud2d::prims`] and their corners in 1/16 pixels (the prim's own `pos` holds them rounded down).
    pub fine: Vec<(usize, [[i32; 2]; 4])>,
    /// The primitives (indices into `prims`, ascending) drawn under ALPHA_1 0x48 (`Cs·As + Cd`) instead of 0x44: the
    /// vehicle HUDs' screen primitives after their gauge (`ScreenPrim::add`).
    pub add: Vec<usize>,
}

impl Default for Hud2d {
    fn default() -> Self { Hud2d { prims: Vec::new(), scissor: FULL_SCISSOR, frame_sizes: Vec::new(), fine: Vec::new(), add: Vec::new() } }
}

impl Hud2d {
    pub fn clear(&mut self) {
        self.prims.clear();
        self.fine.clear();
        self.add.clear();
        self.scissor = FULL_SCISSOR;
    }

    /// A primitive with 1/16-pixel corners (strip order).
    fn push_fine(&mut self, tex: Tex, pos16: [[i32; 2]; 4], uv: [[i32; 2]; 4], rgba: u32) {
        self.fine.push((self.prims.len(), pos16));
        self.push(tex, pos16.map(|p| [p[0] >> 4, p[1] >> 4]), uv, rgba);
    }

    /// `fun_00200080(frame, x, y, w, h, alpha)` (0x250928): the whole frame over a `w×h` rectangle at (x, y), all in
    /// 1/16 pixels (the same `v + OF − 8` convention as `HudSprite`).
    pub fn sprite_fine(&mut self, frame: usize, x: i32, y: i32, w: i32, h: i32, alpha: i32) {
        let (tw, th) = self.frame_sizes.get(frame).copied().unwrap_or((0, 0));
        let rgba = ((alpha as u32) & 0xff) << 24 | 0x007f_7f7f;
        let (x1, y1) = (x + w, y + h);
        self.push_fine(Tex::Frame(frame), [[x, y], [x1, y], [x, y1], [x1, y1]], [[0, 0], [tw, 0], [0, th], [tw, th]], rgba);
    }

    /// `fun_00200e08(x0, y0, x1, y1, rgba, 1)` (0x2516b0): an untextured blended rectangle between two corners in 1/16
    /// pixels.
    pub fn rect_fine(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, rgba: u32) {
        self.push_fine(Tex::None, [[x0, y0], [x1, y0], [x0, y1], [x1, y1]], [[0, 0]; 4], rgba);
    }

    /// `HudSpriteSubRect(frame, x, y, w, h, alpha)` (0x2502c8): the first `w×h` texels of the frame at their own size.
    pub fn sprite_sub(&mut self, frame: usize, x: i32, y: i32, w: i32, h: i32, alpha: i32) {
        let rgba = ((alpha as u32) & 0xff) << 24 | 0x007f_7f7f;
        let (x1, y1) = (x + w, y + h);
        self.push(Tex::Frame(frame), [[x, y], [x1, y], [x, y1], [x1, y1]], [[0, 0], [w, 0], [0, h], [w, h]], rgba);
    }

    /// A frame callback's screen primitive (`rc_game`'s `ScreenPrim`: pixels, its corners kept to 1/16 pixel).
    pub fn screen_prim(&mut self, tex: Tex, pos: [[f32; 2]; 4], uv: [[f32; 2]; 4], rgba: u32, add: bool) {
        if add { self.add.push(self.prims.len()); }
        let pos16 = pos.map(|p| [(p[0] * 16.0) as i32, (p[1] * 16.0) as i32]);
        self.push_fine(tex, pos16, uv.map(|u| [u[0] as i32, u[1] as i32]), rgba);
    }

    /// `VU1_setScissor(x0, x1, y0, y1)`.
    pub fn set_scissor(&mut self, x0: i32, x1: i32, y0: i32, y1: i32) { self.scissor = [x0, x1, y0, y1]; }
    pub fn reset_scissor(&mut self) { self.scissor = FULL_SCISSOR; }

    fn push(&mut self, tex: Tex, pos: [[i32; 2]; 4], uv: [[i32; 2]; 4], rgba: u32) {
        self.prims.push(Prim { tex, pos, uv, rgba, scissor: self.scissor, repeat: false, nearest: false, boxed: false, uv16: false });
    }

    /// `HudSprite(frame, x, y, w, h, alpha)` and its rotated variants.
    #[allow(clippy::too_many_arguments)]
    pub fn sprite(&mut self, frame: usize, x: i32, y: i32, w: i32, h: i32, alpha: i32, rot: Rot) {
        let (tw, th) = self.frame_sizes.get(frame).copied().unwrap_or((0, 0));
        let rgba = ((alpha as u32) & 0xff) << 24 | 0x007f_7f7f;
        let (x1, y1) = (x + w, y + h);
        let (pos, uv) = match rot {
            Rot::None => ([[x, y], [x1, y], [x, y1], [x1, y1]], [[0, 0], [tw, 0], [0, th], [tw, th]]),
            Rot::R180 => ([[x, y1], [x, y], [x1, y1], [x1, y]], [[tw, 0], [tw, th], [0, 0], [0, th]]),
            Rot::R90 => ([[x, y], [x1, y], [x, y1], [x1, y1]], [[tw, 0], [tw, th], [0, 0], [0, th]]),
        };
        self.push(Tex::Frame(frame), pos, uv, rgba);
    }

    /// `DrawTexturedQuad(x, y, w, h, u, v, tw, th, rgba, GetEffectTex(fx))`.
    #[allow(clippy::too_many_arguments)]
    pub fn strip_glyph(&mut self, fx: usize, x: i32, y: i32, w: i32, h: i32, u: i32, v: i32, tw: i32, th: i32, rgba: u32) {
        let (x1, y1, u1, v1) = (x + w, y + h, u + tw, v + th);
        self.push(Tex::Fx(fx), [[x, y], [x1, y], [x, y1], [x1, y1]], [[u, v], [u1, v], [u, v1], [u1, v1]], rgba);
    }

    /// `DrawRectOverlay(top, bottom, left, right, rgba)`: pixels `left..right−1` × `top..bottom−1`.
    pub fn rect(&mut self, top: i32, bottom: i32, left: i32, right: i32, rgba: u32) {
        self.push(Tex::None, [[left, top], [right, top], [left, bottom], [right, bottom]], [[0, 0]; 4], rgba);
    }
}


fn clip(a: [i32; 4], b: [i32; 4]) -> [i32; 4] { [a[0].max(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].min(b[3])] }

/// A draw translated into the panel at (ox, oy).
fn translate(d: &Draw, ox: i32, oy: i32) -> Draw {
    let mut d = d.clone();
    match &mut d {
        Draw::Sprite { x, y, .. } | Draw::Text { x, y, .. } | Draw::FxQuad { x, y, .. } | Draw::SpriteSub { x, y, .. } => {
            *x += ox;
            *y += oy;
        }
        // (The HUD's 1/16-pixel calls: the slot meters only, never in a panel; translated for completeness.)
        Draw::Sprite16 { x, y, .. } => {
            *x += ox << 4;
            *y += oy << 4;
        }
        Draw::Rect16 { x0, y0, x1, y1, .. } => {
            *x0 += ox << 4;
            *x1 += ox << 4;
            *y0 += oy << 4;
            *y1 += oy << 4;
        }
        Draw::TextWindow { window: w, .. } => {
            w.x_min += ox as i16;
            w.x_max += ox as i16;
            w.x_anchor += ox as i16;
            w.y_min += oy as i16;
            w.y_max += oy as i16;
            w.y_start += oy as i16;
        }
        Draw::UiFrame { top, bottom, left, right, .. } => {
            *top += oy;
            *bottom += oy;
            *left += ox;
            *right += ox;
        }
    }
    d
}

/// Converts the menu draws to primitives; returns whether the snapshot is shown. The snapshot and the
/// menu's black 0x30 are the menu layer's (module docs), not primitives.
pub(crate) fn convert(
    draws: &[MenuDraw],
    h: &mut Hud2d,
    statics: &mut [Vec<Prim>; 3],
    st: &mut TextState,
    glyphs: &[rc_formats::font::GlyphTable; 3],
    pictures: &mut dyn FnMut(&rc_game::menus::ImageSrc) -> Option<usize>,
) -> bool {
    let full = [0, W - 1, 0, H - 1];
    let mut panel = full;
    let (mut ox, mut oy) = (0, 0);
    let mut snapshot = false;
    for d in draws {
        let start = h.prims.len();
        match d {
            MenuDraw::Hud(x) => text_render::execute(h, st, glyphs, std::slice::from_ref(&translate(x, ox, oy))),
            MenuDraw::Rect { x0, y0, x1, y1, rgba } => h.rect(y0 - 1 + oy, y1 - 1 + oy, x0 - 1 + ox, x1 - 1 + ox, *rgba),
            MenuDraw::Line { x0, y0, x1, y1, rgba } => {
                let (ax, ay, bx, by) = (x0 - 1 + ox, y0 - 1 + oy, x1 - 1 + ox, y1 - 1 + oy);
                // A 1-pixel-wide quad along the line (GS LINE, [M] for the end pixels).
                let pos = if (bx - ax).abs() >= (by - ay).abs() {
                    [[ax, ay], [bx, by], [ax, ay + 1], [bx, by + 1]]
                } else {
                    [[ax, ay], [ax + 1, ay], [bx, by], [bx + 1, by]]
                };
                h.prims.push(Prim { tex: Tex::None, pos, uv: [[0, 0]; 4], rgba: *rgba, scissor: full, repeat: false, nearest: false, boxed: false, uv16: false });
            }
            MenuDraw::SpriteUv { frame, x0, y0, x1, y1, u0, v0, u1, v1, alpha, repeat_u } => {
                let rgba = ((*alpha as u32) & 0xff) << 24 | 0x007f_7f7f;
                let (px0, py0, px1, py1) = (x0 / 16 + ox, y0 / 16 + oy, x1 / 16 + ox, y1 / 16 + oy);
                let (ua, ub, va, vb) = (u0 / 16, u1 / 16, v0 / 16, v1 / 16);
                let tw = h.frame_sizes.get(*frame).map_or(0, |s| s.0);
                let mut quad = |xa: i32, xb: i32, ua: i32, ub: i32| {
                    h.prims.push(Prim { tex: Tex::Frame(*frame), pos: [[xa, py0], [xb, py0], [xa, py1], [xb, py1]], uv: [[ua, va], [ub, va], [ua, vb], [ub, vb]], rgba, scissor: full, repeat: false, nearest: false, boxed: false, uv16: false });
                };
                if *repeat_u && tw > 0 && ub - ua == tw {
                    // CLAMP_1 = REPEAT: split at the texture's wrap.
                    let us = ua.rem_euclid(tw);
                    let xm = px0 + ((px1 - px0) * (tw - us)) / tw;
                    quad(px0, xm, us, tw);
                    if us != 0 { quad(xm, px1, 0, us); }
                } else {
                    quad(px0, px1, ua, ub);
                }
            }
            MenuDraw::FrameQuad { frame, x, y, w, h: ph, u, v, tw, th, rgba } => {
                let (xa, ya, xb, yb) = (x + ox, y + oy, x + w + ox, y + ph + oy);
                let (ub, vb) = (u + tw, v + th);
                h.prims.push(Prim { tex: Tex::Frame(*frame), pos: [[xa, ya], [xb, ya], [xa, yb], [xb, yb]], uv: [[*u, *v], [ub, *v], [*u, vb], [ub, vb]], rgba: *rgba, scissor: full, repeat: false, nearest: false, boxed: false, uv16: false });
            }
            MenuDraw::Snapshot => snapshot = true,
            // The menu layer's clear colour until the snapshot arrives, then in the snapshot's bytes.
            MenuDraw::Darken { alpha } if *alpha != DARKEN => h.rect(0, H, 0, W, ((*alpha as u32) & 0xff) << 24),
            MenuDraw::Darken { .. } => {}
            MenuDraw::PanelBegin { x, y, w, h: ph, clear } => {
                panel = [*x, x + w - 1, *y, y + ph - 1];
                (ox, oy) = (*x, *y);
                h.rect(*y, y + ph, *x, x + w, *clear);
            }
            MenuDraw::PanelEnd => {
                panel = full;
                (ox, oy) = (0, 0);
            }
            MenuDraw::Stub(_) => {}
            MenuDraw::Image { src, x, y, w, h: ph, u, v, tw, th, rgba } => {
                if let Some(slot) = pictures(src) { h.prims.push(prim(slot, x + ox, y + oy, *w, *ph, *u, *v, *tw, *th, *rgba)); }
            }
            MenuDraw::Quad { tex, pos, uv, rgba, repeat, uv16 } => {
                let tex = match tex {
                    rc_game::menus::QuadTex::Frame(f) => Some(Tex::Frame(*f)),
                    rc_game::menus::QuadTex::Image(src) => pictures(src).map(Tex::Dyn),
                };
                if let Some(tex) = tex {
                    let pos = pos.map(|[x, y]| [x + ox, y + oy]);
                    h.prims.push(Prim { tex, pos, uv: *uv, rgba: *rgba, scissor: full, repeat: *repeat, nearest: false, boxed: false, uv16: *uv16 });
                }
            }
            MenuDraw::Static(s) => {
                let p = static_prim(s, ox, oy);
                statics[(s.pass as usize).min(2)].push(Prim { scissor: panel, ..p });
            }
        }
        for p in &mut h.prims[start..] { p.scissor = clip(p.scissor, panel); }
    }
    snapshot
}

/// A static draw (rc_game::menus::screen_static, `DrawTexturedQuad` / `fun_00200080` after CLAMP_1 = 0) as a
/// primitive of the static layer (`Hud2dHook::statics`).
pub(crate) fn static_prim(s: &StaticDraw, ox: i32, oy: i32) -> Prim {
    let tex = match s.tex {
        StaticTex::Fx(i) => Tex::Fx(i),
        StaticTex::Frame(i) => Tex::Frame(i),
    };
    let (x0, y0, x1, y1) = (s.x + ox, s.y + oy, s.x + s.w + ox, s.y + s.h + oy);
    let (u0, v0, u1, v1) = (s.u, s.v, s.u + s.tw, s.v + s.th);
    Prim { tex, pos: [[x0, y0], [x1, y0], [x0, y1], [x1, y1]], uv: [[u0, v0], [u1, v0], [u0, v1], [u1, v1]], rgba: s.rgba, scissor: [0, W - 1, 0, H - 1], repeat: true, nearest: false, boxed: false, uv16: false }
}


/// A picture quad as a primitive of slot `slot` (the caller's panel offset and scissor applied later).
#[allow(clippy::too_many_arguments)]
pub fn prim(slot: usize, x: i32, y: i32, w: i32, h: i32, u: i32, v: i32, tw: i32, th: i32, rgba: u32) -> Prim {
    let (xb, yb, ub, vb) = (x + w, y + h, u + tw, v + th);
    Prim {
        tex: Tex::Dyn(slot),
        pos: [[x, y], [xb, y], [x, yb], [xb, yb]],
        uv: [[u, v], [ub, v], [u, vb], [ub, vb]],
        rgba,
        scissor: [0, W - 1, 0, H - 1],
        repeat: false,
        nearest: false,
        boxed: false,
        uv16: false,
    }
}


pub mod text_render {
    // The game's text and UI-frame drawing on top of [`super::Hud2d`]: `FontPrint` (level01 0x21ccf0),
    // `FontPrintWindow` (0x21db48), `DrawUIFrame` (0x21c958), and the executor for the draw calls
    // [`rc_game::hud::HudState`] returns. Spec: docs/plan/hud_text.md §3.
    //
    // `FontPrint` per byte `c` (stops at the NUL or after `len` bytes; `len ≤ 0`… `len < 0` runs to the NUL,
    // `len == 0` prints nothing):
    // * 0x08..0x0f: colour code. With the colour-code switch 0x15f45c on (set by the level loader), the colour
    //   becomes `(colour & 0xff000000) | (table[c − 8] & 0xffffff)` (table 0x16ccb8, slot 0 = the caller's colour);
    //   no glyph, no advance either way;
    // * `advance == 0`: skipped;
    // * 0x80..0xa7: the accent glyph `g[c + 0x40]` first, 16×16 at `(x + accent.advance, y + accent.y_off)`;
    // * `c < 0x20` (pad icons): 24×16 at `(x, y + y_off)` in grey `avg(R, G, B)` with the colour's alpha;
    //   `c > 0x20`: 16×16 at `(x, y + y_off)`; space: advance only;
    // * `x += advance`.
    //
    // Every quad is `DrawTexturedQuad` with the font's FX texture, UV = the atlas cell at 1:1.
    // `FontPrintWindow` sets the scissor to the window, locks colour slot 0 to its caller's colour (0x15f460),
    // lays the text out with [`rc_game::hud::text::layout`] and prints each line with `FontPrint`, starting in the
    // colour slot the layout remembered for it. The float-position variant (flag 8, `0x21d0f0`) is drawn like the
    // integer path (no caller here uses it). Drop shadows are drawn by the callers (a black copy at +1, +1).

    use super::Hud2d;
    use rc_formats::font::{Font, GlyphTable, COLOUR_TABLE};
    use rc_game::hud::{text, Draw};

    /// The global text state `FontPrint` reads.
    #[derive(Clone, Copy, Debug)]
    pub struct TextState {
        /// 0x15f45c: colour codes honoured (1 during play; `FUN_0021cc38` / `FUN_0021cc28` toggle it).
        pub colour_codes: bool,
        /// 0x15f460: slot 0 of the colour table is not overwritten by `FontPrint` (inside `FontPrintWindow`).
        pub window_lock: bool,
        /// 0x16ccb8.
        pub table: [u32; 8],
    }

    impl Default for TextState {
        fn default() -> Self { TextState { colour_codes: true, window_lock: false, table: COLOUR_TABLE } }
    }

    /// `FontPrint(x, y, rgba, text, len)` with the glyph table and FX texture of `font`.
    #[allow(clippy::too_many_arguments)]
    pub fn font_print(out: &mut Hud2d, st: &mut TextState, glyphs: &GlyphTable, font: Font, x: i32, y: i32, rgba: u32, text: &[u8], len: i32) {
        if !st.window_lock { st.table[0] = rgba; }
        let at = |i: usize| text.get(i).copied().unwrap_or(0);
        if len == 0 || at(0) == 0 { return; }
        let fx = font.fx_texture();
        let (mut x, mut colour) = (x, rgba);
        let mut i = 0usize;
        loop {
            let c = at(i);
            if c.wrapping_sub(8) < 8 {
                if st.colour_codes { colour = (colour & 0xff00_0000) | (st.table[(c - 8) as usize] & 0x00ff_ffff); }
            } else if let Some(g) = glyphs.get(c as usize).filter(|g| g.advance != 0) {
                if c.wrapping_add(0x80) < 0x28 {
                    let e = glyphs[c as usize + 0x40];
                    out.strip_glyph(fx, x + e.advance as i32, y + e.y_off as i32, 16, 16, e.u as i32, e.v as i32, 16, 16, colour);
                }
                if c < 0x20 {
                    let avg = ((colour & 0xff) + ((colour >> 8) & 0xff) + ((colour >> 16) & 0xff)) / 3;
                    let grey = (colour & 0xff00_0000).wrapping_add(avg << 16).wrapping_add(avg << 8).wrapping_add(avg);
                    out.strip_glyph(fx, x, y + g.y_off as i32, 24, 16, g.u as i32, g.v as i32, 24, 16, grey);
                } else if c > 0x20 {
                    out.strip_glyph(fx, x, y + g.y_off as i32, 16, 16, g.u as i32, g.v as i32, 16, 16, colour);
                }
                x += g.advance as i32;
            }
            i += 1;
            if i as i32 == len || at(i) == 0 { break; }
        }
    }

    /// `FontPrintWindow(window, rgba, text, len)`; fills the window's measured width and height.
    #[allow(clippy::too_many_arguments)]
    pub fn font_print_window(out: &mut Hud2d, st: &mut TextState, glyphs: &GlyphTable, font: Font, win: &mut text::Window, rgba: u32, text: &[u8], len: i32) {
        out.set_scissor(win.x_min as i32, win.x_max as i32 - 1, win.y_min as i32, win.y_max as i32 - 1);
        st.window_lock = true;
        let lines = text::layout(win, text, len, glyphs, st.colour_codes);
        if win.flags & text::MEASURE_ONLY == 0 {
            for l in lines {
                st.table[0] = rgba;
                let colour = st.table[l.colour as usize & 7];
                font_print(out, st, glyphs, font, l.x, l.y, colour, text.get(l.start..).unwrap_or(&[]), l.count);
            }
        }
        st.window_lock = false;
        out.reset_scissor();
    }

    /// `DrawUIFrame(top, bottom, left, right, alpha)`: an RGB (4, 4, 4) rectangle with three stepped columns on each
    /// side that round its ends.
    pub fn draw_ui_frame(out: &mut Hud2d, top: i32, bottom: i32, left: i32, right: i32, alpha: i32) {
        let c = (alpha as u32) << 24 | 0x0004_0404;
        out.rect(top, bottom, left, right, c);
        out.rect(top + 1, bottom - 1, left - 2, left, c);
        out.rect(top + 2, bottom - 2, left - 3, left - 2, c);
        out.rect(top + 4, bottom - 4, left - 4, left - 3, c);
        out.rect(top + 1, bottom - 1, right, right + 2, c);
        out.rect(top + 2, bottom - 2, right + 2, right + 3, c);
        out.rect(top + 4, bottom - 4, right + 3, right + 4, c);
    }

    /// Draws the HUD's calls in order.
    pub fn execute(out: &mut Hud2d, st: &mut TextState, glyphs: &[GlyphTable; 3], draws: &[Draw]) {
        for d in draws {
            match d {
                Draw::Sprite { frame, x, y, w, h, alpha, rot } => out.sprite(*frame, *x, *y, *w, *h, *alpha, *rot),
                Draw::Text { font, x, y, rgba, text } => font_print(out, st, &glyphs[*font as usize], *font, *x, *y, *rgba, text, -1),
                Draw::TextWindow { font, window, rgba, text } => {
                    let mut w = *window;
                    font_print_window(out, st, &glyphs[*font as usize], *font, &mut w, *rgba, text, -1);
                }
                Draw::UiFrame { top, bottom, left, right, alpha } => draw_ui_frame(out, *top, *bottom, *left, *right, *alpha),
                Draw::FxQuad { fx, x, y, w, h, u, v, tw, th, rgba } => out.strip_glyph(*fx, *x, *y, *w, *h, *u, *v, *tw, *th, *rgba),
                Draw::Sprite16 { frame, x, y, w, h, alpha } => out.sprite_fine(*frame, *x, *y, *w, *h, *alpha),
                Draw::Rect16 { x0, y0, x1, y1, rgba } => out.rect_fine(*x0, *y0, *x1, *y1, *rgba),
                Draw::SpriteSub { frame, x, y, w, h, alpha } => out.sprite_sub(*frame, *x, *y, *w, *h, *alpha),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::prims::Tex;
        use rc_formats::font::{Glyph, GLYPHS};

        fn glyphs() -> GlyphTable {
            let mut t = [Glyph::default(); GLYPHS];
            t[b'A' as usize] = Glyph { u: 0, v: 0, y_off: 0, advance: 14 };
            t[b' ' as usize] = Glyph { u: 0, v: 0, y_off: 0, advance: 5 };
            t[0x11] = Glyph { u: 32, v: 96, y_off: -2, advance: 20 };
            t[0x8c] = Glyph { u: 64, v: 32, y_off: 0, advance: 11 };
            t[0x8c + 0x40] = Glyph { u: 200, v: 96, y_off: -4, advance: 2 };
            t
        }

        #[test]
        fn font_print_rules() {
            let g = glyphs();
            let mut out = Hud2d::default();
            let mut st = TextState::default();
            font_print(&mut out, &mut st, &g, Font::Small, 10, 20, 0x8010_2030, b"A \x0cA\x11\x8c\x08A", -1);
            let q: Vec<_> = out.prims.iter().map(|p| (p.tex, p.rect(), p.rgba)).collect();
            assert_eq!(q.len(), 6);
            assert_eq!(q[0], (Tex::Fx(2), [10, 20, 16, 16], 0x8010_2030));
            // Orange after 0x0c, keeps alpha.
            assert_eq!(q[1], (Tex::Fx(2), [29, 20, 16, 16], 0x8040_80c0));
            // Pad icon: 24×16, grey = avg(0xc0, 0x80, 0x40) = 0x80.
            assert_eq!(q[2], (Tex::Fx(2), [43, 18, 24, 16], 0x8080_8080));
            // Accent (at x + its advance, y + its y_off) before the letter.
            assert_eq!(q[3], (Tex::Fx(2), [65, 16, 16, 16], 0x8040_80c0));
            assert_eq!(q[4], (Tex::Fx(2), [63, 20, 16, 16], 0x8040_80c0));
            // 0x08 back to the caller's colour.
            assert_eq!(q[5], (Tex::Fx(2), [74, 20, 16, 16], 0x8010_2030));
            // len limits the bytes.
            let mut out = Hud2d::default();
            font_print(&mut out, &mut st, &g, Font::Small, 0, 0, 0x8080_8080, b"AAAA", 2);
            assert_eq!(out.prims.len(), 2);
        }

        #[test]
        fn ui_frame_rects() {
            let mut out = Hud2d::default();
            draw_ui_frame(&mut out, 100, 140, 50, 150, 0x60);
            assert_eq!(out.prims.len(), 7);
            assert_eq!(out.prims[0].rect(), [50, 100, 100, 40]);
            assert_eq!(out.prims[3].rect(), [46, 104, 1, 32]);
            assert!(out.prims.iter().all(|p| p.rgba == 0x6004_0404 && p.tex == Tex::None));
        }
    }

}
