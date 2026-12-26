//! The SuperFX (GSU): the processor on Star Fox's and Yoshi's Island's
//! cartridges, which draws into the cartridge's memory a pixel at a time.

use crate::state::{State, Sync};
use crate::sync_fields;

const Z: u16 = 1 << 1;
const CY: u16 = 1 << 2;
const S: u16 = 1 << 3;
const OV: u16 = 1 << 4;
const G: u16 = 1 << 5;
const ALT1: u16 = 1 << 8;
const ALT2: u16 = 1 << 9;
const B: u16 = 1 << 12;
const IRQ: u16 = 1 << 15;

#[derive(Clone, Copy, Default)]
struct Pixels {
    offset: u16,
    pending: u8,
    data: [u8; 8],
}
sync_fields!(Pixels { offset, pending, data });

pub struct Gsu {
    pub r: [u16; 16],
    pub sfr: u16,
    pub pbr: u8,
    pub rombr: u8,
    pub rambr: u8,
    pub cbr: u16,
    pub scbr: u8,
    pub scmr: u8,
    pub cfgr: u8,
    pub clsr: u8,
    colour: u8,
    por: u8,
    from: u8,
    to: u8,
    pipe: u8,
    /// R14 or R15 were set, by the instruction that's running.
    set14: bool,
    set15: bool,
    rom_byte: u8,
    rom_ready: u64,
    ram_ready: u64,
    ram_at: u16,
    cache: [u8; 512],
    valid: u32,
    pixels: [Pixels; 2],
    pub now: u64,
    pub instructions: u64,
}

impl Default for Gsu {
    fn default() -> Self {
        Gsu {
            r: [0; 16], sfr: 0, pbr: 0, rombr: 0, rambr: 0, cbr: 0, scbr: 0, scmr: 0, cfgr: 0, clsr: 0, colour: 0, por: 0, from: 0, to: 0, pipe: 1, set14: false, set15: false,
            rom_byte: 0, rom_ready: 0, ram_ready: 0, ram_at: 0, cache: [0; 512], valid: 0, pixels: Default::default(), now: 0, instructions: 0,
        }
    }
}
impl Sync for Gsu {
    fn sync(&mut self, s: &mut State) {
        self.r.sync(s);
        self.sfr.sync(s);
        for v in [&mut self.pbr, &mut self.rombr, &mut self.rambr, &mut self.scbr, &mut self.scmr, &mut self.cfgr, &mut self.clsr, &mut self.colour, &mut self.por, &mut self.from, &mut self.to, &mut self.pipe, &mut self.rom_byte] {
            v.sync(s);
        }
        self.cbr.sync(s);
        self.set14.sync(s);
        self.set15.sync(s);
        self.rom_ready.sync(s);
        self.ram_ready.sync(s);
        self.ram_at.sync(s);
        s.bytes(&mut self.cache);
        self.valid.sync(s);
        self.pixels.sync(s);
        self.now.sync(s);
        self.instructions.sync(s);
        self.from &= 15;
        self.to &= 15;
    }
}

/// The cartridge's memory.
pub struct Mem<'a> {
    pub rom: &'a [u8],
    pub ram: &'a mut [u8],
}
impl Mem<'_> {
    fn read(&self, bank: u8, a: u16) -> u8 {
        let rom = |at: usize| if self.rom.is_empty() { 0 } else { self.rom[at % self.rom.len()] };
        match bank & 0x7F {
            b @ 0..=0x3F => rom((b as usize) << 15 | a as usize & 0x7FFF),
            b @ 0x40..=0x5F => rom((b as usize & 0x1F) << 16 | a as usize),
            b @ 0x70..=0x71 if !self.ram.is_empty() => self.ram[((b as usize & 1) << 16 | a as usize) & (self.ram.len() - 1)],
            _ => 0,
        }
    }
    fn write(&mut self, bank: u8, a: u16, v: u8) {
        if bank & 0x7E == 0x70 && !self.ram.is_empty() {
            let i = ((bank as usize & 1) << 16 | a as usize) & (self.ram.len() - 1);
            self.ram[i] = v;
        }
    }
}

impl Gsu {
    pub fn running(&self) -> bool {
        self.sfr & G != 0
    }
    pub fn irq(&self) -> bool {
        self.sfr & IRQ != 0
    }
    /// Whether it has the ROM to itself just now, and the RAM.
    pub fn has_rom(&self) -> bool {
        self.running() && self.scmr & 0x10 != 0
    }
    pub fn has_ram(&self) -> bool {
        self.running() && self.scmr & 8 != 0
    }

    // MARK: From the console's side: $3000 to $34FF

    pub fn peek(&self, a: u16) -> u8 {
        match a & 0x3FF {
            i @ 0..=0x1F => self.r[i as usize / 2].to_le_bytes()[(i & 1) as usize],
            0x30 => self.sfr as u8,
            0x31 => (self.sfr >> 8) as u8,
            0x34 => self.pbr,
            0x36 => self.rombr,
            0x3B => 4,
            0x3C => self.rambr,
            0x3E => self.cbr as u8,
            0x3F => (self.cbr >> 8) as u8,
            i @ 0x100..=0x2FF => self.cache[(i as usize - 0x100 + self.cbr as usize) & 511],
            _ => 0,
        }
    }
    pub fn read(&mut self, a: u16) -> u8 {
        let v = self.peek(a);
        if a & 0x3FF == 0x31 {
            self.sfr &= !IRQ;
        }
        v
    }
    pub fn write(&mut self, a: u16, v: u8, m: &Mem) {
        match a & 0x3FF {
            i @ 0..=0x1F => {
                let r = &mut self.r[i as usize / 2];
                *r = if i & 1 == 0 { *r & 0xFF00 | v as u16 } else { *r & 0xFF | (v as u16) << 8 };
                if i / 2 == 14 {
                    self.fetch_rom(m);
                }
                if i == 0x1F {
                    self.sfr |= G;
                }
            }
            0x30 => {
                let was = self.running();
                self.sfr = self.sfr & 0xFF00 | v as u16;
                if was && !self.running() {
                    self.cbr = 0;
                    self.valid = 0;
                }
            }
            0x31 => self.sfr = self.sfr & 0xFF | (v as u16) << 8,
            0x34 => {
                self.pbr = v & 0x7F;
                self.valid = 0;
            }
            0x37 => self.cfgr = v,
            0x38 => self.scbr = v,
            0x39 => self.clsr = v & 1,
            0x3A => self.scmr = v,
            i @ 0x100..=0x2FF => {
                let at = (i as usize - 0x100 + self.cbr as usize) & 511;
                self.cache[at] = v;
                if at & 15 == 15 {
                    self.valid |= 1 << (at >> 4);
                }
            }
            _ => {}
        }
    }

    /// Runs until it's caught up, or stopped.
    pub fn run_to(&mut self, now: u64, m: &mut Mem) {
        while self.now < now {
            // (Without the ROM, it waits, unless what it needs is in its cache.)
            let cached = self.r[15].wrapping_sub(self.cbr) < 512 && self.valid >> (self.r[15].wrapping_sub(self.cbr) >> 4) & 1 != 0;
            if !self.running() || self.scmr & 0x10 == 0 && self.pbr < 0x60 && !cached {
                self.now = now;
                return;
            }
            self.step(m);
        }
    }

    // MARK: Inside

    fn wait(&mut self, fast: u64, slow: u64) {
        self.now += if self.clsr != 0 { fast } else { slow };
    }
    fn fetch(&mut self, a: u16, m: &Mem) -> u8 {
        let off = a.wrapping_sub(self.cbr);
        if off < 512 {
            let line = off >> 4;
            if self.valid >> line & 1 == 0 {
                let from = (off & !15) as usize;
                for i in 0..16 {
                    self.wait(5, 6);
                    self.cache[from + i] = m.read(self.pbr, (self.cbr.wrapping_add(from as u16) & !15) + i as u16);
                }
                self.valid |= 1 << line;
            } else {
                self.wait(1, 2);
            }
            return self.cache[off as usize];
        }
        self.now = self.now.max(if self.pbr < 0x60 { self.rom_ready } else { self.ram_ready });
        self.wait(5, 6);
        m.read(self.pbr, a)
    }
    /// The next byte of the program, and one more's read behind it.
    fn next(&mut self, m: &Mem) -> u8 {
        let v = self.pipe;
        self.r[15] = self.r[15].wrapping_add(1);
        self.pipe = self.fetch(self.r[15], m);
        self.set15 = false;
        v
    }
    fn next16(&mut self, m: &Mem) -> u16 {
        let l = self.next(m) as u16;
        l | (self.next(m) as u16) << 8
    }
    fn fetch_rom(&mut self, m: &Mem) {
        self.rom_byte = m.read(self.rombr, self.r[14]);
        self.rom_ready = self.now + if self.clsr != 0 { 5 } else { 6 };
    }
    fn rom_data(&mut self) -> u8 {
        self.now = self.now.max(self.rom_ready);
        self.rom_byte
    }
    fn ram_read(&mut self, a: u16, m: &Mem) -> u8 {
        self.now = self.now.max(self.ram_ready);
        self.wait(5, 6);
        m.read(0x70 | self.rambr, a)
    }
    fn ram_write(&mut self, a: u16, v: u8, m: &mut Mem) {
        self.now = self.now.max(self.ram_ready);
        self.ram_ready = self.now + if self.clsr != 0 { 5 } else { 6 };
        m.write(0x70 | self.rambr, a, v);
    }
    fn set(&mut self, n: u8, v: u16) {
        self.r[n as usize] = v;
        match n {
            14 => self.set14 = true,
            15 => self.set15 = true,
            _ => {}
        }
    }
    fn src(&self) -> u16 {
        self.r[self.from as usize]
    }
    fn dst(&mut self, v: u16) {
        self.set(self.to, v);
    }
    fn flag(&mut self, f: u16, on: bool) {
        self.sfr = if on { self.sfr | f } else { self.sfr & !f };
    }
    fn sz(&mut self, v: u16) {
        self.flag(S, v & 0x8000 != 0);
        self.flag(Z, v == 0);
    }
    fn result(&mut self, v: u16) {
        self.dst(v);
        self.sz(v);
    }

    // MARK: Drawing

    /// Where a pixel's character is, and its row.
    fn character(&self, x: u8, y: u8) -> (usize, u32) {
        let (x, y) = (x as usize, y as usize);
        let height = if self.por & 0x10 != 0 { 3 } else { self.scmr >> 4 & 2 | self.scmr >> 2 & 1 };
        let n = match height {
            0 => ((x & 0xF8) << 1) + ((y & 0xF8) >> 3),
            1 => ((x & 0xF8) << 1) + ((x & 0xF8) >> 1) + ((y & 0xF8) >> 3),
            2 => ((x & 0xF8) << 1) + (x & 0xF8) + ((y & 0xF8) >> 3),
            _ => ((y & 0x80) << 2) + ((x & 0x80) << 1) + ((y & 0x78) << 1) + ((x & 0x78) >> 3),
        };
        let depth = [2, 4, 4, 8][(self.scmr & 3) as usize];
        (n * depth as usize * 8 + ((self.scbr as usize) << 10) + (y & 7) * 2, depth)
    }
    fn draw_at(&mut self, at: usize, plane: u32, m: &mut Mem, write: Option<u8>) -> u8 {
        self.wait(5, 6);
        let a = at + ((plane as usize >> 1) << 4) + (plane as usize & 1);
        if m.ram.is_empty() {
            return 0;
        }
        let i = a & (m.ram.len() - 1);
        if let Some(v) = write {
            m.ram[i] = v;
        }
        m.ram[i]
    }
    fn flush(&mut self, which: usize, m: &mut Mem) {
        let p = self.pixels[which];
        if p.pending == 0 {
            return;
        }
        let (at, depth) = self.character((p.offset << 3) as u8, (p.offset >> 5) as u8);
        for n in 0..depth {
            let mut v = (0..8).fold(0, |v, x| v | (p.data[x] >> n & 1) << x);
            if p.pending != 0xFF {
                v = v & p.pending | self.draw_at(at, n, m, None) & !p.pending;
            }
            self.draw_at(at, n, m, Some(v));
        }
        self.pixels[which].pending = 0;
    }
    fn turn_over(&mut self, m: &mut Mem) {
        self.flush(1, m);
        self.pixels[1] = self.pixels[0];
        self.pixels[0].pending = 0;
    }
    fn plot(&mut self, x: u8, y: u8, m: &mut Mem) {
        let deep = self.scmr & 3 == 3;
        if self.por & 1 == 0 {
            let seen = if deep && self.por & 8 == 0 { self.colour } else { self.colour & 15 };
            if seen == 0 {
                return;
            }
        }
        let mut c = self.colour;
        if self.por & 2 != 0 && !deep {
            if (x ^ y) & 1 != 0 {
                c >>= 4;
            }
            c &= 15;
        }
        let offset = (y as u16) << 5 | x as u16 >> 3;
        if offset != self.pixels[0].offset {
            self.turn_over(m);
            self.pixels[0].offset = offset;
        }
        let bit = (x & 7 ^ 7) as usize;
        self.pixels[0].data[bit] = c;
        self.pixels[0].pending |= 1 << bit;
        if self.pixels[0].pending == 0xFF {
            self.turn_over(m);
        }
    }
    fn read_pixel(&mut self, x: u8, y: u8, m: &mut Mem) -> u16 {
        self.flush(1, m);
        self.flush(0, m);
        let (at, depth) = self.character(x, y);
        let bit = x & 7 ^ 7;
        (0..depth).fold(0, |v, n| v | ((self.draw_at(at, n, m, None) >> bit & 1) as u16) << n)
    }
    fn set_colour(&mut self, v: u8) {
        self.colour = if self.por & 4 != 0 { self.colour & 0xF0 | v >> 4 } else if self.por & 8 != 0 { self.colour & 0xF0 | v & 15 } else { v };
    }

    // MARK: Instructions

    pub fn step(&mut self, m: &mut Mem) {
        self.instructions += 1;
        let op = self.pipe;
        self.pipe = self.fetch(self.r[15], m);
        self.set15 = false;
        self.execute(op, m);
        if std::mem::take(&mut self.set14) {
            self.fetch_rom(m);
        }
        if !std::mem::take(&mut self.set15) {
            self.r[15] = self.r[15].wrapping_add(1);
        }
    }

    fn execute(&mut self, op: u8, m: &mut Mem) {
        let n = op & 15;
        let (alt1, alt2) = (self.sfr & ALT1 != 0, self.sfr & ALT2 != 0);
        let s = self.src();
        // (Some of these only change what the next does.)
        match op {
            0x05..=0x0F => {
                let off = self.next(m) as i8;
                let f = |b: u16| self.sfr & b != 0;
                let take = match op {
                    0x05 => true,
                    0x06 => f(S) == f(OV),
                    0x07 => f(S) != f(OV),
                    0x08 => !f(Z),
                    0x09 => f(Z),
                    0x0A => !f(S),
                    0x0B => f(S),
                    0x0C => !f(CY),
                    0x0D => f(CY),
                    0x0E => !f(OV),
                    _ => f(OV),
                };
                if take {
                    self.set(15, self.r[15].wrapping_add(off as u16));
                }
                return;
            }
            0x10..=0x1F if self.sfr & B == 0 => {
                self.to = n;
                return;
            }
            0x20..=0x2F => {
                (self.from, self.to) = (n, n);
                self.sfr |= B;
                return;
            }
            0x3D..=0x3F => {
                self.sfr &= !B;
                self.sfr |= if op == 0x3D { ALT1 } else if op == 0x3E { ALT2 } else { ALT1 | ALT2 };
                return;
            }
            0xB0..=0xBF if self.sfr & B == 0 => {
                self.from = n;
                return;
            }
            _ => {}
        }
        match op {
            0x00 => {
                if self.cfgr & 0x80 == 0 {
                    self.sfr |= IRQ;
                }
                self.sfr &= !G;
                self.pipe = 1;
            }
            0x01 => {}
            0x02 => {
                if self.cbr != self.r[15] & !15 {
                    self.cbr = self.r[15] & !15;
                    self.valid = 0;
                }
            }
            0x03 => {
                self.flag(CY, s & 1 != 0);
                self.result(s >> 1);
            }
            0x04 => {
                let r = s << 1 | (self.sfr & CY != 0) as u16;
                self.flag(CY, s & 0x8000 != 0);
                self.result(r);
            }
            0x10..=0x1F => self.set(n, s),
            0xB0..=0xBF => {
                let v = self.r[n as usize];
                self.flag(OV, v & 0x80 != 0);
                self.result(v);
            }
            0x30..=0x3B => {
                self.ram_at = self.r[n as usize];
                self.ram_write(self.ram_at, s as u8, m);
                if !alt1 {
                    self.ram_write(self.ram_at ^ 1, (s >> 8) as u8, m);
                }
            }
            0x3C => {
                let v = self.r[12].wrapping_sub(1);
                self.r[12] = v;
                self.sz(v);
                if v != 0 {
                    self.set(15, self.r[13]);
                }
            }
            0x40..=0x4B => {
                self.ram_at = self.r[n as usize];
                let mut v = self.ram_read(self.ram_at, m) as u16;
                if !alt1 {
                    v |= (self.ram_read(self.ram_at ^ 1, m) as u16) << 8;
                }
                self.dst(v);
            }
            0x4C => {
                if alt1 {
                    let v = self.read_pixel(self.r[1] as u8, self.r[2] as u8, m);
                    self.result(v);
                } else {
                    self.plot(self.r[1] as u8, self.r[2] as u8, m);
                    self.r[1] = self.r[1].wrapping_add(1);
                }
            }
            0x4D => self.result(s.rotate_left(8)),
            0x4E => {
                if alt1 { self.por = s as u8 & 0x1F } else { self.set_colour(s as u8) }
            }
            0x4F => self.result(!s),
            0x50..=0x5F => {
                let v = if alt2 { n as u16 } else { self.r[n as usize] };
                let r = s as u32 + v as u32 + (alt1 && self.sfr & CY != 0) as u32;
                self.flag(OV, !(s ^ v) & (v ^ r as u16) & 0x8000 != 0);
                self.flag(CY, r > 0xFFFF);
                self.result(r as u16);
            }
            0x60..=0x6F => {
                let v = if alt2 && !alt1 { n as u16 } else { self.r[n as usize] };
                let r = s as i32 - v as i32 - (alt1 && !alt2 && self.sfr & CY == 0) as i32;
                self.flag(OV, (s ^ v) & (s ^ r as u16) & 0x8000 != 0);
                self.flag(CY, r >= 0);
                self.sz(r as u16);
                if !(alt1 && alt2) {
                    self.dst(r as u16);
                }
            }
            0x70 => {
                let v = self.r[7] & 0xFF00 | self.r[8] >> 8;
                self.dst(v);
                self.flag(OV, v & 0xC0C0 != 0);
                self.flag(S, v & 0x8080 != 0);
                self.flag(CY, v & 0xE0E0 != 0);
                self.flag(Z, v & 0xF0F0 != 0);
            }
            0x71..=0x7F => {
                let v = if alt2 { n as u16 } else { self.r[n as usize] };
                self.result(s & if alt1 { !v } else { v });
            }
            0x80..=0x8F => {
                let v = if alt2 { n as u16 } else { self.r[n as usize] };
                let r = if alt1 { (s & 0xFF) * (v & 0xFF) } else { (s as i8 as i16 * v as i8 as i16) as u16 };
                self.result(r);
                if self.cfgr & 0x20 == 0 {
                    self.wait(1, 2);
                }
            }
            0x90 => {
                self.ram_write(self.ram_at, s as u8, m);
                self.ram_write(self.ram_at ^ 1, (s >> 8) as u8, m);
            }
            0x91..=0x94 => self.r[11] = self.r[15].wrapping_add(n as u16),
            0x95 => self.result(s as i8 as u16),
            0x96 => {
                self.flag(CY, s & 1 != 0);
                self.result(if alt1 && s == 0xFFFF { 0 } else { (s as i16 >> 1) as u16 });
            }
            0x97 => {
                let r = s >> 1 | ((self.sfr & CY != 0) as u16) << 15;
                self.flag(CY, s & 1 != 0);
                self.result(r);
            }
            0x98..=0x9D => {
                let v = self.r[n as usize];
                if alt1 {
                    self.pbr = v as u8 & 0x7F;
                    self.set(15, s);
                    self.cbr = s & !15;
                    self.valid = 0;
                } else {
                    self.set(15, v);
                }
            }
            0x9E | 0xC0 => {
                let v = if op == 0x9E { s & 0xFF } else { s >> 8 };
                self.dst(v);
                self.flag(S, v & 0x80 != 0);
                self.flag(Z, v == 0);
            }
            0x9F => {
                let r = s as i16 as i32 * self.r[6] as i16 as i32;
                if alt1 {
                    self.r[4] = r as u16;
                }
                self.result((r >> 16) as u16);
                self.flag(CY, r & 0x8000 != 0);
                if self.cfgr & 0x20 != 0 { self.wait(3, 6) } else { self.wait(7, 14) }
            }
            0xA0..=0xAF => {
                if alt1 {
                    self.ram_at = (self.next(m) as u16) << 1;
                    let l = self.ram_read(self.ram_at, m) as u16;
                    let v = l | (self.ram_read(self.ram_at ^ 1, m) as u16) << 8;
                    self.set(n, v);
                } else if alt2 {
                    self.ram_at = (self.next(m) as u16) << 1;
                    let v = self.r[n as usize];
                    self.ram_write(self.ram_at, v as u8, m);
                    self.ram_write(self.ram_at ^ 1, (v >> 8) as u8, m);
                } else {
                    let v = self.next(m) as i8 as u16;
                    self.set(n, v);
                }
            }
            0xC1..=0xCF => {
                let v = if alt2 { n as u16 } else { self.r[n as usize] };
                self.result(if alt1 { s ^ v } else { s | v });
            }
            0xD0..=0xDE | 0xE0..=0xEE => {
                let v = self.r[n as usize].wrapping_add(if op < 0xE0 { 1 } else { 0xFFFF });
                self.set(n, v);
                self.sz(v);
            }
            0xDF => match (alt1, alt2) {
                (false, true) => {
                    self.now = self.now.max(self.ram_ready);
                    self.rambr = s as u8 & 1;
                }
                (true, true) => {
                    self.now = self.now.max(self.rom_ready);
                    self.rombr = s as u8 & 0x7F;
                }
                _ => {
                    let v = self.rom_data();
                    self.set_colour(v);
                }
            },
            0xEF => {
                let v = self.rom_data() as u16;
                let v = match (alt1, alt2) { (false, false) => v, (true, false) => v << 8 | s & 0xFF, (false, true) => s & 0xFF00 | v, _ => v as i8 as u16 };
                self.dst(v);
            }
            _ => {
                // IWT, LM and SM
                if alt1 {
                    self.ram_at = self.next16(m);
                    let l = self.ram_read(self.ram_at, m) as u16;
                    let v = l | (self.ram_read(self.ram_at ^ 1, m) as u16) << 8;
                    self.set(n, v);
                } else if alt2 {
                    self.ram_at = self.next16(m);
                    let v = self.r[n as usize];
                    self.ram_write(self.ram_at, v as u8, m);
                    self.ram_write(self.ram_at ^ 1, (v >> 8) as u8, m);
                } else {
                    let v = self.next16(m);
                    self.set(n, v);
                }
            }
        }
        self.sfr &= !(ALT1 | ALT2 | B);
        (self.from, self.to) = (0, 0);
    }
}
