//! Everything the processor's joined to: memory, the picture and sound
//! chips, DMA, timers, the controllers and the cartridge. It keeps the time,
//! in clocks of 21 MHz.

use crate::apu::Apu;
use crate::cart::{Cart, Chip, Layout, Place};
use crate::cpu::{self, IRQ, NMI};
use crate::dsp1::Dsp1;
use crate::gsu::{self, Gsu};
use crate::ppu::{Ppu, TALL, WIDE};
use crate::sa1::{self, Sa1};
use crate::state::{State, Sync};
use crate::sync_fields;
use std::sync::Arc;

pub const NTSC_HZ: u64 = 21_477_272;
pub const PAL_HZ: u64 = 21_281_370;
pub const LINE: u64 = 1364;
const NEVER: u64 = u64::MAX;

/// In the order the controller sends them.
pub const BUTTONS: [&str; 12] = ["b", "y", "select", "start", "up", "down", "left", "right", "a", "x", "l", "r"];
pub const PORTS: [&str; 3] = ["none", "pad", "mouse"];
pub const MOUSE_LEFT: u16 = 1;
pub const MOUSE_RIGHT: u16 = 2;

// What a page of 4K is, in the top bits; and where, in the rest.
const OPEN: u32 = 0;
const ROM: u32 = 1 << 28;
const WRAM: u32 = 2 << 28;
const RAM: u32 = 3 << 28;
const IO: u32 = 4 << 28;
const DSP: u32 = 5 << 28;
const SHARED: u32 = 6 << 28;
const KIND: u32 = 15 << 28;

#[derive(Clone, Copy, Default, Debug)]
pub struct Channel {
    pub control: u8,
    pub to: u8,
    pub from: u16,
    pub bank: u8,
    /// How many bytes, or HDMA's indirect address.
    pub count: u16,
    pub indirect_bank: u8,
    pub table: u16,
    pub lines: u8,
    pub spare: u8,
    done: bool,
    doing: bool,
}
sync_fields!(Channel { control, to, from, bank, count, indirect_bank, table, lines, spare, done, doing });

#[derive(Clone, Copy, Default)]
pub struct Port {
    pub kind: u8,
    pub buttons: u16,
    /// How far the mouse has moved since it was last asked.
    pub dx: i16,
    pub dy: i16,
    speed: u8,
    shift: u32,
}
sync_fields!(Port { kind, buttons, dx, dy, speed, shift });
impl Port {
    pub fn new(kind: u8) -> Port {
        Port { kind, ..Port::default() }
    }
    fn latch(&mut self) {
        self.shift = match self.kind {
            0 => 0,
            1 => {
                // (And then ones, for ever.)
                let b = (0..12).fold(0u32, |v, i| v | ((self.buttons >> i & 1) as u32) << (31 - i));
                b | 0xFFFF
            }
            _ => {
                let one = |d: i16| { let n = (d.unsigned_abs().min(127)) as u32; if d < 0 { n | 0x80 } else { n } };
                let v = ((self.buttons & MOUSE_RIGHT != 0) as u32) << 23 | ((self.buttons & MOUSE_LEFT != 0) as u32) << 22 | (self.speed as u32) << 20 | 1 << 16 | one(self.dy) << 8 | one(self.dx);
                self.dx -= self.dx.clamp(-127, 127);
                self.dy -= self.dy.clamp(-127, 127);
                v
            }
        };
    }
    fn clock(&mut self) -> u8 {
        let v = self.shift >> 31;
        self.shift = self.shift << 1 | (self.kind != 0) as u32;
        v as u8
    }
}

/// Memory being watched for the debugger.
#[derive(Clone, Copy)]
pub struct Watch {
    pub id: u32,
    /// (As `canonical` has it.)
    pub from: u32,
    pub length: u32,
    pub read: bool,
    pub write: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub id: u32,
    pub address: u32,
    pub was: u8,
    pub value: u8,
    pub write: bool,
    pub dma: bool,
}

/// What's been written to the picture's registers, and when.
#[derive(Clone, Copy)]
pub struct Change {
    pub line: u16,
    pub dot: u16,
    pub register: u8,
    pub value: u8,
    pub hdma: bool,
}

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

pub enum Coprocessor {
    None,
    Dsp1(Box<Dsp1>),
    Gsu(Box<Gsu>),
    Sa1(Box<Sa1>),
}

pub struct Board {
    pub cart: Arc<Cart>,
    pages: Vec<u32>,
    pub wram: Box<[u8; 0x2_0000]>,
    /// The cartridge's.
    pub ram: Vec<u8>,
    pub ppu: Ppu,
    pub apu: Apu,
    pub chip: Coprocessor,
    pub now: u64,
    next: u64,
    pub line_start: u64,
    line_length: u64,
    phase: u8,
    irq_at: u64,
    pub pal: bool,
    /// $4200 to $420D.
    pub regs: [u8; 16],
    nmi_flag: bool,
    nmi_wanted: bool,
    pub irq_flag: bool,
    /// What the last read or write left on the bus.
    pub open: u8,
    product: u16,
    quotient: u16,
    pub joypads: [u16; 4],
    auto_until: u64,
    strobe: bool,
    pub ports: [Port; 2],
    wram_at: u32,
    pub channels: [Channel; 8],
    dma_waiting: u8,
    hdma_done: bool,
    in_dma: bool,
    in_hdma: bool,
    pub frame_number: u64,
    pub frame_ready: bool,
    pub frame: Frame,
    /// The debugger's: none of it's part of the machine.
    pub watches: Vec<Watch>,
    pub seen: Vec<Seen>,
    pub log_changes: bool,
    changes_now: Vec<Change>,
    pub changes: Vec<Change>,
    pub dma_bytes: u64,
    pub last_dma: Vec<(u16, u8, u8, u32, u32)>,
    dma_now: Vec<(u16, u8, u8, u32, u32)>,
}

impl Board {
    pub fn new(cart: Arc<Cart>, pal: bool) -> Board {
        let chip = match cart.chip {
            Chip::Dsp1 => Coprocessor::Dsp1(Box::default()),
            Chip::SuperFx => Coprocessor::Gsu(Box::default()),
            Chip::Sa1 => Coprocessor::Sa1(Box::default()),
            _ => Coprocessor::None,
        };
        let mut b = Board {
            pages: vec![0; 4096], wram: vec![0x55u8; 0x2_0000].into_boxed_slice().try_into().unwrap(), ram: vec![0xFF; cart.ram], ppu: Ppu::new(pal), apu: Apu::new(pal), chip, cart,
            now: 0, next: 0, line_start: 0, line_length: LINE, phase: 0, irq_at: NEVER, pal, regs: [0; 16], nmi_flag: false, nmi_wanted: false, irq_flag: false, open: 0, product: 0, quotient: 0,
            joypads: [0; 4], auto_until: 0, strobe: false, ports: [Port { kind: 1, ..Port::default() }, Port::default()], wram_at: 0, channels: [Channel { control: 0xFF, to: 0xFF, from: 0xFFFF, bank: 0xFF, count: 0xFFFF, indirect_bank: 0xFF, table: 0xFFFF, lines: 0xFF, spare: 0xFF, ..Channel::default() }; 8],
            dma_waiting: 0, hdma_done: false, in_dma: false, in_hdma: false, frame_number: 0, frame_ready: false, frame: Frame { width: 256, height: 224, pixels: vec![0xFF00_0000; 256 * 224] },
            watches: vec![], seen: vec![], log_changes: false, changes_now: vec![], changes: vec![], dma_bytes: 0, last_dma: vec![], dma_now: vec![],
        };
        b.regs[1] = 0xFF;
        b.regs[7] = 0xFF;
        b.regs[8] = 1;
        b.regs[9] = 0xFF;
        b.regs[10] = 1;
        if let Coprocessor::Sa1(s) = &mut b.chip {
            s.io.vlines = if pal { 312 } else { 262 };
        }
        b.map();
        b.schedule();
        b
    }

    pub fn hz(&self) -> u64 {
        if self.pal { PAL_HZ } else { NTSC_HZ }
    }
    pub fn lines(&self) -> u16 {
        let n = if self.pal { 312 } else { 262 };
        // (Interlacing needs an odd number altogether.)
        n + (self.ppu.interlaced && !self.ppu.field) as u16
    }
    pub fn refresh_rate(&self) -> f64 {
        if self.pal { PAL_HZ as f64 / (312 * LINE) as f64 } else { NTSC_HZ as f64 / (262 * LINE - 2) as f64 }
    }
    pub fn dot(&self) -> u16 {
        ((self.now.saturating_sub(self.line_start)) / 4).min(340) as u16
    }

    // MARK: Where everything is

    /// Works out every page. Done again if the cartridge changes its banks.
    fn map(&mut self) {
        for page in 0..4096usize {
            let (bank, a) = ((page >> 4) as u8, (page << 12) as u16);
            let low = bank & 0x7F < 0x40;
            self.pages[page] = match (bank, a) {
                (0x7E | 0x7F, _) => WRAM | (bank as u32 & 1) << 16 | a as u32,
                (_, 0..=0x1FFF) if low => WRAM | a as u32,
                (_, 0x2000..=0x5FFF) if low => IO,
                _ => match (&self.chip, bank, a) {
                    (Coprocessor::Sa1(_), 0x40..=0x4F, _) => if self.cart.ram > 0 { SHARED | (((bank as usize & 15) << 16 | a as usize) & (self.cart.ram - 1)) as u32 } else { OPEN },
                    (Coprocessor::Sa1(s), _, 0x6000..=0x7FFF) if low => if self.cart.ram > 0 { RAM | (((s.io.regs[0x24] as usize & 0x1F) << 13 | a as usize & 0x1FFF) & (self.cart.ram - 1)) as u32 } else { OPEN },
                    (Coprocessor::Sa1(s), _, _) if low && a >= 0x8000 || bank >= 0xC0 => ROM | self.cart.mirror(sa1::rom_place(&s.io.regs, bank, a)) as u32,
                    (Coprocessor::Sa1(_), _, _) => OPEN,
                    _ => match self.cart.place(bank, a) {
                        Place::Nothing => OPEN,
                        Place::Rom(i) => ROM | self.cart.mirror(i) as u32,
                        Place::Ram(i) => RAM | i as u32,
                        Place::Chip(status) => DSP | status as u32,
                    },
                },
            };
        }
    }
    /// Pages smaller RAMs and odd-sized ROMs repeat in.
    #[inline]
    fn rom_at(&self, p: u32, a: u32) -> u8 {
        self.cart.rom.get((p & !KIND | a & 0xFFF) as usize).copied().unwrap_or(0)
    }
    #[inline]
    fn ram_at(&self, p: u32, a: u32) -> usize {
        (p & !KIND | a & 0xFFF) as usize & (self.ram.len() - 1)
    }
    /// The one address for memory that's in many places: so a breakpoint on one's on them all.
    pub fn canonical(&self, a: u32) -> u32 {
        let a = a & 0xFF_FFFF;
        let p = self.pages[(a >> 12) as usize];
        match p & KIND {
            WRAM => 0x7E_0000 + (p & 0x1_FFFF | a & 0xFFF),
            ROM => ROM | p & !KIND | a & 0xFFF,
            RAM | SHARED => RAM | self.ram_at(p, a) as u32,
            IO => a & 0xFFFF,
            _ => a,
        }
    }
    pub fn is_memory(&self, a: u32) -> bool {
        matches!(self.pages[(a >> 12 & 0xFFF) as usize] & KIND, ROM | WRAM | RAM | SHARED)
    }
    pub fn is_rom(&self, a: u32) -> bool {
        self.pages[(a >> 12 & 0xFFF) as usize] & KIND == ROM
    }
    /// Where an address is in the ROM file.
    pub fn rom_offset(&self, a: u32) -> Option<usize> {
        let p = self.pages[(a >> 12 & 0xFFF) as usize];
        (p & KIND == ROM).then_some((p & !KIND | a & 0xFFF) as usize)
    }

    /// Clocks for an access.
    #[inline]
    fn cost(&self, a: u32) -> u64 {
        if a & 0x40_8000 != 0 {
            return if a & 0x80_0000 != 0 && self.regs[13] & 1 != 0 { 6 } else { 8 };
        }
        if a.wrapping_add(0x6000) & 0x4000 != 0 {
            return 8;
        }
        if a.wrapping_sub(0x4000) & 0x7E00 != 0 { 6 } else { 12 }
    }

    // MARK: Time

    #[inline]
    fn tick(&mut self, n: u64) {
        self.now += n;
        while self.now >= self.next {
            self.event();
        }
    }

    fn schedule(&mut self) {
        let at = self.line_start + match self.phase { 0 => 20, 1 => 538, 2 => 1104, _ => self.line_length };
        self.next = at.min(self.irq_at);
    }
    fn plan_irq(&mut self) {
        let mode = self.regs[0] >> 4 & 3;
        let (h, v) = ((self.regs[7] as u64 | (self.regs[8] as u64 & 1) << 8), self.regs[9] as u16 | (self.regs[10] as u16 & 1) << 8);
        self.irq_at = NEVER;
        if mode == 0 {
            self.irq_flag = false;
        } else if (mode == 1 || v == self.ppu.line) && (mode == 2 || h <= 339) {
            let at = self.line_start + if mode == 2 || h == 0 { 10 } else { h * 4 + 14 };
            if at >= self.now {
                self.irq_at = at;
            }
        }
        self.schedule();
    }

    #[inline(never)]
    fn event(&mut self) {
        if self.now >= self.irq_at {
            self.irq_at = NEVER;
            self.irq_flag = true;
            return self.schedule();
        }
        let phase = self.phase;
        self.phase = (phase + 1) & 3;
        self.schedule();
        match phase {
            0 => {
                if self.ppu.line == 0 {
                    self.start_hdma();
                }
            }
            // The memory needs a moment to itself, every line.
            1 => self.now += 40,
            2 => {
                self.ppu.draw_to(256);
                if !self.ppu.blank && !self.hdma_done && self.regs[12] != 0 {
                    self.run_hdma();
                }
            }
            _ => self.new_line(),
        }
    }

    fn new_line(&mut self) {
        self.line_start += self.line_length;
        let mut line = self.ppu.line + 1;
        if line >= self.lines() {
            line = 0;
            self.ppu.field = !self.ppu.field;
            self.ppu.interlaced = self.ppu.regs[0x33] & 1 != 0;
            self.nmi_flag = false;
            self.nmi_wanted = false;
            self.hdma_done = false;
            if self.log_changes {
                self.changes = std::mem::take(&mut self.changes_now);
            }
            self.last_dma = std::mem::take(&mut self.dma_now);
        }
        // (One line's a dot shorter, every other frame.)
        self.line_length = if !self.pal && line == 240 && self.ppu.field && !self.ppu.interlaced { LINE - 4 } else { LINE };
        let was = self.ppu.blank;
        self.ppu.start_line(line);
        if self.ppu.blank && !was {
            self.nmi_flag = true;
            if self.regs[0] & 0x80 != 0 {
                self.nmi_wanted = true;
            }
            if self.regs[0] & 1 != 0 {
                self.read_joypads();
            }
            self.apu.run_to(self.now);
            self.frame_number += 1;
            self.frame_ready = true;
            self.compose();
        }
        self.plan_irq();
    }

    /// Puts together the frame that's been drawn, no bigger than it has to be.
    pub fn compose(&mut self) {
        let lines = self.ppu.height() as usize;
        let (w, h) = (if self.ppu.hires { WIDE } else { WIDE / 2 }, if self.ppu.interlaced { lines * 2 } else { lines });
        (self.frame.width, self.frame.height) = (w, h);
        self.frame.pixels.clear();
        for y in 0..h.min(TALL) {
            let row = &self.ppu.screen[if h > lines { y } else { y * 2 } * WIDE..][..WIDE];
            if w == WIDE { self.frame.pixels.extend_from_slice(row) } else { self.frame.pixels.extend(row.iter().step_by(2)) }
        }
    }

    // MARK: Controllers

    fn read_joypads(&mut self) {
        self.auto_until = self.now + 4224;
        for i in 0..2 {
            self.ports[i].latch();
            self.joypads[i] = (0..16).fold(0, |v, _| v << 1 | self.ports[i].clock() as u16);
        }
        (self.joypads[2], self.joypads[3]) = (0, 0);
    }

    // MARK: DMA

    /// Which registers each way of copying goes round.
    fn pattern(mode: u8) -> &'static [u8] {
        [&[0u8][..], &[0, 1], &[0, 0], &[0, 0, 1, 1], &[0, 1, 2, 3], &[0, 1, 0, 1], &[0, 0], &[0, 0, 1, 1]][(mode & 7) as usize]
    }

    /// A byte across, one way or the other.
    fn transfer(&mut self, a: u32, b: u8, to_a: bool) {
        self.tick(4);
        let (bank, off) = (a >> 16 & 0x7F, a & 0xFFFF);
        // DMA can't reach the registers from its other side.
        let reach = bank >= 0x40 || !matches!(off, 0x2100..=0x21FF | 0x4000..=0x43FF);
        let both_wram = b == 0x80 && matches!(self.pages[(a >> 12 & 0xFFF) as usize] & KIND, WRAM);
        if to_a {
            let v = if both_wram { self.open } else { self.read_b(b) };
            if !self.watches.is_empty() {
                self.watch(0x2100 | b as u32, v, false);
            }
            self.tick(4);
            if reach {
                self.put(a, v);
            }
        } else {
            let v = if reach { self.get(a) } else { 0 };
            self.tick(4);
            if !both_wram {
                if !self.watches.is_empty() {
                    self.watch(0x2100 | b as u32, v, true);
                }
                self.write_b(b, v);
            }
        }
        self.dma_bytes += 1;
    }

    #[inline(never)]
    fn run_dma(&mut self) {
        self.in_dma = true;
        self.tick(8 - self.now % 8 + 8);
        for i in 0..8 {
            // (HDMA starting on a channel puts a stop to whatever else it was doing.)
            if self.dma_waiting >> i & 1 == 0 {
                continue;
            }
            self.tick(8);
            let c = self.channels[i];
            let pattern = Self::pattern(c.control);
            if self.dma_now.len() < 256 {
                let n = if c.count == 0 { 0x1_0000 } else { c.count as u32 };
                self.dma_now.push((self.ppu.line, i as u8, c.to, (c.bank as u32) << 16 | c.from as u32, n));
            }
            for k in 0.. {
                let c = self.channels[i];
                self.transfer((c.bank as u32) << 16 | c.from as u32, c.to.wrapping_add(pattern[k % pattern.len()]), c.control & 0x80 != 0);
                let c = &mut self.channels[i];
                match c.control >> 3 & 3 {
                    0 => c.from = c.from.wrapping_add(1),
                    2 => c.from = c.from.wrapping_sub(1),
                    _ => {}
                }
                c.count = c.count.wrapping_sub(1);
                if c.count == 0 || self.dma_waiting >> i & 1 == 0 {
                    break;
                }
            }
            self.dma_waiting &= !(1 << i);
        }
        self.in_dma = false;
    }

    fn hdma_line(&mut self, i: usize) {
        let c = self.channels[i];
        let at = |t: u16| (c.bank as u32) << 16 | t as u32;
        self.tick(8);
        let n = self.get(at(c.table));
        let c = &mut self.channels[i];
        c.lines = n;
        c.table = c.table.wrapping_add(1);
        c.done = n == 0;
        c.doing = n != 0;
        if c.control & 0x40 != 0 && n != 0 {
            let t = c.table;
            c.table = t.wrapping_add(2);
            self.tick(16);
            self.channels[i].count = self.get(at(t)) as u16 | (self.get(at(t.wrapping_add(1))) as u16) << 8;
        }
    }
    fn start_hdma(&mut self) {
        for c in &mut self.channels {
            (c.done, c.doing) = (false, false);
        }
        if self.regs[12] == 0 {
            return;
        }
        self.dma_waiting &= !self.regs[12];
        self.tick(18);
        for i in 0..8 {
            if self.regs[12] >> i & 1 != 0 {
                self.channels[i].table = self.channels[i].from;
                self.hdma_line(i);
            }
        }
    }
    fn run_hdma(&mut self) {
        let was = std::mem::replace(&mut self.in_dma, true);
        self.in_hdma = true;
        for i in 0..8 {
            if self.regs[12] >> i & 1 != 0 && !self.channels[i].done {
                self.dma_waiting &= !(1 << i);
            }
        }
        self.tick(18);
        for i in 0..8 {
            let c = self.channels[i];
            if self.regs[12] >> i & 1 == 0 || c.done {
                continue;
            }
            if c.doing {
                for p in Self::pattern(c.control) {
                    let c = &mut self.channels[i];
                    let from = if c.control & 0x40 != 0 { &mut c.count } else { &mut c.table };
                    let a = *from as u32;
                    *from = from.wrapping_add(1);
                    let (bank, to, back) = (if c.control & 0x40 != 0 { c.indirect_bank } else { c.bank }, c.to.wrapping_add(*p), c.control & 0x80 != 0);
                    self.transfer((bank as u32) << 16 | a, to, back);
                }
            }
        }
        for i in 0..8 {
            if self.regs[12] >> i & 1 == 0 || self.channels[i].done {
                continue;
            }
            let c = &mut self.channels[i];
            c.lines = c.lines.wrapping_sub(1);
            c.doing = c.lines & 0x80 != 0;
            if c.lines & 0x7F == 0 { self.hdma_line(i) } else { self.tick(8) }
        }
        self.in_dma = was;
        self.in_hdma = false;
    }

    // MARK: The $21xx bus

    fn read_b(&mut self, r: u8) -> u8 {
        match r {
            0x37 => {
                if self.regs[1] & 0x80 != 0 {
                    let (d, l) = (self.dot(), self.ppu.line);
                    self.ppu.latch_counters(d, l);
                }
                self.open
            }
            0x34..=0x3F => {
                self.ppu.draw_to((self.dot()).saturating_sub(22));
                self.ppu.read(r)
            }
            0x40..=0x7F => {
                self.apu.run_to(self.now);
                self.apu.sound.to_cpu[(r & 3) as usize]
            }
            0x80 => {
                let v = self.wram[self.wram_at as usize];
                self.wram_at = (self.wram_at + 1) & 0x1_FFFF;
                v
            }
            0x04..=0x06 | 0x08..=0x0A | 0x14..=0x16 | 0x18..=0x1A | 0x24..=0x26 | 0x28..=0x2A => self.ppu.open1,
            _ => self.open,
        }
    }
    fn write_b(&mut self, r: u8, v: u8) {
        match r {
            0..=0x33 => {
                let dot = self.dot();
                self.ppu.draw_to(dot.saturating_sub(22));
                if self.log_changes && self.changes_now.len() < 20_000 {
                    self.changes_now.push(Change { line: self.ppu.line, dot, register: r, value: v, hdma: self.in_hdma });
                }
                self.ppu.write(r, v);
            }
            0x40..=0x7F => {
                self.apu.run_to(self.now);
                self.apu.sound.from_cpu[(r & 3) as usize] = v;
            }
            0x80 => {
                if !self.watches.is_empty() {
                    self.watch(0x7E_0000 + self.wram_at, v, true);
                }
                self.wram[self.wram_at as usize] = v;
                self.wram_at = (self.wram_at + 1) & 0x1_FFFF;
            }
            0x81 => self.wram_at = self.wram_at & 0x1_FF00 | v as u32,
            0x82 => self.wram_at = self.wram_at & 0x1_00FF | (v as u32) << 8,
            0x83 => self.wram_at = self.wram_at & 0xFFFF | (v as u32 & 1) << 16,
            _ => {}
        }
    }

    // MARK: Registers

    fn read_io(&mut self, a: u32) -> u8 {
        match a as u16 {
            r @ 0x2100..=0x21FF => self.read_b(r as u8),
            r @ (0x2200..=0x23FF | 0x3000..=0x37FF) => {
                self.catch_up();
                let (rom, ram) = (&self.cart.rom, &mut self.ram);
                match &mut self.chip {
                    Coprocessor::Sa1(s) if r >= 0x3000 => s.io.iram[r as usize & 0x7FF],
                    Coprocessor::Sa1(s) => s.io.read(r, &sa1::Mem { rom, ram }),
                    Coprocessor::Gsu(g) if r >= 0x3000 => g.read(r),
                    _ => self.open,
                }
            }
            r @ (0x4016 | 0x4017) => {
                let i = (r & 1) as usize;
                if self.strobe {
                    // (Asking the mouse while it's held changes its speed.)
                    let p = &mut self.ports[i];
                    if p.kind == 2 {
                        p.speed = (p.speed + 1) % 3;
                        p.shift = p.shift & !(3 << 20) | (p.speed as u32) << 20;
                    } else {
                        p.latch();
                    }
                    return self.open & if i == 0 { 0xFC } else { 0xE0 } | if i == 1 { 0x1C } else { 0 } | (self.ports[i].shift >> 31) as u8;
                }
                self.open & if i == 0 { 0xFC } else { 0xE0 } | if i == 1 { 0x1C } else { 0 } | self.ports[i].clock()
            }
            0x4210 => {
                let v = (self.nmi_flag as u8) << 7 | self.open & 0x70 | 2;
                self.nmi_flag = false;
                v
            }
            0x4211 => {
                let v = (self.irq_flag as u8) << 7 | self.open & 0x7F;
                self.irq_flag = false;
                v
            }
            0x4212..=0x421F => self.peek_io(a),
            0x4300..=0x437F => self.peek_io(a),
            _ => self.open,
        }
    }

    /// What a register would say, without its noticing.
    pub fn peek_io(&self, a: u32) -> u8 {
        let clocks = self.now - self.line_start;
        match a as u16 {
            r @ 0x2100..=0x2133 => self.ppu.regs[r as usize & 0x3F],
            r @ 0x2134..=0x2136 => (self.ppu.product() >> ((r - 0x2134) * 8)) as u8,
            r @ 0x2140..=0x217F => self.apu.sound.to_cpu[(r & 3) as usize],
            0x2181 => self.wram_at as u8,
            0x2182 => (self.wram_at >> 8) as u8,
            0x2183 => (self.wram_at >> 16) as u8,
            r @ 0x2200..=0x225F => match &self.chip { Coprocessor::Sa1(s) => s.io.regs[r as usize - 0x2200], _ => 0 },
            r @ 0x3000..=0x37FF => match &self.chip { Coprocessor::Sa1(s) => s.io.iram[r as usize & 0x7FF], Coprocessor::Gsu(g) => g.peek(r), _ => 0 },
            r @ 0x4200..=0x420D => self.regs[r as usize & 15],
            0x4210 => (self.nmi_flag as u8) << 7 | 2,
            0x4211 => (self.irq_flag as u8) << 7,
            0x4212 => (self.ppu.blank as u8) << 7 | ((clocks < 4 || clocks >= 1096) as u8) << 6 | self.open & 0x3E | (self.now < self.auto_until) as u8,
            0x4213 => self.regs[1],
            0x4214 => self.quotient as u8,
            0x4215 => (self.quotient >> 8) as u8,
            0x4216 => self.product as u8,
            0x4217 => (self.product >> 8) as u8,
            r @ 0x4218..=0x421F => self.joypads[(r as usize - 0x4218) / 2].to_le_bytes()[(r & 1) as usize],
            r @ 0x4300..=0x437F => {
                let c = &self.channels[r as usize >> 4 & 7];
                match r & 15 {
                    0 => c.control,
                    1 => c.to,
                    2 => c.from as u8,
                    3 => (c.from >> 8) as u8,
                    4 => c.bank,
                    5 => c.count as u8,
                    6 => (c.count >> 8) as u8,
                    7 => c.indirect_bank,
                    8 => c.table as u8,
                    9 => (c.table >> 8) as u8,
                    10 => c.lines,
                    11 | 15 => c.spare,
                    _ => 0,
                }
            }
            _ => 0,
        }
    }

    pub fn write_io(&mut self, a: u32, v: u8) {
        match a as u16 {
            r @ 0x2100..=0x21FF => self.write_b(r as u8, v),
            r @ (0x2200..=0x23FF | 0x3000..=0x37FF) => {
                self.catch_up();
                let (rom, ram) = (&self.cart.rom, &mut self.ram);
                match &mut self.chip {
                    Coprocessor::Sa1(s) if r >= 0x3000 => s.io.iram[r as usize & 0x7FF] = v,
                    Coprocessor::Sa1(s) => {
                        let Sa1 { cpu, io } = &mut **s;
                        io.write(r, v, &mut sa1::Mem { rom, ram }, Some(cpu));
                        if matches!(r, 0x2220..=0x2224) {
                            self.map();
                        }
                    }
                    Coprocessor::Gsu(g) if r >= 0x3000 => g.write(r, v, &gsu::Mem { rom, ram }),
                    _ => {}
                }
            }
            0x4016 => {
                let on = v & 1 != 0;
                if on != self.strobe {
                    self.ports.iter_mut().for_each(|p| if on || p.kind != 2 { p.latch() });
                }
                self.strobe = on;
            }
            r @ 0x4200..=0x420D => {
                let was = std::mem::replace(&mut self.regs[r as usize & 15], v);
                match r {
                    0x4200 => {
                        if v & 0x80 == 0 {
                            self.nmi_wanted = false;
                        } else if was & 0x80 == 0 && self.nmi_flag {
                            self.nmi_wanted = true;
                        }
                        if (was ^ v) & 0x30 != 0 {
                            self.plan_irq();
                        }
                    }
                    0x4201 if was & 0x80 != 0 && v & 0x80 == 0 => {
                        let (d, l) = (self.dot(), self.ppu.line);
                        self.ppu.latch_counters(d, l);
                    }
                    0x4203 => {
                        self.quotient = v as u16;
                        self.product = self.regs[2] as u16 * v as u16;
                    }
                    0x4206 => {
                        let n = self.regs[4] as u16 | (self.regs[5] as u16) << 8;
                        (self.quotient, self.product) = if v == 0 { (0xFFFF, n) } else { (n / v as u16, n % v as u16) };
                    }
                    0x4207..=0x420A if was != v => self.plan_irq(),
                    0x420B => self.dma_waiting = v,
                    _ => {}
                }
            }
            r @ 0x4300..=0x437F => {
                let c = &mut self.channels[r as usize >> 4 & 7];
                let low = |w: u16| w & 0xFF00 | v as u16;
                let high = |w: u16| w & 0xFF | (v as u16) << 8;
                match r & 15 {
                    0 => c.control = v,
                    1 => c.to = v,
                    2 => c.from = low(c.from),
                    3 => c.from = high(c.from),
                    4 => c.bank = v,
                    5 => c.count = low(c.count),
                    6 => c.count = high(c.count),
                    7 => c.indirect_bank = v,
                    8 => c.table = low(c.table),
                    9 => c.table = high(c.table),
                    10 => c.lines = v,
                    11 | 15 => c.spare = v,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    // MARK: Memory

    /// Brings the cartridge's own processor up to now.
    #[inline]
    pub fn catch_up(&mut self) {
        let (rom, ram) = (&self.cart.rom, &mut self.ram);
        match &mut self.chip {
            Coprocessor::Gsu(g) => g.run_to(self.now, &mut gsu::Mem { rom, ram }),
            Coprocessor::Sa1(s) => s.run_to(self.now, &mut sa1::Mem { rom, ram }),
            _ => {}
        }
    }

    /// Reads, with everything that comes of it, at this moment.
    #[inline]
    fn get(&mut self, a: u32) -> u8 {
        let p = self.pages[(a >> 12) as usize];
        let v = match p & KIND {
            ROM => match &self.chip {
                Coprocessor::Gsu(g) if g.has_rom() => {
                    // The SuperFX has the ROM: all there is is somewhere to go for an interrupt.
                    [0, 1, 0, 1, 4, 1, 0, 1, 0, 1, 8, 1, 0, 1, 12, 1][(a & 15) as usize]
                }
                Coprocessor::Sa1(s) if a & 0xFF_FFF0 == 0xFFE0 && matches!(a & 15, 10 | 11 | 14 | 15) => {
                    let (own, r) = if a & 15 < 12 { (s.io.regs[9] & 0x10 != 0, 0x0C) } else { (s.io.regs[9] & 0x40 != 0, 0x0E) };
                    if own { s.io.regs[r + (a & 1) as usize] } else { self.rom_at(p, a) }
                }
                _ => self.rom_at(p, a),
            },
            WRAM => self.wram[(p & 0x1_FFFF | a & 0xFFF) as usize],
            RAM => {
                self.catch_up();
                self.ram[self.ram_at(p, a)]
            }
            IO => self.read_io(a),
            DSP => match &mut self.chip {
                Coprocessor::Dsp1(d) => if p & 1 != 0 { d.status() } else { d.read() },
                _ => self.open,
            },
            SHARED => {
                self.catch_up();
                let i = self.ram_at(p, a);
                let (rom, ram) = (&self.cart.rom, &mut self.ram);
                match &mut self.chip {
                    Coprocessor::Sa1(s) if s.io.converting && self.in_dma => s.io.converted(a as usize & 0xF_FFFF, &sa1::Mem { rom, ram }),
                    _ => ram[i],
                }
            }
            _ => self.open,
        };
        if !self.watches.is_empty() {
            self.watch(a, v, false);
        }
        v
    }
    #[inline]
    fn put(&mut self, a: u32, v: u8) {
        if !self.watches.is_empty() {
            self.watch(a, v, true);
        }
        let p = self.pages[(a >> 12) as usize];
        match p & KIND {
            WRAM => self.wram[(p & 0x1_FFFF | a & 0xFFF) as usize] = v,
            RAM | SHARED => {
                self.catch_up();
                let i = self.ram_at(p, a);
                self.ram[i] = v;
            }
            IO => self.write_io(a, v),
            DSP if p & 1 == 0 => {
                if let Coprocessor::Dsp1(d) = &mut self.chip {
                    d.write(v);
                }
            }
            _ => {}
        }
    }

    #[inline(never)]
    fn watch(&mut self, a: u32, v: u8, write: bool) {
        let c = self.canonical(a);
        for i in 0..self.watches.len() {
            let w = self.watches[i];
            // (Once for each in an instruction is enough.)
            if (if write { w.write } else { w.read }) && c.wrapping_sub(w.from) < w.length && !self.seen.iter().any(|s| s.id == w.id) {
                self.seen.push(Seen { id: w.id, address: a, was: self.peek8(a), value: v, write, dma: self.in_dma });
            }
        }
    }

    /// What's there, without its noticing.
    pub fn peek8(&self, a: u32) -> u8 {
        let a = a & 0xFF_FFFF;
        let p = self.pages[(a >> 12) as usize];
        match p & KIND {
            ROM => self.rom_at(p, a),
            WRAM => self.wram[(p & 0x1_FFFF | a & 0xFFF) as usize],
            RAM | SHARED => self.ram[self.ram_at(p, a)],
            IO => self.peek_io(a),
            DSP => match &self.chip { Coprocessor::Dsp1(d) => if p & 1 != 0 { d.status() } else { d.peek() }, _ => 0 },
            _ => 0,
        }
    }
    pub fn peek16(&self, a: u32) -> u16 {
        self.peek8(a) as u16 | (self.peek8(a.wrapping_add(1)) as u16) << 8
    }
    /// Changes memory from outside: even the ROM, though only this copy of it.
    pub fn poke8(&mut self, a: u32, v: u8) -> bool {
        let a = a & 0xFF_FFFF;
        let p = self.pages[(a >> 12) as usize];
        match p & KIND {
            ROM => {
                let i = (p & !KIND | a & 0xFFF) as usize;
                let Some(old) = self.cart.rom.get(i) else { return false };
                if *old != v {
                    Arc::make_mut(&mut self.cart).rom[i] = v;
                }
            }
            WRAM => self.wram[(p & 0x1_FFFF | a & 0xFFF) as usize] = v,
            RAM | SHARED => {
                let i = self.ram_at(p, a);
                self.ram[i] = v;
            }
            IO => self.write_io(a, v),
            _ => return false,
        }
        true
    }
}

impl cpu::Bus for Board {
    #[inline]
    fn read(&mut self, a: u32) -> u8 {
        if self.dma_waiting != 0 {
            self.run_dma();
        }
        let n = self.cost(a);
        self.tick(n - 4);
        let v = self.get(a);
        self.open = v;
        self.tick(4);
        v
    }
    #[inline]
    fn write(&mut self, a: u32, v: u8) {
        if self.dma_waiting != 0 {
            self.run_dma();
        }
        let n = self.cost(a);
        self.tick(n);
        self.open = v;
        self.put(a, v);
    }
    #[inline]
    fn idle(&mut self) {
        if self.dma_waiting != 0 {
            self.run_dma();
        }
        self.tick(6);
    }
    #[inline]
    fn lines(&self) -> u8 {
        let chip = match &self.chip {
            Coprocessor::Gsu(g) => g.irq(),
            Coprocessor::Sa1(s) => s.io.irq(),
            _ => false,
        };
        self.nmi_wanted as u8 * NMI | (self.irq_flag || chip) as u8 * IRQ
    }
    fn ack_nmi(&mut self) {
        self.nmi_wanted = false;
    }
}

impl Sync for Board {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.wram[..]);
        s.bytes(&mut self.ram);
        self.ppu.sync(s);
        self.apu.sync(s);
        match &mut self.chip {
            Coprocessor::None => {}
            Coprocessor::Dsp1(d) => d.sync(s),
            Coprocessor::Gsu(g) => g.sync(s),
            Coprocessor::Sa1(x) => x.sync(s),
        }
        self.now.sync(s);
        self.next.sync(s);
        self.line_start.sync(s);
        self.line_length.sync(s);
        self.phase.sync(s);
        self.irq_at.sync(s);
        s.bytes(&mut self.regs);
        self.nmi_flag.sync(s);
        self.nmi_wanted.sync(s);
        self.irq_flag.sync(s);
        self.open.sync(s);
        self.product.sync(s);
        self.quotient.sync(s);
        self.joypads.sync(s);
        self.auto_until.sync(s);
        self.strobe.sync(s);
        self.ports.sync(s);
        self.wram_at.sync(s);
        self.channels.sync(s);
        self.dma_waiting.sync(s);
        self.hdma_done.sync(s);
        self.in_dma.sync(s);
        self.frame_number.sync(s);
        self.frame_ready.sync(s);
        if s.loading() {
            self.wram_at &= 0x1_FFFF;
            self.phase &= 3;
            self.map();
        }
    }
}

impl Cart {
    pub fn is_ex(&self) -> bool {
        matches!(self.layout, Layout::ExHiRom | Layout::ExLoRom)
    }
}
