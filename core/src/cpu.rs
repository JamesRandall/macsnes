//! The 65816: the console's processor (as the 5A22 has it), and the SA-1's.
//!
//! Every cycle is an access to the bus or an idle one, in the order the real
//! one has them, so whatever's on the bus keeps the time.

use crate::sync_fields;

pub trait Bus {
    fn read(&mut self, a: u32) -> u8;
    fn write(&mut self, a: u32, v: u8);
    fn idle(&mut self);
    /// What's asking for attention: NMI and IRQ, as bits.
    fn lines(&self) -> u8;
    /// The NMI's been taken.
    fn ack_nmi(&mut self);
    /// Where a vector is really read from. (The SA-1 has its own, in registers.)
    fn vector(&mut self, a: u32) -> u16 {
        self.read(a) as u16 | (self.read(a + 1) as u16) << 8
    }
}
pub const NMI: u8 = 1;
pub const IRQ: u8 = 2;

pub const N: u8 = 0x80;
pub const V: u8 = 0x40;
pub const M: u8 = 0x20;
pub const X: u8 = 0x10;
pub const D: u8 = 0x08;
pub const I: u8 = 0x04;
pub const Z: u8 = 0x02;
pub const C: u8 = 0x01;

/// An address whose next byte is in the same bank.
const WRAP: u32 = 1 << 31;
fn next(ea: u32) -> u32 {
    if ea & WRAP != 0 { ea & 0xFFFF_0000 | (ea + 1) & 0xFFFF } else { (ea + 1) & 0xFF_FFFF }
}

/// What the last instruction was that wasn't an ordinary one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event { None, Nmi, Irq, Brk, Cop, Stp }

#[derive(Clone)]
pub struct Cpu {
    pub a: u16,
    pub x: u16,
    pub y: u16,
    pub s: u16,
    pub d: u16,
    pub db: u8,
    pub pb: u8,
    pub pc: u16,
    pub p: u8,
    /// Emulation mode: a 6502, nearly.
    pub e: bool,
    pub stopped: bool,
    pub waiting: bool,
    /// The interrupt lines, and the I flag, before the last cycle.
    sample: u8,
    pub instructions: u64,
    pub interrupts: u64,
    /// (For the debugger; not part of the machine.)
    pub event: Event,
}
sync_fields!(Cpu { a, x, y, s, d, db, pb, pc, p, e, stopped, waiting, sample, instructions, interrupts });

impl Default for Cpu {
    fn default() -> Self {
        Cpu { a: 0, x: 0, y: 0, s: 0x1FF, d: 0, db: 0, pb: 0, pc: 0, p: 0x34, e: true, stopped: false, waiting: false, sample: 0, instructions: 0, interrupts: 0, event: Event::None }
    }
}

impl Cpu {
    pub fn reset(&mut self, b: &mut impl Bus) {
        let (a, x, y) = (self.a, self.x & 0xFF, self.y & 0xFF);
        *self = Cpu { a, x, y, instructions: self.instructions, interrupts: self.interrupts, ..Cpu::default() };
        self.pc = b.vector(0xFFFC);
    }

    pub fn at(&self) -> u32 {
        (self.pb as u32) << 16 | self.pc as u32
    }
    pub fn m8(&self) -> bool {
        self.p & M != 0
    }
    pub fn x8(&self) -> bool {
        self.p & X != 0
    }
    /// Sets the flags, and what follows from them.
    pub fn set_p(&mut self, p: u8) {
        self.p = if self.e { p | M | X } else { p };
        if self.x8() {
            self.x &= 0xFF;
            self.y &= 0xFF;
        }
    }

    // MARK: Cycles

    #[inline]
    fn poll(&mut self, b: &impl Bus) {
        self.sample = b.lines() | self.p & I;
    }
    #[inline]
    fn rd<B: Bus>(&mut self, b: &mut B, a: u32) -> u8 {
        self.poll(b);
        b.read(a & 0xFF_FFFF)
    }
    #[inline]
    fn wr<B: Bus>(&mut self, b: &mut B, a: u32, v: u8) {
        self.poll(b);
        b.write(a & 0xFF_FFFF, v);
    }
    #[inline]
    fn io<B: Bus>(&mut self, b: &mut B) {
        self.poll(b);
        b.idle();
    }
    #[inline]
    fn fetch<B: Bus>(&mut self, b: &mut B) -> u8 {
        let v = self.rd(b, self.at());
        self.pc = self.pc.wrapping_add(1);
        v
    }
    fn fetch16<B: Bus>(&mut self, b: &mut B) -> u16 {
        let l = self.fetch(b);
        l as u16 | (self.fetch(b) as u16) << 8
    }
    fn push<B: Bus>(&mut self, b: &mut B, v: u8) {
        self.wr(b, self.s as u32, v);
        self.s = if self.e { 0x100 | self.s.wrapping_sub(1) & 0xFF } else { self.s.wrapping_sub(1) };
    }
    fn pull<B: Bus>(&mut self, b: &mut B) -> u8 {
        self.s = if self.e { 0x100 | self.s.wrapping_add(1) & 0xFF } else { self.s.wrapping_add(1) };
        self.rd(b, self.s as u32)
    }
    /// The 65816's own instructions don't keep to page 1 until they've finished.
    fn push_n<B: Bus>(&mut self, b: &mut B, v: u8) {
        self.wr(b, self.s as u32, v);
        self.s = self.s.wrapping_sub(1);
    }
    fn pull_n<B: Bus>(&mut self, b: &mut B) -> u8 {
        self.s = self.s.wrapping_add(1);
        self.rd(b, self.s as u32)
    }
    fn fix_s(&mut self) {
        if self.e {
            self.s = 0x100 | self.s & 0xFF;
        }
    }

    // MARK: Addresses

    fn direct(&self, off: u16) -> u32 {
        WRAP | if self.e && self.d & 0xFF == 0 { self.d | off & 0xFF } else { self.d.wrapping_add(off) } as u32
    }
    fn data(&self, a: u16) -> u32 {
        (self.db as u32) << 16 | a as u32
    }
    /// The direct page's offset, which takes longer if the page isn't on one.
    fn dp<B: Bus>(&mut self, b: &mut B) -> u16 {
        let o = self.fetch(b) as u16;
        if self.d & 0xFF != 0 {
            self.io(b);
        }
        o
    }
    fn pointer<B: Bus>(&mut self, b: &mut B, off: u16) -> u16 {
        let l = self.rd(b, self.direct(off));
        l as u16 | (self.rd(b, self.direct(off.wrapping_add(1))) as u16) << 8
    }
    fn long_pointer<B: Bus>(&mut self, b: &mut B, off: u16) -> u32 {
        (0..3).fold(0, |v, i| v | (self.rd(b, self.d.wrapping_add(off).wrapping_add(i) as u32) as u32) << (8 * i))
    }
    /// Adding an index takes a cycle, unless there's nothing to carry and it's only reading.
    fn indexed<B: Bus>(&mut self, b: &mut B, base: u32, i: u16, write: bool) -> u32 {
        let a = base.wrapping_add(i as u32);
        if write || !self.x8() || (base ^ a) & 0xFFFF_FF00 != 0 {
            self.io(b);
        }
        a & 0xFF_FFFF
    }
    /// The address for a mode, numbered as in the low five bits of ORA and its friends.
    #[inline(always)]
    fn ea<B: Bus>(&mut self, b: &mut B, mode: u8, write: bool) -> u32 {
        match mode & 0x1F {
            0x01 => {
                let o = self.dp(b);
                self.io(b);
                let p = self.pointer(b, o.wrapping_add(self.x));
                self.data(p)
            }
            0x03 => {
                let o = self.fetch(b) as u16;
                self.io(b);
                WRAP | self.s.wrapping_add(o) as u32
            }
            0x04..=0x06 => {
                let o = self.dp(b);
                self.direct(o)
            }
            0x07 => {
                let o = self.dp(b);
                self.long_pointer(b, o)
            }
            0x0C..=0x0E => {
                let a = self.fetch16(b);
                self.data(a)
            }
            0x0F => {
                let a = self.fetch16(b) as u32;
                a | (self.fetch(b) as u32) << 16
            }
            0x11 => {
                let o = self.dp(b);
                let p = self.pointer(b, o);
                self.indexed(b, self.data(p), self.y, write)
            }
            0x12 => {
                let o = self.dp(b);
                let p = self.pointer(b, o);
                self.data(p)
            }
            0x13 => {
                let o = self.fetch(b) as u16;
                self.io(b);
                let at = self.s.wrapping_add(o);
                let p = self.rd(b, at as u32) as u16 | (self.rd(b, at.wrapping_add(1) as u32) as u16) << 8;
                self.io(b);
                (self.data(p) + self.y as u32) & 0xFF_FFFF
            }
            0x14..=0x16 => {
                let o = self.dp(b);
                self.io(b);
                self.direct(o.wrapping_add(self.x))
            }
            0x17 => {
                let o = self.dp(b);
                (self.long_pointer(b, o) + self.y as u32) & 0xFF_FFFF
            }
            0x19 => {
                let a = self.fetch16(b);
                self.indexed(b, self.data(a), self.y, write)
            }
            0x1C..=0x1E => {
                let a = self.fetch16(b);
                self.indexed(b, self.data(a), self.x, write)
            }
            _ => {
                let a = self.fetch16(b) as u32;
                let a = a | (self.fetch(b) as u32) << 16;
                (a + self.x as u32) & 0xFF_FFFF
            }
        }
    }
    /// Direct page with Y, which only LDX and STX have.
    fn dp_y<B: Bus>(&mut self, b: &mut B) -> u32 {
        let o = self.dp(b);
        self.io(b);
        self.direct(o.wrapping_add(self.y))
    }

    // MARK: Data

    fn load<B: Bus>(&mut self, b: &mut B, ea: u32, byte: bool) -> u16 {
        let l = self.rd(b, ea) as u16;
        if byte { l } else { l | (self.rd(b, next(ea)) as u16) << 8 }
    }
    fn store<B: Bus>(&mut self, b: &mut B, ea: u32, v: u16, byte: bool) {
        self.wr(b, ea, v as u8);
        if !byte {
            self.wr(b, next(ea), (v >> 8) as u8);
        }
    }
    fn immediate<B: Bus>(&mut self, b: &mut B, byte: bool) -> u16 {
        if byte { self.fetch(b) as u16 } else { self.fetch16(b) }
    }
    fn flag(&mut self, f: u8, on: bool) {
        self.p = if on { self.p | f } else { self.p & !f };
    }
    fn nz(&mut self, v: u16, byte: bool) {
        let (sign, v) = if byte { (0x80, v & 0xFF) } else { (0x8000, v) };
        self.flag(N, v & sign != 0);
        self.flag(Z, v == 0);
    }
    fn set_a(&mut self, v: u16) {
        self.a = if self.m8() { self.a & 0xFF00 | v & 0xFF } else { v };
        self.nz(v, self.m8());
    }
    fn index(&self, v: u16) -> u16 {
        if self.x8() { v & 0xFF } else { v }
    }

    fn add(&mut self, v: u16, subtract: bool) {
        let byte = self.m8();
        let (bits, all) = if byte { (8, 0xFFi32) } else { (16, 0xFFFF) };
        let a = self.a as i32 & all;
        let v = (if subtract { !v } else { v }) as i32 & all;
        let mut c = (self.p & C) as i32;
        let r;
        if self.p & D == 0 {
            r = a + v + c;
            self.flag(V, !(a ^ v) & (a ^ r) & (1 << (bits - 1)) != 0);
        } else {
            let mut sum = 0i32;
            let mut at = 0;
            loop {
                let digit = 0xF << at;
                sum += (a & digit) + (v & digit) + if at == 0 { c } else { 0 };
                let last = at == bits - 4;
                if last {
                    self.flag(V, !(a ^ v) & (a ^ sum) & (1 << (bits - 1)) != 0);
                }
                let limit = 1 << (at + 4);
                if subtract {
                    if sum < limit {
                        sum -= 6 << at;
                    }
                } else if sum >= 10 << at {
                    sum += 6 << at;
                }
                if last {
                    break;
                }
                // The carry into the next digit, and the digits so far.
                c = (sum >= limit) as i32;
                sum = (c << (at + 4)) | sum & (limit - 1);
                at += 4;
            }
            r = sum;
        }
        self.flag(C, r > all);
        self.set_a(r as u16);
    }
    fn compare(&mut self, r: u16, v: u16, byte: bool) {
        let all = if byte { 0xFF } else { 0xFFFF };
        self.flag(C, r & all >= v & all);
        self.nz(r.wrapping_sub(v), byte);
    }

    /// ASL, ROL, LSR, ROR, TSB, TRB, DEC and INC, on a value.
    fn modify(&mut self, how: u8, v: u16, byte: bool) -> u16 {
        let (top, all) = if byte { (0x80, 0xFF) } else { (0x8000, 0xFFFF) };
        let carry = self.p & C != 0;
        let r = match how {
            0 => v << 1,
            1 => v << 1 | carry as u16,
            2 => v >> 1,
            3 => v >> 1 | if carry { top } else { 0 },
            4 | 5 => {
                self.flag(Z, v & self.a & all == 0);
                return if how == 4 { v | self.a & all } else { v & !self.a };
            }
            6 => v.wrapping_sub(1),
            _ => v.wrapping_add(1),
        } & all;
        match how {
            0 | 1 => self.flag(C, v & top != 0),
            2 | 3 => self.flag(C, v & 1 != 0),
            _ => {}
        }
        self.nz(r, byte);
        r
    }
    fn rmw<B: Bus>(&mut self, b: &mut B, how: u8, mode: u8) {
        let ea = self.ea(b, mode, true);
        let byte = self.m8();
        let v = self.load(b, ea, byte);
        self.io(b);
        let r = self.modify(how, v, byte);
        if !byte {
            self.wr(b, next(ea), (r >> 8) as u8);
        }
        self.wr(b, ea, r as u8);
    }
    fn modify_a<B: Bus>(&mut self, b: &mut B, how: u8) {
        self.io(b);
        let byte = self.m8();
        let v = if byte { self.a & 0xFF } else { self.a };
        let r = self.modify(how, v, byte);
        self.a = if byte { self.a & 0xFF00 | r } else { r };
    }

    // MARK: Control

    fn branch<B: Bus>(&mut self, b: &mut B, take: bool) {
        let o = self.fetch(b) as i8;
        if take {
            self.io(b);
            let to = self.pc.wrapping_add(o as u16);
            if self.e && (to ^ self.pc) & 0xFF00 != 0 {
                self.io(b);
            }
            self.pc = to;
        }
    }

    fn interrupt<B: Bus>(&mut self, b: &mut B, native: u32, emulated: u32, software: bool) {
        if !self.e {
            self.push(b, self.pb);
        }
        self.push(b, (self.pc >> 8) as u8);
        self.push(b, self.pc as u8);
        let p = if self.e && !software { self.p & !X } else { self.p };
        self.push(b, p);
        self.p = self.p & !D | I;
        self.pb = 0;
        self.poll(b);
        self.pc = b.vector(if self.e { emulated } else { native });
    }

    /// An instruction, or taking an interrupt.
    pub fn step<B: Bus>(&mut self, b: &mut B) {
        self.event = Event::None;
        if self.stopped {
            return self.io(b);
        }
        if self.waiting {
            self.io(b);
            if b.lines() != 0 {
                self.waiting = false;
                self.io(b);
            }
            return;
        }
        if self.sample & NMI != 0 || self.sample & (IRQ | I) == IRQ {
            self.interrupts += 1;
            self.rd(b, self.at());
            self.io(b);
            if self.sample & NMI != 0 {
                b.ack_nmi();
                self.event = Event::Nmi;
                self.interrupt(b, 0xFFEA, 0xFFFA, false);
            } else {
                self.event = Event::Irq;
                self.interrupt(b, 0xFFEE, 0xFFFE, false);
            }
            return;
        }
        self.instructions += 1;
        let op = self.fetch(b);
        self.execute(b, op);
    }

    #[inline(always)]
    fn execute<B: Bus>(&mut self, b: &mut B, op: u8) {
        // ORA, AND, EOR, ADC, STA, LDA, CMP and SBC have fifteen modes each.
        if matches!(op & 0x1F, 0x01 | 0x03 | 0x05 | 0x07 | 0x09 | 0x0D | 0x0F | 0x11 | 0x12 | 0x13 | 0x15 | 0x17 | 0x19 | 0x1D | 0x1F) && op != 0x89 {
            let what = op >> 5;
            if what == 4 {
                let ea = self.ea(b, op, true);
                return self.store(b, ea, self.a, self.m8());
            }
            let v = if op & 0x1F == 9 { self.immediate(b, self.m8()) } else {
                let ea = self.ea(b, op, false);
                self.load(b, ea, self.m8())
            };
            return match what {
                0 => self.set_a(self.a | v),
                1 => self.set_a(self.a & v),
                2 => self.set_a(self.a ^ v),
                3 => self.add(v, false),
                5 => self.set_a(v),
                6 => self.compare(self.a, v, self.m8()),
                _ => self.add(v, true),
            };
        }
        match op {
            0x00 | 0x02 => {
                self.fetch(b);
                self.event = if op == 0 { Event::Brk } else { Event::Cop };
                if op == 0 { self.interrupt(b, 0xFFE6, 0xFFFE, true) } else { self.interrupt(b, 0xFFE4, 0xFFF4, true) }
            }
            0x04 | 0x0C => self.rmw(b, 4, op),
            0x14 => self.rmw(b, 5, 0x04),
            0x1C => self.rmw(b, 5, 0x0C),
            0x06 | 0x0E | 0x16 | 0x1E => self.rmw(b, 0, op),
            0x26 | 0x2E | 0x36 | 0x3E => self.rmw(b, 1, op),
            0x46 | 0x4E | 0x56 | 0x5E => self.rmw(b, 2, op),
            0x66 | 0x6E | 0x76 | 0x7E => self.rmw(b, 3, op),
            0xC6 | 0xCE | 0xD6 | 0xDE => self.rmw(b, 6, op),
            0xE6 | 0xEE | 0xF6 | 0xFE => self.rmw(b, 7, op),
            0x0A => self.modify_a(b, 0),
            0x2A => self.modify_a(b, 1),
            0x4A => self.modify_a(b, 2),
            0x6A => self.modify_a(b, 3),
            0x3A => self.modify_a(b, 6),
            0x1A => self.modify_a(b, 7),
            // BIT
            0x24 | 0x2C | 0x34 | 0x3C => {
                let ea = self.ea(b, op, false);
                let byte = self.m8();
                let v = self.load(b, ea, byte);
                let top = if byte { v << 8 } else { v };
                self.flag(N, top & 0x8000 != 0);
                self.flag(V, top & 0x4000 != 0);
                self.flag(Z, v & self.a == 0);
            }
            0x89 => {
                let v = self.immediate(b, self.m8());
                self.flag(Z, if self.m8() { v & self.a & 0xFF } else { v & self.a } == 0);
            }
            // Branches
            0x10 => self.branch(b, self.p & N == 0),
            0x30 => self.branch(b, self.p & N != 0),
            0x50 => self.branch(b, self.p & V == 0),
            0x70 => self.branch(b, self.p & V != 0),
            0x80 => self.branch(b, true),
            0x90 => self.branch(b, self.p & C == 0),
            0xB0 => self.branch(b, self.p & C != 0),
            0xD0 => self.branch(b, self.p & Z == 0),
            0xF0 => self.branch(b, self.p & Z != 0),
            0x82 => {
                let o = self.fetch16(b);
                self.io(b);
                self.pc = self.pc.wrapping_add(o);
            }
            // Jumps
            0x4C => self.pc = self.fetch16(b),
            0x5C => {
                let a = self.fetch16(b);
                self.pb = self.fetch(b);
                self.pc = a;
            }
            0x6C => {
                let a = self.fetch16(b) as u32;
                self.pc = self.load(b, WRAP | a, false);
            }
            0xDC => {
                let a = self.fetch16(b);
                let l = self.load(b, WRAP | a as u32, false);
                self.pb = self.rd(b, a.wrapping_add(2) as u32);
                self.pc = l;
            }
            0x7C => {
                let a = self.fetch16(b);
                self.io(b);
                self.pc = self.load(b, WRAP | (self.pb as u32) << 16 | a.wrapping_add(self.x) as u32, false);
            }
            0x20 => {
                let a = self.fetch16(b);
                self.io(b);
                let r = self.pc.wrapping_sub(1);
                self.push(b, (r >> 8) as u8);
                self.push(b, r as u8);
                self.pc = a;
            }
            0x22 => {
                let a = self.fetch16(b);
                self.push_n(b, self.pb);
                self.io(b);
                let bank = self.fetch(b);
                let r = self.pc.wrapping_sub(1);
                self.push_n(b, (r >> 8) as u8);
                self.push_n(b, r as u8);
                self.fix_s();
                (self.pb, self.pc) = (bank, a);
            }
            0xFC => {
                let l = self.fetch(b) as u16;
                self.push_n(b, (self.pc >> 8) as u8);
                self.push_n(b, self.pc as u8);
                let a = l | (self.fetch(b) as u16) << 8;
                self.io(b);
                self.pc = self.load(b, WRAP | (self.pb as u32) << 16 | a.wrapping_add(self.x) as u32, false);
                self.fix_s();
            }
            0x60 => {
                self.io(b);
                self.io(b);
                let r = self.pull(b) as u16;
                let r = r | (self.pull(b) as u16) << 8;
                self.io(b);
                self.pc = r.wrapping_add(1);
            }
            0x6B => {
                self.io(b);
                self.io(b);
                let r = self.pull_n(b) as u16;
                let r = r | (self.pull_n(b) as u16) << 8;
                self.pb = self.pull_n(b);
                self.pc = r.wrapping_add(1);
                self.fix_s();
            }
            0x40 => {
                self.io(b);
                self.io(b);
                let p = self.pull(b);
                self.set_p(p);
                let r = self.pull(b) as u16;
                self.pc = r | (self.pull(b) as u16) << 8;
                if !self.e {
                    self.pb = self.pull(b);
                }
            }
            // Flags
            0x18 | 0x38 | 0x58 | 0x78 | 0xB8 | 0xD8 | 0xF8 => {
                self.io(b);
                let f = match op { 0x18 | 0x38 => C, 0x58 | 0x78 => I, 0xB8 => V, _ => D };
                self.flag(f, matches!(op, 0x38 | 0x78 | 0xF8));
            }
            0xC2 | 0xE2 => {
                let v = self.fetch(b);
                self.io(b);
                self.set_p(if op == 0xC2 { self.p & !v } else { self.p | v });
            }
            0xFB => {
                self.io(b);
                let c = self.p & C != 0;
                self.flag(C, self.e);
                self.e = c;
                self.set_p(self.p);
                self.fix_s();
            }
            // The stack
            0x48 => {
                self.io(b);
                if !self.m8() {
                    self.push(b, (self.a >> 8) as u8);
                }
                self.push(b, self.a as u8);
            }
            0xDA | 0x5A => {
                self.io(b);
                let v = if op == 0xDA { self.x } else { self.y };
                if !self.x8() {
                    self.push(b, (v >> 8) as u8);
                }
                self.push(b, v as u8);
            }
            0x68 | 0xFA | 0x7A => {
                self.io(b);
                self.io(b);
                let byte = if op == 0x68 { self.m8() } else { self.x8() };
                let l = self.pull(b) as u16;
                let v = if byte { l } else { l | (self.pull(b) as u16) << 8 };
                match op {
                    0x68 => return self.set_a(v),
                    0xFA => self.x = v,
                    _ => self.y = v,
                }
                self.nz(v, byte);
            }
            0x08 => {
                self.io(b);
                self.push(b, self.p);
            }
            0x28 => {
                self.io(b);
                self.io(b);
                let p = self.pull(b);
                self.set_p(p);
            }
            0x8B | 0x4B => {
                self.io(b);
                self.push(b, if op == 0x8B { self.db } else { self.pb });
            }
            0xAB => {
                self.io(b);
                self.io(b);
                self.db = self.pull_n(b);
                self.fix_s();
                self.nz(self.db as u16, true);
            }
            0x0B => {
                self.io(b);
                self.push_n(b, (self.d >> 8) as u8);
                self.push_n(b, self.d as u8);
                self.fix_s();
            }
            0x2B => {
                self.io(b);
                self.io(b);
                let l = self.pull_n(b) as u16;
                self.d = l | (self.pull_n(b) as u16) << 8;
                self.fix_s();
                self.nz(self.d, false);
            }
            0xF4 => {
                let v = self.fetch16(b);
                self.push_n(b, (v >> 8) as u8);
                self.push_n(b, v as u8);
                self.fix_s();
            }
            0xD4 => {
                let o = self.dp(b);
                let at = self.d.wrapping_add(o);
                let v = self.load(b, WRAP | at as u32, false);
                self.push_n(b, (v >> 8) as u8);
                self.push_n(b, v as u8);
                self.fix_s();
            }
            0x62 => {
                let o = self.fetch16(b);
                self.io(b);
                let v = self.pc.wrapping_add(o);
                self.push_n(b, (v >> 8) as u8);
                self.push_n(b, v as u8);
                self.fix_s();
            }
            // Index registers
            0xA0 | 0xA2 | 0xC0 | 0xE0 => {
                let byte = self.x8();
                let v = self.immediate(b, byte);
                match op {
                    0xA0 => self.y = v,
                    0xA2 => self.x = v,
                    0xC0 => return self.compare(self.y, v, byte),
                    _ => return self.compare(self.x, v, byte),
                }
                self.nz(v, byte);
            }
            0xA4 | 0xAC | 0xB4 | 0xBC | 0xA6 | 0xAE | 0xB6 | 0xBE | 0xC4 | 0xCC | 0xE4 | 0xEC => {
                let ea = match op {
                    0xB6 => self.dp_y(b),
                    0xBE => self.ea(b, 0x19, false),
                    _ => self.ea(b, op, false),
                };
                let byte = self.x8();
                let v = self.load(b, ea, byte);
                match op {
                    0xC4 | 0xCC => return self.compare(self.y, v, byte),
                    0xE4 | 0xEC => return self.compare(self.x, v, byte),
                    _ if op & 2 != 0 => self.x = v,
                    _ => self.y = v,
                }
                self.nz(v, byte);
            }
            0x84 | 0x8C | 0x94 | 0x86 | 0x8E | 0x96 => {
                let ea = if op == 0x96 { self.dp_y(b) } else { self.ea(b, op, true) };
                let v = if op & 2 != 0 { self.x } else { self.y };
                self.store(b, ea, v, self.x8());
            }
            0x64 | 0x74 | 0x9C | 0x9E => {
                let ea = self.ea(b, match op { 0x64 => 0x04, 0x74 => 0x14, 0x9C => 0x0C, _ => 0x1C }, true);
                self.store(b, ea, 0, self.m8());
            }
            0xCA | 0x88 | 0xE8 | 0xC8 => {
                self.io(b);
                let by = if op == 0xCA || op == 0x88 { 0xFFFF } else { 1 };
                let v = if op == 0xCA || op == 0xE8 { self.x } else { self.y };
                let v = self.index(v.wrapping_add(by));
                if op == 0xCA || op == 0xE8 { self.x = v } else { self.y = v }
                self.nz(v, self.x8());
            }
            // Transfers
            0xAA | 0xA8 | 0xBA | 0x9B | 0xBB => {
                self.io(b);
                let v = self.index(match op { 0xAA | 0xA8 => self.a, 0xBA => self.s, 0x9B => self.x, _ => self.y });
                if matches!(op, 0xAA | 0xBA | 0xBB) { self.x = v } else { self.y = v }
                self.nz(v, self.x8());
            }
            0x8A | 0x98 => {
                self.io(b);
                self.set_a(if op == 0x8A { self.x } else { self.y });
            }
            0x9A => {
                self.io(b);
                self.s = self.x;
                self.fix_s();
            }
            0x1B => {
                self.io(b);
                self.s = self.a;
                self.fix_s();
            }
            0x5B => {
                self.io(b);
                self.d = self.a;
                self.nz(self.d, false);
            }
            0x3B | 0x7B => {
                self.io(b);
                self.a = if op == 0x3B { self.s } else { self.d };
                self.nz(self.a, false);
            }
            0xEB => {
                self.io(b);
                self.io(b);
                self.a = self.a.rotate_left(8);
                self.nz(self.a, true);
            }
            // MVP and MVN: a byte, and then the instruction again until they're done.
            0x44 | 0x54 => {
                self.db = self.fetch(b);
                let from = self.fetch(b) as u32;
                let v = self.rd(b, from << 16 | self.x as u32);
                self.wr(b, (self.db as u32) << 16 | self.y as u32, v);
                self.io(b);
                self.io(b);
                let by = if op == 0x44 { 0xFFFF } else { 1 };
                self.x = self.index(self.x.wrapping_add(by));
                self.y = self.index(self.y.wrapping_add(by));
                self.a = self.a.wrapping_sub(1);
                if self.a != 0xFFFF {
                    self.pc = self.pc.wrapping_sub(3);
                }
            }
            0xEA => self.io(b),
            0x42 => {
                self.io(b);
                self.pc = self.pc.wrapping_add(1);
            }
            0xCB => {
                self.io(b);
                self.io(b);
                self.waiting = true;
            }
            _ => {
                // STP
                self.io(b);
                self.io(b);
                self.stopped = true;
                self.event = Event::Stp;
            }
        }
    }
}
