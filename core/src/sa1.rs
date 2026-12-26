//! The SA-1: a second, faster 65816 on the cartridge, with its own memory,
//! sums, timer and ways of moving pictures about. Super Mario RPG has one.

use crate::cpu::{self, Cpu, IRQ, NMI};
use crate::state::{State, Sync};

pub struct Sa1 {
    pub cpu: Cpu,
    pub io: Io,
}

/// Everything but its processor.
pub struct Io {
    /// $2200 to $225F, as written.
    pub regs: [u8; 0x60],
    pub iram: Box<[u8; 0x800]>,
    /// What each side's asking the other: the console's IRQ and NMI to it, its own timer and DMA; and its IRQs to the console.
    pub to_sa1: u8,
    pub to_cpu: u8,
    result: u64,
    over: bool,
    now: u64,
    h: u32,
    v: u32,
    pub vlines: u32,
    /// Converting pictures as the console's DMA reads them.
    pub converting: bool,
    cc2_line: u8,
    data_at: u32,
    data_bit: u8,
}

impl Default for Sa1 {
    fn default() -> Self {
        let mut regs = [0; 0x60];
        regs[0] = 0x20;
        regs[0x20..0x24].copy_from_slice(&[0, 1, 2, 3]);
        Sa1 {
            cpu: Cpu::default(),
            io: Io { regs, iram: Box::new([0; 0x800]), to_sa1: 0, to_cpu: 0, result: 0, over: false, now: 0, h: 0, v: 0, vlines: 262, converting: false, cc2_line: 0, data_at: 0, data_bit: 0 },
        }
    }
}
impl Sync for Sa1 {
    fn sync(&mut self, s: &mut State) {
        self.cpu.sync(s);
        let i = &mut self.io;
        s.bytes(&mut i.regs);
        s.bytes(&mut i.iram[..]);
        i.to_sa1.sync(s);
        i.to_cpu.sync(s);
        i.result.sync(s);
        i.over.sync(s);
        i.now.sync(s);
        i.h.sync(s);
        i.v.sync(s);
        i.vlines.sync(s);
        i.converting.sync(s);
        i.cc2_line.sync(s);
        i.data_at.sync(s);
        i.data_bit.sync(s);
    }
}

pub struct Mem<'a> {
    pub rom: &'a [u8],
    pub ram: &'a mut [u8],
}

/// Where a ROM address goes, by the banks it's set to.
pub fn rom_place(regs: &[u8], bank: u8, a: u16) -> usize {
    if bank >= 0xC0 {
        let block = regs[0x20 + (bank >> 4 & 3) as usize] & 7;
        return (block as usize) << 20 | (bank as usize & 15) << 16 | a as usize;
    }
    let which = (bank >> 5 & 1 | bank >> 6 & 2) as usize;
    let r = regs[0x20 + which];
    let block = if r & 0x80 != 0 { r & 7 } else { which as u8 };
    (block as usize) << 20 | (bank as usize & 0x1F) << 15 | a as usize & 0x7FFF
}

struct Bus<'a, 'b> {
    io: &'a mut Io,
    m: &'a mut Mem<'b>,
}

impl Io {
    fn word(&self, r: usize) -> u16 {
        self.regs[r] as u16 | (self.regs[r + 1] as u16) << 8
    }
    fn long(&self, r: usize) -> u32 {
        self.word(r) as u32 | (self.regs[r + 2] as u32) << 16
    }
    fn lines(&self) -> u8 {
        let on = self.to_sa1 & self.regs[0x0A];
        (if on & 0x10 != 0 { NMI } else { 0 }) | if on & 0xE0 != 0 { IRQ } else { 0 }
    }
    /// Whether it's asking for the console's attention.
    pub fn irq(&self) -> bool {
        self.to_cpu & self.regs[1] & 0xA0 != 0
    }
    fn tick(&mut self, clocks: u32) {
        self.now += clocks as u64;
        let mode = self.regs[0x10];
        for _ in 0..clocks / 2 {
            self.h += 2;
            if mode & 0x80 == 0 {
                if self.h >= 1364 {
                    self.h = 0;
                    self.v += 1;
                    if self.v >= self.vlines {
                        self.v = 0;
                    }
                }
            } else {
                self.v += self.h >> 11;
                self.h &= 0x7FF;
                self.v &= 0x1FF;
            }
            if mode & 3 != 0 {
                let (h, v) = ((self.word(0x12) & 0x1FF) as u32 * 4, (self.word(0x14) & 0x1FF) as u32);
                if match mode & 3 { 1 => self.h == h, 2 => self.v == v && self.h == 0, _ => self.h == h && self.v == v } {
                    self.to_sa1 |= 0x40;
                }
            }
        }
    }

    // MARK: Registers

    pub fn read(&mut self, a: u16, m: &Mem) -> u8 {
        match a {
            0x2300 => self.to_cpu & 0xA0 | self.regs[9] & 0x5F,
            0x2301 => self.to_sa1 & 0xF0 | self.regs[0] & 15,
            0x2302 => (self.h >> 2) as u8,
            0x2303 => (self.h >> 10) as u8,
            0x2304 => self.v as u8,
            0x2305 => (self.v >> 8) as u8,
            0x2306..=0x230A => (self.result >> ((a - 0x2306) * 8)) as u8,
            0x230B => (self.over as u8) << 7,
            0x230C | 0x230D => {
                let b = (0..3).fold(0u32, |v, i| v | (self.see(self.data_at + i, m) as u32) << (8 * i));
                let v = b >> self.data_bit;
                if a == 0x230C {
                    return v as u8;
                }
                if self.regs[0x58] & 0x80 != 0 {
                    self.next_data();
                }
                (v >> 8) as u8
            }
            0x230E => 0x23,
            _ => 0,
        }
    }
    fn next_data(&mut self) {
        let n = self.regs[0x58] & 15;
        self.data_bit += if n == 0 { 16 } else { n };
        self.data_at = self.data_at.wrapping_add((self.data_bit >> 3) as u32) & 0xFF_FFFF;
        self.data_bit &= 7;
    }
    /// What the variable-length reader and DMA see.
    fn see(&self, a: u32, m: &Mem) -> u8 {
        let (bank, off) = ((a >> 16) as u8, a as u16);
        match bank {
            0x40..=0x4F => ram(m, a as usize & 0xF_FFFF),
            0x00..=0x3F | 0x80..=0xBF if off < 0x8000 => match off {
                0..=0x7FF | 0x3000..=0x37FF => self.iram[off as usize & 0x7FF],
                0x6000..=0x7FFF => ram(m, off as usize & 0x1FFF),
                _ => 0,
            },
            0x40..=0x7F => 0,
            _ => rom(m, rom_place(&self.regs, bank, off)),
        }
    }

    pub fn write(&mut self, a: u16, v: u8, m: &mut Mem, cpu: Option<&mut Cpu>) {
        let r = a as usize - 0x2200;
        if r >= self.regs.len() {
            return;
        }
        let was = std::mem::replace(&mut self.regs[r], v);
        match a {
            0x2200 => {
                self.to_sa1 |= v & 0x90;
                if let (Some(c), true) = (cpu, was & 0x20 != 0 && v & 0x20 == 0) {
                    *c = Cpu::default();
                    c.pc = self.word(3);
                }
            }
            0x2202 => self.to_cpu &= !(v & 0xA0),
            0x2209 => self.to_cpu |= v & 0x80,
            0x220B => self.to_sa1 &= !(v & 0xF0),
            0x2211 => (self.h, self.v) = (0, 0),
            0x2230 if v & 0x80 == 0 => self.cc2_line = 0,
            0x2231 if v & 0x80 != 0 => self.converting = false,
            0x2236 | 0x2237 => {
                let d = self.regs[0x30];
                if d & 0x80 != 0 {
                    if d & 0x20 == 0 && (d & 4 != 0) == (a == 0x2237) {
                        self.copy(m);
                    } else if d & 0x30 == 0x30 && a == 0x2236 {
                        self.converting = true;
                        self.to_cpu |= 0x20;
                    }
                }
            }
            0x2247 | 0x224F if self.regs[0x30] & 0xB0 == 0xA0 => self.convert_line(),
            0x2250 if v & 2 != 0 => self.result = 0,
            0x2254 => self.sum(),
            0x2258 if v & 0x80 == 0 => self.next_data(),
            0x2259..=0x225B => (self.data_at, self.data_bit) = (self.long(0x59), 0),
            _ => {}
        }
    }

    fn sum(&mut self) {
        let (a, b) = (self.word(0x51) as i16, self.word(0x53));
        match self.regs[0x50] & 3 {
            0 => self.result = (a as i32 * b as i16 as i32) as u32 as u64,
            1 => {
                // What's left over is never negative.
                let (q, r) = if b == 0 { (if a < 0 { 1 } else { -1 }, a as i32) } else { ((a as i32).div_euclid(b as i32), (a as i32).rem_euclid(b as i32)) };
                self.result = (q as u16 as u64) | (r as u16 as u64) << 16;
                (self.regs[0x51], self.regs[0x52]) = (0, 0);
            }
            _ => {
                let r = self.result as i64 + (a as i64 * b as i16 as i64);
                self.over = r >> 40 != 0;
                self.result = r as u64 & 0xFF_FFFF_FFFF;
            }
        }
        (self.regs[0x53], self.regs[0x54]) = (0, 0);
    }

    fn copy(&mut self, m: &mut Mem) {
        let d = self.regs[0x30];
        let (from, to, n) = (self.long(0x32), self.long(0x35), self.word(0x38) as u32);
        for i in 0..n {
            let s = from.wrapping_add(i) & 0xFF_FFFF;
            let v = match d & 3 {
                0 => rom(m, rom_place(&self.regs, (s >> 16) as u8, s as u16)),
                1 => ram(m, s as usize & 0xF_FFFF),
                _ => self.iram[s as usize & 0x7FF],
            };
            let t = to.wrapping_add(i) as usize;
            if d & 4 == 0 { self.iram[t & 0x7FF] = v } else { set_ram(m, t & 0xF_FFFF, v) }
        }
        self.now += n as u64 * 2;
        self.to_sa1 |= 0x20;
    }

    /// Pixels one after another in the cartridge's RAM, read as the characters the picture needs.
    pub fn converted(&mut self, a: usize, m: &Mem) -> u8 {
        let shape = self.regs[0x31];
        let (depth, across) = ((shape & 3).min(2) as u32, (shape >> 2 & 7).min(5) as u32);
        let mask = (1usize << (6 - depth)) - 1;
        let to = self.word(0x35) as usize;
        if a & mask == 0 {
            let bits = 2usize << (2 - depth);
            let line = (8usize << across) >> depth;
            let from = self.long(0x32) as usize;
            let tile = (a.wrapping_sub(from) & 0xF_FFFF) >> (6 - depth);
            let (ty, tx) = (tile >> across, tile & ((1 << across) - 1));
            for y in 0..8 {
                let at = from + (ty * 8 + y) * line + tx * bits;
                let d = (0..bits).fold(0u64, |d, i| d | (ram(m, (at + i) & 0xF_FFFF) as u64) << (i * 8));
                for b in 0..bits {
                    let v = (0..8).fold(0u8, |v, x| v | ((d >> (x * bits + b) & 1) as u8) << (7 - x));
                    self.iram[(to + y * 2 + ((b & 6) << 3) + (b & 1)) & 0x7FF] = v;
                }
            }
        }
        self.iram[(to + (a & mask)) & 0x7FF]
    }
    /// The same, for pixels the SA-1 gives it eight at a time.
    fn convert_line(&mut self) {
        let depth = (self.regs[0x31] & 3).min(2);
        let bits = 2usize << (2 - depth);
        let line = self.cc2_line as usize;
        let px: [u8; 8] = std::array::from_fn(|i| self.regs[0x40 + (line & 1) * 8 + i]);
        let base = (self.word(0x35) as usize & 0x7FF & !((1 << (7 - depth)) - 1)) + (line & 8) * bits + (line & 7) * 2;
        for b in 0..bits {
            let v = (0..8).fold(0, |v, i| v | (px[i] >> b & 1) << (7 - i));
            self.iram[(base + ((b & 6) << 3) + (b & 1)) & 0x7FF] = v;
        }
        self.cc2_line = (self.cc2_line + 1) & 15;
    }
}

fn rom(m: &Mem, at: usize) -> u8 {
    if m.rom.is_empty() { 0 } else { m.rom[at % m.rom.len()] }
}
fn ram(m: &Mem, at: usize) -> u8 {
    if m.ram.is_empty() { 0 } else { m.ram[at & (m.ram.len() - 1)] }
}
fn set_ram(m: &mut Mem, at: usize, v: u8) {
    if !m.ram.is_empty() {
        let n = m.ram.len() - 1;
        m.ram[at & n] = v;
    }
}

impl Bus<'_, '_> {
    /// Its $6000 to $7FFF is a piece of the RAM, or of the same a pixel at a time.
    fn window(&self, a: u16) -> (bool, usize) {
        let r = self.io.regs[0x25];
        let at = (r as usize & if r & 0x80 != 0 { 0x7F } else { 0x1F }) << 13 | a as usize & 0x1FFF;
        (r & 0x80 != 0, at)
    }
    fn pixel(&self, at: usize) -> (usize, u8, u8) {
        if self.io.regs[0x3F] & 0x80 != 0 { (at >> 2, (at as u8 & 3) * 2, 3) } else { (at >> 1, (at as u8 & 1) * 4, 15) }
    }
    fn read_pixel(&self, at: usize) -> u8 {
        let (i, shift, mask) = self.pixel(at);
        ram(self.m, i & 0xF_FFFF) >> shift & mask
    }
    fn write_pixel(&mut self, at: usize, v: u8) {
        let (i, shift, mask) = self.pixel(at);
        let was = ram(self.m, i & 0xF_FFFF);
        set_ram(self.m, i & 0xF_FFFF, was & !(mask << shift) | (v & mask) << shift);
    }
}
impl cpu::Bus for Bus<'_, '_> {
    fn read(&mut self, a: u32) -> u8 {
        let (bank, off) = ((a >> 16) as u8, a as u16);
        self.io.tick(2);
        match bank {
            0x00..=0x3F | 0x80..=0xBF => match off {
                0..=0x7FF | 0x3000..=0x37FF => self.io.iram[off as usize & 0x7FF],
                0x2200..=0x23FF => self.io.read(off, self.m),
                0x6000..=0x7FFF => {
                    self.io.tick(2);
                    let (pixels, at) = self.window(off);
                    if pixels { self.read_pixel(at) } else { ram(self.m, at) }
                }
                0x8000.. => rom(self.m, rom_place(&self.io.regs, bank, off)),
                _ => 0,
            },
            0x40..=0x4F => {
                self.io.tick(2);
                ram(self.m, a as usize & 0xF_FFFF)
            }
            0x60..=0x6F => {
                self.io.tick(2);
                self.read_pixel(a as usize & 0xF_FFFF)
            }
            0xC0.. => rom(self.m, rom_place(&self.io.regs, bank, off)),
            _ => 0,
        }
    }
    fn write(&mut self, a: u32, v: u8) {
        let (bank, off) = ((a >> 16) as u8, a as u16);
        self.io.tick(2);
        match bank {
            0x00..=0x3F | 0x80..=0xBF => match off {
                0..=0x7FF | 0x3000..=0x37FF => self.io.iram[off as usize & 0x7FF] = v,
                0x2200..=0x23FF => self.io.write(off, v, self.m, None),
                0x6000..=0x7FFF => {
                    self.io.tick(2);
                    let (pixels, at) = self.window(off);
                    if pixels { self.write_pixel(at, v) } else { set_ram(self.m, at, v) }
                }
                _ => {}
            },
            0x40..=0x4F => {
                self.io.tick(2);
                set_ram(self.m, a as usize & 0xF_FFFF, v);
            }
            0x60..=0x6F => {
                self.io.tick(2);
                self.write_pixel(a as usize & 0xF_FFFF, v);
            }
            _ => {}
        }
    }
    fn idle(&mut self) {
        self.io.tick(2);
    }
    fn lines(&self) -> u8 {
        self.io.lines()
    }
    fn ack_nmi(&mut self) {
        self.io.to_sa1 &= !0x10;
    }
    fn vector(&mut self, a: u32) -> u16 {
        self.io.tick(4);
        match a & 0xF {
            0xA => self.io.word(5),
            0xE => self.io.word(7),
            0xC => self.io.word(3),
            _ => rom(self.m, a as usize & 0x7FFF) as u16 | (rom(self.m, a as usize + 1 & 0x7FFF) as u16) << 8,
        }
    }
}

impl Sa1 {
    pub fn running(&self) -> bool {
        self.io.regs[0] & 0x60 == 0
    }
    pub fn run_to(&mut self, now: u64, m: &mut Mem) {
        while self.io.now < now {
            if self.running() {
                self.cpu.step(&mut Bus { io: &mut self.io, m });
            } else {
                self.io.tick(((now - self.io.now) as u32 + 1) & !1);
            }
        }
    }
}
