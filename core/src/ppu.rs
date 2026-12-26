//! The picture: four backgrounds in eight modes, 128 sprites, windows and
//! colour maths. A line's drawn in as many pieces as the program changes its
//! mind in, so what's altered half way along a line shows from there on.

use crate::state::{State, Sync};
use crate::sync_fields;

macro_rules! sync_all { ($s:expr, $x:expr, $($f:ident),*) => { $( $x.$f.sync($s); )* } }

/// The frame's always kept at its widest and tallest: 512 across, and two rows for each line.
pub const WIDE: usize = 512;
pub const TALL: usize = 478;

#[derive(Clone, Copy, Default, Debug)]
pub struct Bg {
    pub map: u8,
    pub tiles: u8,
    pub hofs: u16,
    pub vofs: u16,
}
sync_fields!(Bg { map, tiles, hofs, vofs });

/// What's in one pixel of a screen: which layer (0 to 3, 4 for sprites, 5 for nothing), and how near.
#[derive(Clone, Copy, Default)]
struct Px {
    colour: u16,
    near: u8,
    layer: u8,
    /// A sprite whose palette's one of the four that mix.
    mixes: bool,
}
#[derive(Clone, Copy, Default)]
struct Dot {
    colour: u16,
    /// 0 is nothing there; otherwise 1 more than the priority.
    level: u8,
    palette: u8,
}

pub struct Ppu {
    pub vram: Box<[u16; 0x8000]>,
    pub cgram: [u16; 256],
    pub oam: [u8; 544],
    /// The registers as last written, $2100 to $2133, for whoever's looking.
    pub regs: [u8; 0x40],
    pub bg: [Bg; 4],
    pub m7: [i16; 4],
    pub m7x: i16,
    pub m7y: i16,
    pub m7hofs: i16,
    pub m7vofs: i16,
    m7_latch: u8,
    scroll_latch: u8,
    scroll_fine: u8,
    vram_at: u16,
    vram_ahead: u16,
    cg_at: u8,
    cg_high: bool,
    cg_latch: u8,
    /// Where OAM's written, in bytes, and where it goes back to every frame.
    oam_at: u16,
    oam_reload: u16,
    oam_latch: u8,
    pub fixed: u16,
    mosaic_from: u16,
    pub h_latch: u16,
    pub v_latch: u16,
    h_high: bool,
    v_high: bool,
    pub latched: bool,
    pub range_over: bool,
    pub time_over: bool,
    pub open1: u8,
    pub open2: u8,
    /// Which field's being drawn, and whether it's to be used.
    pub field: bool,
    pub interlaced: bool,
    pub pal: bool,
    /// The line being drawn (1 is the first seen), how far along it's got, and whether it's in the vertical blank.
    pub line: u16,
    drawn: u16,
    pub blank: bool,
    sprites: Vec<Dot>,
    sprites_for: u16,
    /// The frame so far, as 0x00BBGGRR… with 0xFF on top.
    pub screen: Vec<u32>,
    pub hires: bool,
    levels: Vec<[u8; 32]>,
    /// Layers the user's hidden: four backgrounds, and sprites. (Not part of the machine.)
    pub hidden: u8,
    /// Nothing's drawn, for going quickly.
    pub skip: bool,
}

impl Ppu {
    pub fn new(pal: bool) -> Ppu {
        // (Brightness 0 is black, and 15 all there is.)
        let levels = (0..16).map(|b| std::array::from_fn(|c| if b == 0 { 0 } else { ((c * (b + 1) * 255 + 248) / (31 * 16)).min(255) as u8 })).collect();
        let mut p = Ppu {
            vram: vec![0u16; 0x8000].into_boxed_slice().try_into().unwrap(), cgram: [0; 256], oam: [0; 544], regs: [0; 0x40], bg: Default::default(), m7: [0; 4], m7x: 0, m7y: 0, m7hofs: 0, m7vofs: 0,
            m7_latch: 0, scroll_latch: 0, scroll_fine: 0, vram_at: 0, vram_ahead: 0, cg_at: 0, cg_high: false, cg_latch: 0, oam_at: 0, oam_reload: 0, oam_latch: 0, fixed: 0, mosaic_from: 1,
            h_latch: 0, v_latch: 0, h_high: false, v_high: false, latched: false, range_over: false, time_over: false, open1: 0, open2: 0, field: false, interlaced: false, pal, line: 0, drawn: 0, blank: false,
            sprites: vec![Dot::default(); 256], sprites_for: 0xFFFF, screen: vec![0xFF00_0000; WIDE * TALL], hires: false, levels, hidden: 0, skip: false,
        };
        p.regs[0] = 0x80;
        p
    }
    pub fn reset(&mut self) {
        self.regs = [0; 0x40];
        self.regs[0] = 0x80;
        self.latched = false;
    }

    pub fn mode(&self) -> u8 {
        self.regs[5] & 7
    }
    pub fn forced_blank(&self) -> bool {
        self.regs[0] & 0x80 != 0
    }
    /// How many lines are seen.
    pub fn height(&self) -> u16 {
        if self.regs[0x33] & 4 != 0 { 239 } else { 224 }
    }
    /// Whether a line's 512 across.
    fn is_hires(&self) -> bool {
        self.regs[0x33] & 8 != 0 || matches!(self.mode(), 5 | 6)
    }
    pub fn vram_address(&self) -> u16 {
        self.vram_at
    }
    pub fn cgram_address(&self) -> u16 {
        (self.cg_at as u16) << 1 | self.cg_high as u16
    }
    pub fn oam_address(&self) -> u16 {
        self.oam_at
    }

    // MARK: Registers

    fn step_vram(&mut self) {
        self.vram_at = self.vram_at.wrapping_add([1, 32, 128, 128][(self.regs[0x15] & 3) as usize]);
    }
    /// Where the address really goes, with its bits moved round for writing pictures.
    fn vram_place(&self) -> usize {
        let a = self.vram_at;
        (match self.regs[0x15] >> 2 & 3 {
            0 => a,
            1 => a & 0xFF00 | a << 3 & 0xF8 | a >> 5 & 7,
            2 => a & 0xFE00 | a << 3 & 0x1F8 | a >> 6 & 7,
            _ => a & 0xFC00 | a << 3 & 0x3F8 | a >> 7 & 7,
        } & 0x7FFF) as usize
    }
    fn can_reach_vram(&self) -> bool {
        self.blank || self.forced_blank()
    }
    fn oam_write(&mut self, v: u8) {
        let at = self.oam_at;
        if at & 1 == 0 {
            self.oam_latch = v;
        }
        if at & 0x200 != 0 {
            self.oam[0x200 | (at & 0x1F) as usize] = v;
        } else if at & 1 != 0 {
            self.oam[(at & 0x1FE) as usize] = self.oam_latch;
            self.oam[at as usize] = v;
        }
        self.oam_at = (at + 1) & 0x3FF;
    }
    fn latch(&mut self, dot: u16, line: u16) {
        (self.h_latch, self.v_latch, self.latched) = (dot, line, true);
    }
    pub fn latch_counters(&mut self, dot: u16, line: u16) {
        self.latch(dot, line);
    }

    pub fn write(&mut self, r: u8, v: u8) {
        self.regs[(r & 0x3F) as usize] = v;
        match r {
            0x00 => {}
            0x02 | 0x03 => {
                self.oam_reload = (self.regs[2] as u16) << 1 | (self.regs[3] as u16 & 1) << 9;
                self.oam_at = self.oam_reload;
            }
            0x04 => self.oam_write(v),
            0x06 => self.mosaic_from = if self.blank { 1 } else { self.line.max(1) },
            0x07..=0x0A => self.bg[r as usize - 7].map = v,
            0x0B | 0x0C => {
                let n = (r as usize - 0x0B) * 2;
                (self.bg[n].tiles, self.bg[n + 1].tiles) = (v & 15, v >> 4);
            }
            0x0D..=0x14 => {
                let b = &mut self.bg[(r as usize - 0x0D) / 2];
                let wide = (v as u16) << 8;
                if r & 1 != 0 {
                    b.hofs = (wide | (self.scroll_latch & !7) as u16 | (self.scroll_fine & 7) as u16) & 0x3FF;
                    self.scroll_fine = v;
                } else {
                    b.vofs = (wide | self.scroll_latch as u16) & 0x3FF;
                }
                self.scroll_latch = v;
                if r <= 0x0E {
                    let s = ((wide | self.m7_latch as u16) << 3) as i16 >> 3;
                    if r == 0x0D { self.m7hofs = s } else { self.m7vofs = s }
                    self.m7_latch = v;
                }
            }
            0x16 | 0x17 => {
                self.vram_at = self.regs[0x16] as u16 | (self.regs[0x17] as u16) << 8;
                if self.can_reach_vram() {
                    self.vram_ahead = self.vram[self.vram_place()];
                }
            }
            0x18 | 0x19 => {
                if self.can_reach_vram() {
                    let w = &mut self.vram[self.vram_place()];
                    *w = if r == 0x18 { *w & 0xFF00 | v as u16 } else { *w & 0xFF | (v as u16) << 8 };
                }
                if (self.regs[0x15] & 0x80 != 0) == (r == 0x19) {
                    self.step_vram();
                }
            }
            0x1B..=0x20 => {
                let w = ((v as u16) << 8 | self.m7_latch as u16) as i16;
                self.m7_latch = v;
                match r {
                    0x1F => self.m7x = w << 3 >> 3,
                    0x20 => self.m7y = w << 3 >> 3,
                    _ => self.m7[r as usize - 0x1B] = w,
                }
            }
            0x21 => (self.cg_at, self.cg_high) = (v, false),
            0x22 => {
                if self.cg_high {
                    self.cgram[self.cg_at as usize] = (v as u16 & 0x7F) << 8 | self.cg_latch as u16;
                    self.cg_at = self.cg_at.wrapping_add(1);
                } else {
                    self.cg_latch = v;
                }
                self.cg_high = !self.cg_high;
            }
            0x32 => {
                for (bit, at) in [(0x20, 0), (0x40, 5), (0x80, 10)] {
                    if v & bit != 0 {
                        self.fixed = self.fixed & !(31 << at) | (v as u16 & 31) << at;
                    }
                }
            }
            _ => {}
        }
    }

    /// Reads $2134 to $213F; `h` and `v` are where the beam is, and `look` leaves everything as it was.
    pub fn read(&mut self, r: u8) -> u8 {
        let one = |s: &mut Self, v: u8| {
            s.open1 = v;
            v
        };
        match r {
            0x34..=0x36 => {
                let p = self.product();
                one(self, (p >> ((r - 0x34) * 8)) as u8)
            }
            0x38 => {
                let at = if self.oam_at & 0x200 != 0 { 0x200 | (self.oam_at & 0x1F) as usize } else { self.oam_at as usize };
                self.oam_at = (self.oam_at + 1) & 0x3FF;
                one(self, self.oam[at])
            }
            0x39 | 0x3A => {
                let v = if r == 0x39 { self.vram_ahead as u8 } else { (self.vram_ahead >> 8) as u8 };
                if (self.regs[0x15] & 0x80 != 0) == (r == 0x3A) {
                    if self.can_reach_vram() {
                        self.vram_ahead = self.vram[self.vram_place()];
                    }
                    self.step_vram();
                }
                one(self, v)
            }
            0x3B => {
                let w = self.cgram[self.cg_at as usize];
                let v = if self.cg_high { (w >> 8) as u8 | self.open2 & 0x80 } else { w as u8 };
                if self.cg_high {
                    self.cg_at = self.cg_at.wrapping_add(1);
                }
                self.cg_high = !self.cg_high;
                self.open2 = v;
                v
            }
            0x3C | 0x3D => {
                let (l, high) = if r == 0x3C { (self.h_latch, &mut self.h_high) } else { (self.v_latch, &mut self.v_high) };
                let v = if *high { (l >> 8) as u8 & 1 | self.open2 & 0xFE } else { l as u8 };
                *high = !*high;
                self.open2 = v;
                v
            }
            0x3E => {
                let v = (self.time_over as u8) << 7 | (self.range_over as u8) << 6 | self.open1 & 0x10 | 1;
                one(self, v)
            }
            0x3F => {
                let v = (self.field as u8) << 7 | (self.latched as u8) << 6 | self.open2 & 0x20 | (self.pal as u8) << 4 | 3;
                (self.latched, self.h_high, self.v_high) = (false, false, false);
                self.open2 = v;
                v
            }
            _ => self.open1,
        }
    }
    pub fn product(&self) -> u32 {
        (self.m7[0] as i32 * (self.m7[1] >> 8) as i8 as i32) as u32
    }

    // MARK: Where the beam is

    /// A new line: 0 is before the first that's seen.
    pub fn start_line(&mut self, line: u16) {
        self.line = line;
        self.drawn = 0;
        if line == 0 {
            self.blank = false;
            self.hires = false;
            (self.range_over, self.time_over) = (false, false);
            self.mosaic_from = 1;
        }
        if line == self.height() + 1 && !self.blank {
            self.blank = true;
            if !self.forced_blank() {
                self.oam_at = self.oam_reload;
            }
        }
    }

    /// Draws the line as far as this pixel.
    pub fn draw_to(&mut self, x: u16) {
        let x = x.min(256);
        if self.line == 0 || self.blank || x <= self.drawn || self.line as usize > TALL / 2 {
            return;
        }
        let from = self.drawn;
        self.drawn = x;
        if self.sprites_for != self.line || from == 0 {
            self.sprites_for = self.line;
            if !self.forced_blank() {
                self.draw_sprites();
            } else {
                self.sprites.fill(Dot::default());
            }
        }
        if !self.skip {
            self.draw(from as usize, x as usize);
        }
    }

    // MARK: Sprites

    pub fn sprite_size(&self, large: bool) -> (u16, u16) {
        let (s, l) = [((8, 8), (16, 16)), ((8, 8), (32, 32)), ((8, 8), (64, 64)), ((16, 16), (32, 32)), ((16, 16), (64, 64)), ((32, 32), (64, 64)), ((16, 32), (32, 64)), ((16, 32), (32, 32))][(self.regs[1] >> 5) as usize];
        if large { l } else { s }
    }
    /// A sprite: x, y, tile, attributes, and whether it's the larger size.
    pub fn sprite(&self, n: usize) -> (i32, u8, u8, u8, bool) {
        let o = &self.oam[n * 4..n * 4 + 4];
        let high = self.oam[0x200 + n / 4] >> (n % 4 * 2);
        (o[0] as i32 - ((high & 1) as i32) * 256, o[1], o[2], o[3], high & 2 != 0)
    }
    /// The first word of a sprite's tile, or another of it `across` and `down`.
    pub fn sprite_tile(&self, tile: u8, attr: u8, across: u16, down: u16) -> usize {
        let base = (self.regs[1] as u16 & 7) << 13;
        let t = tile as u16;
        let n = (t & 0xF0).wrapping_add(down << 4) & 0xF0 | (t + across) & 15;
        let other = if attr & 1 != 0 { ((self.regs[1] as u16 >> 3 & 3) + 1) << 12 } else { 0 };
        (base.wrapping_add(other).wrapping_add(n << 4) & 0x7FFF) as usize
    }

    fn draw_sprites(&mut self) {
        self.sprites.fill(Dot::default());
        let y = self.line - 1;
        let first = if self.regs[3] & 0x80 != 0 { (self.oam_reload >> 2 & 0x7F) as usize } else { 0 };
        let interlace = self.regs[0x33] & 2 != 0;
        let mut found: Vec<(usize, u16)> = Vec::with_capacity(32);
        for i in 0..128 {
            let n = (first + i) & 127;
            let (x, top, _, _, large) = self.sprite(n);
            let (w, h) = self.sprite_size(large);
            let tall = if interlace { h / 2 } else { h };
            let row = (y as u8).wrapping_sub(top) as u16;
            // (One exactly 256 to the left counts, though it can't be seen.)
            if row >= tall || (x <= -(w as i32) && x != -256) {
                continue;
            }
            if found.len() == 32 {
                self.range_over = true;
                break;
            }
            found.push((n, if interlace { row * 2 + self.field as u16 } else { row }));
        }
        let mut slots = 34;
        // Tiles are fetched for the last found first, which are the ones that go short.
        for (n, row) in found.into_iter().rev() {
            let (x, _, tile, attr, large) = self.sprite(n);
            let (w, h) = self.sprite_size(large);
            let row = if attr & 0x80 != 0 {
                // (The tall ones turn over in squares.)
                if w == h { h - 1 - row } else if row < w { w - 1 - row } else { w + (w - 1) - (row - w) }
            } else { row };
            let palette = attr >> 1 & 7;
            for i in 0..w / 8 {
                let sx = x + i as i32 * 8;
                if x != -256 && (sx <= -8 || sx >= 256) {
                    continue;
                }
                if slots == 0 {
                    self.time_over = true;
                    return;
                }
                slots -= 1;
                let across = if attr & 0x40 != 0 { w / 8 - 1 - i } else { i };
                let at = self.sprite_tile(tile, attr, across, row >> 3) + (row & 7) as usize;
                let (a, b) = (self.vram[at & 0x7FFF], self.vram[(at + 8) & 0x7FFF]);
                for p in 0..8 {
                    let px = sx + p;
                    if !(0..256).contains(&px) {
                        continue;
                    }
                    let bit = if attr & 0x40 != 0 { p } else { 7 - p };
                    let c = (a >> bit & 1) | (a >> (bit + 8) & 1) << 1 | (b >> bit & 1) << 2 | (b >> (bit + 8) & 1) << 3;
                    if c != 0 {
                        self.sprites[px as usize] = Dot { colour: self.cgram[128 + palette as usize * 16 + c as usize], level: (attr >> 4 & 3) + 1, palette };
                    }
                }
            }
        }
    }

    // MARK: Backgrounds

    /// How many bits a pixel each background has.
    pub fn depth(&self, bg: usize) -> u8 {
        [[2, 2, 2, 2], [4, 4, 2, 0], [4, 4, 0, 0], [8, 4, 0, 0], [8, 2, 0, 0], [4, 2, 0, 0], [4, 0, 0, 0], [8, 7, 0, 0]][self.mode() as usize][bg]
    }

    pub fn map_word(&self, b: &Bg, tx: u16, ty: u16) -> u16 {
        let base = (b.map as u16 & 0xFC) << 8;
        let (wide, tall) = (b.map & 1, b.map & 2);
        let mut a = base + (ty & 31) * 32 + (tx & 31);
        if tx & 32 != 0 && wide != 0 {
            a = a.wrapping_add(0x400);
        }
        if ty & 32 != 0 && tall != 0 {
            a = a.wrapping_add(if wide != 0 { 0x800 } else { 0x400 });
        }
        self.vram[(a & 0x7FFF) as usize]
    }

    /// Draws part of a background's line: 512 across if it's a mode that is.
    fn draw_bg(&self, n: usize, from: usize, to: usize, out: &mut [Dot; 512]) {
        let mode = self.mode();
        let b = self.bg[n];
        let depth = self.depth(n) as u16;
        let wide = matches!(mode, 5 | 6);
        let mosaic = if self.regs[6] >> n & 1 != 0 { (self.regs[6] >> 4) as usize + 1 } else { 1 };
        let mut line = self.line;
        if mosaic > 1 {
            line -= (line.saturating_sub(self.mosaic_from)) % mosaic as u16;
        }
        // (With interlacing, those modes have twice the lines as well.)
        let double = wide && self.regs[0x33] & 1 != 0;
        let line = if double { line * 2 + self.field as u16 } else { line };
        let big = self.regs[5] >> (4 + n) & 1 != 0;
        let (sx, sy) = (if big || wide { 4 } else { 3 }, if big { 4 } else { 3 });
        let tiles = (b.tiles as u16) << 12;
        let offsets = matches!(mode, 2 | 4 | 6);
        let direct = self.regs[0x30] & 1 != 0 && n == 0 && matches!(mode, 3 | 4);
        let base = if mode == 0 { n as u16 * 32 } else { 0 };
        let mut cached = (0xFFFF_FFFF, [0u16; 4], 0u16);
        let scale = if wide { 2 } else { 1 };
        let mut x = from * scale;
        // A mosaic starts from the left, wherever this piece does.
        let size = mosaic * scale;
        x -= x % size;
        while x < to * scale {
            let mut h = b.hofs * scale as u16;
            let mut v = b.vofs;
            if offsets {
                let column = (x / scale) as u16 + (b.hofs & 7);
                if column >= 8 {
                    let c = &self.bg[2];
                    let valid = 0x2000 << n;
                    let hx = column - 8 + (c.hofs & !7);
                    let (cx, cy) = if self.regs[5] & 0x40 != 0 { (4, 4) } else { (3, 3) };
                    let first = self.map_word(c, hx >> cx, c.vofs >> cy);
                    if mode == 4 {
                        if first & valid != 0 {
                            if first & 0x8000 != 0 { v = first } else { h = first & !7 | b.hofs & 7 }
                        }
                    } else {
                        let second = self.map_word(c, hx >> cx, (c.vofs + 8) >> cy);
                        if first & valid != 0 {
                            h = (first & !7 | b.hofs & 7) * scale as u16;
                        }
                        if second & valid != 0 {
                            v = second;
                        }
                    }
                }
            }
            let px = (x as u16).wrapping_add(h);
            let py = line.wrapping_add(v);
            let (tx, ty) = (px >> sx & 63, py >> sy & 63);
            let key = (px as u32 >> 3) << 16 | py as u32;
            if cached.0 != key {
                let w = self.map_word(&b, tx, ty);
                let mut t = w & 0x3FF;
                if (sx == 4) && (px >> 3 & 1 != 0) != (w & 0x4000 != 0) {
                    t += 1;
                }
                if big && (py >> 3 & 1 != 0) != (w & 0x8000 != 0) {
                    t += 16;
                }
                let row = if w & 0x8000 != 0 { 7 - (py & 7) } else { py & 7 };
                let at = tiles.wrapping_add((t & 0x3FF) * depth * 4).wrapping_add(row);
                let mut planes = [0; 4];
                for (i, p) in planes.iter_mut().enumerate().take(depth as usize / 2) {
                    *p = self.vram[(at.wrapping_add(i as u16 * 8) & 0x7FFF) as usize];
                }
                cached = (key, planes, w);
            }
            let (_, planes, w) = cached;
            let bit = if w & 0x4000 != 0 { px & 7 } else { 7 - (px & 7) };
            let c = planes.iter().enumerate().fold(0, |c, (i, p)| c | (p >> bit & 1 | (p >> (bit + 8) & 1) << 1) << (i * 2));
            let mut dot = Dot::default();
            if c != 0 {
                let palette = w >> 10 & 7;
                dot.level = (w >> 13 & 1) as u8 + 1;
                dot.colour = match depth {
                    8 if direct => (c & 7) << 2 | (palette & 1) << 1 | (c & 0x38) << 4 | (palette & 2) << 5 | (c & 0xC0) << 7 | (palette & 4) << 10,
                    8 => self.cgram[c as usize],
                    4 => self.cgram[(palette * 16 + c) as usize],
                    _ => self.cgram[(base + palette * 4 + c) as usize],
                };
            }
            if size == 1 {
                out[x] = dot;
                x += 1;
            } else if size == 2 && scale == 2 {
                out[x] = dot;
                x += 1;
                // (No mosaic, just a wide mode: the next dot's its own.)
                if x & 1 != 0 {
                    let odd = self.wide_dot(&b, x, px.wrapping_add(1), py, &mut cached, sx, big, tiles, depth, base);
                    out[x] = odd;
                    x += 1;
                }
            } else {
                for i in 0..size.min(512 - x) {
                    out[x + i] = dot;
                }
                x += size;
            }
        }
    }
    /// The second dot of a pair, in the 512 wide modes.
    #[allow(clippy::too_many_arguments)]
    fn wide_dot(&self, b: &Bg, _x: usize, px: u16, py: u16, cached: &mut (u32, [u16; 4], u16), sx: u16, big: bool, tiles: u16, depth: u16, base: u16) -> Dot {
        let key = (px as u32 >> 3) << 16 | py as u32;
        if cached.0 != key {
            let w = self.map_word(b, px >> sx & 63, py >> if big { 4 } else { 3 } & 63);
            let mut t = w & 0x3FF;
            if (px >> 3 & 1 != 0) != (w & 0x4000 != 0) {
                t += 1;
            }
            if big && (py >> 3 & 1 != 0) != (w & 0x8000 != 0) {
                t += 16;
            }
            let row = if w & 0x8000 != 0 { 7 - (py & 7) } else { py & 7 };
            let at = tiles.wrapping_add((t & 0x3FF) * depth * 4).wrapping_add(row);
            for i in 0..depth as usize / 2 {
                cached.1[i] = self.vram[(at.wrapping_add(i as u16 * 8) & 0x7FFF) as usize];
            }
            (cached.0, cached.2) = (key, w);
        }
        let w = cached.2;
        let bit = if w & 0x4000 != 0 { px & 7 } else { 7 - (px & 7) };
        let c = (0..depth as usize / 2).fold(0, |c, i| c | (cached.1[i] >> bit & 1 | (cached.1[i] >> (bit + 8) & 1) << 1) << (i * 2));
        if c == 0 {
            return Dot::default();
        }
        let palette = w >> 10 & 7;
        Dot { level: (w >> 13 & 1) as u8 + 1, colour: self.cgram[(palette * if depth == 4 { 16 } else { 4 } + base + c) as usize], palette: 0 }
    }

    /// Mode 7: one background, turned and stretched. The second is the same with its top bit as a priority.
    fn draw_mode7(&self, second: bool, from: usize, to: usize, out: &mut [Dot; 512]) {
        let sel = self.regs[0x1A];
        let clip = |n: i32| if n & 0x2000 != 0 { n | !1023 } else { n & 1023 };
        let bit = if second { 2 } else { 1 };
        let mosaic = if self.regs[6] & bit != 0 { (self.regs[6] >> 4) as i32 + 1 } else { 1 };
        // (Upwards, both go by the first's.)
        let mut line = self.line as i32;
        if self.regs[6] & 1 != 0 {
            line -= (line - self.mosaic_from as i32).max(0) % ((self.regs[6] >> 4) as i32 + 1);
        }
        let y = if sel & 2 != 0 { 255 - line } else { line };
        let [a, b, c, d] = self.m7.map(|v| v as i32);
        let (cx, cy) = (self.m7x as i32, self.m7y as i32);
        let (h, v) = (clip(self.m7hofs as i32 - cx), clip(self.m7vofs as i32 - cy));
        let ox = (a * h & !63) + (b * v & !63) + (b * y & !63) + (cx << 8);
        let oy = (c * h & !63) + (d * v & !63) + (d * y & !63) + (cy << 8);
        let direct = self.regs[0x30] & 1 != 0 && !second;
        for (i, o) in out.iter_mut().enumerate().take(to).skip(from) {
            let i = i as i32 - i as i32 % mosaic;
            let x = if sel & 1 != 0 { 255 - i } else { i };
            let (px, py) = ((ox + a * x) >> 8, (oy + c * x) >> 8);
            let outside = (px | py) & !1023 != 0;
            *o = Dot::default();
            if outside && sel >> 6 == 2 {
                continue;
            }
            let tile = if outside && sel >> 6 == 3 { 0 } else { self.vram[((py >> 3 & 127) * 128 + (px >> 3 & 127)) as usize] & 0xFF };
            let mut c = self.vram[tile as usize * 64 + ((py & 7) * 8 + (px & 7)) as usize] >> 8;
            let mut level = 1;
            if second {
                level = (c >> 7) as u8 + 1;
                c &= 0x7F;
            }
            if c != 0 {
                *o = Dot { colour: if direct { (c & 7) << 2 | (c & 0x38) << 4 | (c & 0xC0) << 7 } else { self.cgram[c as usize] }, level, palette: 0 };
            }
        }
    }

    // MARK: Putting them together

    /// Whether a layer's windows are over this pixel: 0 to 3 the backgrounds, 4 sprites, 5 the colours.
    fn window(&self, layer: usize) -> [bool; 256] {
        let sel = self.regs[0x23 + layer / 2] >> (layer % 2 * 4);
        if sel & 0x0A == 0 {
            return [false; 256];
        }
        let logic = if layer < 4 { self.regs[0x2A] >> (layer * 2) } else { self.regs[0x2B] >> ((layer - 4) * 2) } & 3;
        let [l1, r1, l2, r2] = [0x26, 0x27, 0x28, 0x29].map(|r| self.regs[r] as usize);
        std::array::from_fn(|x| {
            let one = (x >= l1 && x <= r1) != (sel & 1 != 0);
            let two = (x >= l2 && x <= r2) != (sel & 4 != 0);
            match (sel & 2 != 0, sel & 8 != 0) {
                (true, false) => one,
                (false, true) => two,
                _ => match logic { 0 => one | two, 1 => one & two, 2 => one ^ two, _ => one == two },
            }
        })
    }

    fn draw(&mut self, from: usize, to: usize) {
        let row = (self.line as usize - 1) * 2;
        let hires = self.is_hires();
        // (An interlaced frame's drawn in two halves, a field at a time.)
        let rows = if self.interlaced { row + self.field as usize..row + self.field as usize + 1 } else { row..row + 2 };
        if self.forced_blank() || self.regs[0] & 15 == 0 {
            for r in rows {
                self.screen[r * WIDE + from * 2..r * WIDE + to * 2].fill(0xFF00_0000);
            }
            return;
        }
        self.hires |= hires;
        let mode = self.mode();
        let backdrop = self.cgram[0];
        let mut main = [Px { colour: backdrop, near: 0, layer: 5, mixes: false }; 256];
        let mut sub = [Px { colour: self.fixed, near: 0, layer: 5, mixes: false }; 256];
        // How near each is, back to front. Sprites have four, and a background two.
        let bg3_high = mode == 1 && self.regs[5] & 8 != 0;
        let near: [[u8; 2]; 4] = match mode {
            0 => [[8, 11], [7, 10], [2, 5], [1, 4]],
            1 => [[7, 10], [6, 9], [1, if bg3_high { 12 } else { 3 }], [0, 0]],
            7 => [[3, 3], [1, 5], [0, 0], [0, 0]],
            _ => [[3, 7], [1, 5], [0, 0], [0, 0]],
        };
        let sprite: [u8; 4] = match mode { 0 => [3, 6, 9, 12], 1 => [2, 5, 8, 11], _ => [2, 4, 6, 8] };
        let (tm, ts, tmw, tsw) = (self.regs[0x2C], self.regs[0x2D], self.regs[0x2E], self.regs[0x2F]);
        let mut dots = [Dot::default(); 512];
        for n in 0..5 {
            let bit = 1u8 << n;
            if (tm | ts) & bit == 0 || self.hidden & bit != 0 {
                continue;
            }
            let mut wide = false;
            if n == 4 {
                dots[from..to].copy_from_slice(&self.sprites[from..to]);
            } else if mode == 7 {
                if n > 1 || n == 1 && self.regs[0x33] & 0x40 == 0 {
                    continue;
                }
                self.draw_mode7(n == 1, from, to, &mut dots);
            } else {
                if self.depth(n) == 0 {
                    continue;
                }
                wide = matches!(mode, 5 | 6);
                self.draw_bg(n, from, to, &mut dots);
            }
            let w = if (tmw | tsw) & bit != 0 { self.window(n) } else { [false; 256] };
            let put = |to: &mut Px, d: Dot| {
                if d.level != 0 {
                    let z = if n == 4 { sprite[d.level as usize - 1] } else { near[n][d.level as usize - 1] };
                    if z > to.near {
                        *to = Px { colour: d.colour, near: z, layer: n as u8, mixes: n != 4 || d.palette >= 4 };
                    }
                }
            };
            for x in from..to {
                let (l, r) = if wide { (dots[x * 2], dots[x * 2 + 1]) } else { (dots[x], dots[x]) };
                if tm & bit != 0 && !(tmw & bit != 0 && w[x]) {
                    put(&mut main[x], r);
                }
                if ts & bit != 0 && !(tsw & bit != 0 && w[x]) {
                    put(&mut sub[x], l);
                }
            }
        }
        let (cgw, math) = (self.regs[0x30], self.regs[0x31]);
        let w = self.window(5);
        let region = |how: u8, inside: bool| match how { 0 => false, 1 => !inside, 2 => inside, _ => true };
        let use_sub = cgw & 2 != 0;
        let light = self.levels[(self.regs[0] & 15) as usize];
        let show = |c: u16| 0xFF00_0000 | (light[(c >> 10 & 31) as usize] as u32) << 16 | (light[(c >> 5 & 31) as usize] as u32) << 8 | light[(c & 31) as usize] as u32;
        let rows: Vec<usize> = rows.collect();
        for x in from..to {
            let (m, s) = (main[x], sub[x]);
            let black = region(cgw >> 6 & 3, w[x]);
            let no_maths = region(cgw >> 4 & 3, w[x]);
            let mut c = if black { 0 } else { m.colour };
            let does = |p: &Px| math >> p.layer & 1 != 0 && (p.layer != 4 || p.mixes);
            if !no_maths && does(&m) {
                let other = if use_sub { s.colour } else { self.fixed };
                let half = math & 0x40 != 0 && !black && !(use_sub && s.layer == 5);
                c = mix(c, other, math & 0x80 != 0, half);
            }
            let mut left = c;
            if hires {
                left = if s.layer == 5 { backdrop } else { s.colour };
                if does(&s) {
                    left = mix(left, if use_sub { m.colour } else { self.fixed }, math & 0x80 != 0, math & 0x40 != 0);
                }
            }
            let (l, r) = (show(left), show(c));
            for y in &rows {
                self.screen[y * WIDE + x * 2] = l;
                self.screen[y * WIDE + x * 2 + 1] = r;
            }
        }
    }

    /// The colours as they're shown, for looking at: RGBA, a byte each.
    pub fn rgb(c: u16) -> u32 {
        let f = |v: u16| { let v = (v & 31) as u32; v << 3 | v >> 2 };
        0xFF00_0000 | f(c >> 10) << 16 | f(c >> 5) << 8 | f(c)
    }
}

/// Adds or takes away one colour from another.
fn mix(a: u16, b: u16, subtract: bool, half: bool) -> u16 {
    [0, 5, 10].iter().fold(0, |o, at| {
        let (x, y) = ((a >> at & 31) as i16, (b >> at & 31) as i16);
        let v = if subtract { (x - y).max(0) } else { x + y };
        let v = if half { v >> 1 } else { v }.min(31);
        o | (v as u16) << at
    })
}

impl Sync for Ppu {
    fn sync(&mut self, s: &mut State) {
        self.vram.sync(s);
        self.cgram.sync(s);
        s.bytes(&mut self.oam);
        s.bytes(&mut self.regs);
        self.bg.sync(s);
        self.m7.sync(s);
        sync_all!(s, self, m7x, m7y, m7hofs, m7vofs, m7_latch, scroll_latch, scroll_fine, vram_at, vram_ahead, cg_at, cg_high, cg_latch, oam_at, oam_reload, oam_latch, fixed, mosaic_from);
        sync_all!(s, self, h_latch, v_latch, h_high, v_high, latched, range_over, time_over, open1, open2, field, interlaced, pal, line, drawn, blank, hires);
        if s.loading() {
            // (Drawn again if the line's part done.)
            self.oam_at &= 0x3FF;
            self.sprites_for = 0xFFFF;
        }
    }
}
