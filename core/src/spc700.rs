//! The SPC700: the sound system's own processor. As with the 65816, every
//! cycle is an access or an idle one.

use crate::sync_fields;

pub trait Bus {
    fn read(&mut self, a: u16) -> u8;
    fn write(&mut self, a: u16, v: u8);
    fn idle(&mut self);
}

const N: u8 = 0x80;
const V: u8 = 0x40;
const P: u8 = 0x20;
const B: u8 = 0x10;
const H: u8 = 0x08;
const I: u8 = 0x04;
const Z: u8 = 0x02;
const C: u8 = 0x01;

#[derive(Clone, Default)]
pub struct Spc {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub psw: u8,
    pub stopped: bool,
}
sync_fields!(Spc { a, x, y, sp, pc, psw, stopped });

impl Spc {
    fn fetch(&mut self, b: &mut impl Bus) -> u8 {
        let v = b.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }
    fn fetch16(&mut self, b: &mut impl Bus) -> u16 {
        let l = self.fetch(b);
        l as u16 | (self.fetch(b) as u16) << 8
    }
    /// The direct page, 0 or 1.
    fn dp(&self, o: u8) -> u16 {
        ((self.psw & P) as u16) << 3 | o as u16
    }
    fn load(&mut self, b: &mut impl Bus, o: u8) -> u8 {
        b.read(self.dp(o))
    }
    fn store(&mut self, b: &mut impl Bus, o: u8, v: u8) {
        b.write(self.dp(o), v);
    }
    fn push(&mut self, b: &mut impl Bus, v: u8) {
        b.write(0x100 | self.sp as u16, v);
        self.sp = self.sp.wrapping_sub(1);
    }
    fn pull(&mut self, b: &mut impl Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        b.read(0x100 | self.sp as u16)
    }
    fn push16(&mut self, b: &mut impl Bus, v: u16) {
        self.push(b, (v >> 8) as u8);
        self.push(b, v as u8);
    }
    fn pull16(&mut self, b: &mut impl Bus) -> u16 {
        let l = self.pull(b);
        l as u16 | (self.pull(b) as u16) << 8
    }
    fn flag(&mut self, f: u8, on: bool) {
        self.psw = if on { self.psw | f } else { self.psw & !f };
    }
    fn nz(&mut self, v: u8) -> u8 {
        self.flag(N, v & 0x80 != 0);
        self.flag(Z, v == 0);
        v
    }

    fn adc(&mut self, a: u8, v: u8) -> u8 {
        let r = a as u16 + v as u16 + (self.psw & C) as u16;
        self.flag(C, r > 0xFF);
        let r = r as u8;
        self.flag(H, (a ^ v ^ r) & 0x10 != 0);
        self.flag(V, !(a ^ v) & (a ^ r) & 0x80 != 0);
        self.nz(r)
    }
    fn cmp(&mut self, a: u8, v: u8) {
        self.flag(C, a >= v);
        self.nz(a.wrapping_sub(v));
    }
    /// OR, AND, EOR, CMP, ADC and SBC.
    fn alu(&mut self, how: u8, a: u8, v: u8) -> u8 {
        match how {
            0 => self.nz(a | v),
            1 => self.nz(a & v),
            2 => self.nz(a ^ v),
            3 => {
                self.cmp(a, v);
                a
            }
            4 => self.adc(a, v),
            _ => self.adc(a, !v),
        }
    }
    /// ASL, ROL, LSR, ROR, DEC and INC.
    fn modify(&mut self, how: u8, v: u8) -> u8 {
        let c = self.psw & C;
        let r = match how {
            0 => v << 1,
            1 => v << 1 | c,
            2 => v >> 1,
            3 => v >> 1 | c << 7,
            4 => v.wrapping_sub(1),
            _ => v.wrapping_add(1),
        };
        match how {
            0 | 1 => self.flag(C, v & 0x80 != 0),
            2 | 3 => self.flag(C, v & 1 != 0),
            _ => {}
        }
        self.nz(r)
    }
    fn branch(&mut self, b: &mut impl Bus, take: bool) {
        let o = self.fetch(b) as i8;
        if take {
            b.idle();
            b.idle();
            self.pc = self.pc.wrapping_add(o as u16);
        }
    }
    /// The address for the modes ALU instructions and MOV share, by the low five bits.
    fn ea(&mut self, b: &mut impl Bus, mode: u8) -> u16 {
        match mode {
            0x04 => {
                let o = self.fetch(b);
                self.dp(o)
            }
            0x05 => self.fetch16(b),
            0x06 => {
                b.read(self.pc);
                self.dp(self.x)
            }
            0x07 => {
                let o = self.fetch(b).wrapping_add(self.x);
                b.idle();
                let l = self.load(b, o);
                l as u16 | (self.load(b, o.wrapping_add(1)) as u16) << 8
            }
            0x14 => {
                let o = self.fetch(b).wrapping_add(self.x);
                b.idle();
                self.dp(o)
            }
            0x15 | 0x16 => {
                let a = self.fetch16(b);
                b.idle();
                a.wrapping_add(if mode == 0x15 { self.x } else { self.y } as u16)
            }
            _ => {
                let o = self.fetch(b);
                let l = self.load(b, o);
                let a = l as u16 | (self.load(b, o.wrapping_add(1)) as u16) << 8;
                b.idle();
                a.wrapping_add(self.y as u16)
            }
        }
    }
    fn write_ea(&mut self, b: &mut impl Bus, mode: u8, v: u8) {
        let a = self.ea(b, mode);
        b.read(a);
        b.write(a, v);
    }

    pub fn step(&mut self, b: &mut impl Bus) {
        if self.stopped {
            return b.idle();
        }
        let op = self.fetch(b);
        let (group, mode) = (op >> 5, op & 0x1F);
        match op {
            // Every sort of thing the low five bits say is regular.
            _ if op & 0x0F == 1 => {
                b.read(self.pc);
                b.idle();
                self.push16(b, self.pc);
                b.idle();
                let at = 0xFFDE - (op >> 4) as u16 * 2;
                let l = b.read(at);
                self.pc = l as u16 | (b.read(at + 1) as u16) << 8;
            }
            _ if op & 0x0F == 2 => {
                let o = self.fetch(b);
                let v = self.load(b, o);
                let bit = 1 << group;
                self.store(b, o, if op & 0x10 == 0 { v | bit } else { v & !bit });
            }
            _ if op & 0x0F == 3 => {
                let o = self.fetch(b);
                let v = self.load(b, o);
                b.idle();
                self.branch(b, (v >> group & 1 != 0) == (op & 0x10 == 0));
            }
            _ if mode == 0x10 => {
                let f = [N, V, C, Z][(op >> 6) as usize];
                self.branch(b, (self.psw & f != 0) == (op & 0x20 != 0));
            }
            _ if matches!(mode, 0x04..=0x07 | 0x14..=0x17) => {
                if group == 6 {
                    return self.write_ea(b, mode, self.a);
                }
                let a = self.ea(b, mode);
                let v = b.read(a);
                self.a = if group == 7 { self.nz(v) } else { self.alu(group, self.a, v) };
            }
            _ if group < 6 && mode == 0x08 => {
                let v = self.fetch(b);
                self.a = self.alu(group, self.a, v);
            }
            _ if group < 6 && matches!(mode, 0x09 | 0x18 | 0x19) => {
                let (to, v) = match mode {
                    0x09 => {
                        let from = self.fetch(b);
                        let v = self.load(b, from);
                        (self.fetch(b), v)
                    }
                    0x18 => {
                        let v = self.fetch(b);
                        (self.fetch(b), v)
                    }
                    _ => {
                        b.read(self.pc);
                        (self.x, self.load(b, self.y))
                    }
                };
                let was = self.load(b, to);
                let r = self.alu(group, was, v);
                if group == 3 { b.idle() } else { self.store(b, to, r) }
            }
            _ if group < 6 && matches!(mode, 0x0B | 0x0C | 0x1B | 0x1C) => {
                if mode == 0x1C {
                    b.read(self.pc);
                    self.a = self.modify(group, self.a);
                    return;
                }
                let a = self.ea(b, match mode { 0x0B => 0x04, 0x0C => 0x05, _ => 0x14 });
                let v = b.read(a);
                let r = self.modify(group, v);
                b.write(a, r);
            }
            // Moves
            0xE8 => {
                let v = self.fetch(b);
                self.a = self.nz(v);
            }
            0xCD => {
                let v = self.fetch(b);
                self.x = self.nz(v);
            }
            0x8D => {
                let v = self.fetch(b);
                self.y = self.nz(v);
            }
            0xE9 | 0xF8 | 0xF9 | 0xEB | 0xEC | 0xFB => {
                let a = match op {
                    0xE9 | 0xEC => self.fetch16(b),
                    0xF8 | 0xEB => self.ea(b, 0x04),
                    0xFB => self.ea(b, 0x14),
                    _ => {
                        let o = self.fetch(b).wrapping_add(self.y);
                        b.idle();
                        self.dp(o)
                    }
                };
                let v = b.read(a);
                self.nz(v);
                if matches!(op, 0xE9 | 0xF8 | 0xF9) { self.x = v } else { self.y = v }
            }
            0xC9 => self.write_ea(b, 0x05, self.x),
            0xCC => self.write_ea(b, 0x05, self.y),
            0xD8 => self.write_ea(b, 0x04, self.x),
            0xCB => self.write_ea(b, 0x04, self.y),
            0xDB => self.write_ea(b, 0x14, self.y),
            0xD9 => {
                let o = self.fetch(b).wrapping_add(self.y);
                b.idle();
                self.load(b, o);
                self.store(b, o, self.x);
            }
            0x8F => {
                let v = self.fetch(b);
                let o = self.fetch(b);
                self.load(b, o);
                self.store(b, o, v);
            }
            0xFA => {
                let o = self.fetch(b);
                let v = self.load(b, o);
                let to = self.fetch(b);
                self.store(b, to, v);
            }
            0xAF => {
                b.read(self.pc);
                b.idle();
                self.store(b, self.x, self.a);
                self.x = self.x.wrapping_add(1);
            }
            0xBF => {
                b.read(self.pc);
                let v = self.load(b, self.x);
                self.x = self.x.wrapping_add(1);
                b.idle();
                self.a = self.nz(v);
            }
            0x5D | 0x7D | 0x9D | 0xBD | 0xDD | 0xFD | 0x1D | 0x3D | 0xDC | 0xFC => {
                b.read(self.pc);
                match op {
                    0x5D => self.x = self.nz(self.a),
                    0x7D => self.a = self.nz(self.x),
                    0x9D => self.x = self.nz(self.sp),
                    0xBD => self.sp = self.x,
                    0xDD => self.a = self.nz(self.y),
                    0xFD => self.y = self.nz(self.a),
                    0x1D => self.x = self.modify(4, self.x),
                    0x3D => self.x = self.modify(5, self.x),
                    0xDC => self.y = self.modify(4, self.y),
                    _ => self.y = self.modify(5, self.y),
                }
            }
            // Comparing X and Y
            0xC8 | 0xAD | 0x1E | 0x3E | 0x5E | 0x7E => {
                let v = match op {
                    0xC8 | 0xAD => self.fetch(b),
                    0x1E | 0x5E => {
                        let a = self.fetch16(b);
                        b.read(a)
                    }
                    _ => {
                        let o = self.fetch(b);
                        self.load(b, o)
                    }
                };
                self.cmp(if matches!(op, 0xC8 | 0x1E | 0x3E) { self.x } else { self.y }, v);
            }
            // Bits, anywhere in the first 8K
            0x0A | 0x2A | 0x4A | 0x6A | 0x8A | 0xAA | 0xCA | 0xEA => {
                let a = self.fetch16(b);
                let (at, bit) = (a & 0x1FFF, a >> 13);
                let v = b.read(at);
                let on = v >> bit & 1 != 0;
                let c = self.psw & C != 0;
                match op {
                    0xCA => {
                        b.idle();
                        return b.write(at, v & !(1 << bit) | (c as u8) << bit);
                    }
                    0xEA => return b.write(at, v ^ 1 << bit),
                    0x0A | 0x2A | 0x8A => b.idle(),
                    _ => {}
                }
                self.flag(C, match op { 0x0A => c | on, 0x2A => c | !on, 0x4A => c & on, 0x6A => c & !on, 0x8A => c ^ on, _ => on });
            }
            // Words
            0x1A | 0x3A => {
                let o = self.fetch(b);
                let by = if op == 0x1A { 0xFFFF } else { 1u16 };
                let l = self.load(b, o) as u16;
                let low = l.wrapping_add(by);
                self.store(b, o, low as u8);
                let h = self.load(b, o.wrapping_add(1)) as u16;
                let r = (h << 8 | l).wrapping_add(by);
                self.store(b, o.wrapping_add(1), (r >> 8) as u8);
                self.flag(N, r & 0x8000 != 0);
                self.flag(Z, r == 0);
            }
            0x5A | 0x7A | 0x9A | 0xBA => {
                let o = self.fetch(b);
                let l = self.load(b, o);
                if op != 0x5A {
                    b.idle();
                }
                let h = self.load(b, o.wrapping_add(1));
                let v = (h as u16) << 8 | l as u16;
                let ya = (self.y as u16) << 8 | self.a as u16;
                match op {
                    0x5A => {
                        let r = ya.wrapping_sub(v);
                        self.flag(C, ya >= v);
                        self.flag(N, r & 0x8000 != 0);
                        self.flag(Z, r == 0);
                    }
                    0xBA => {
                        (self.a, self.y) = (l, h);
                        self.flag(N, v & 0x8000 != 0);
                        self.flag(Z, v == 0);
                    }
                    _ => {
                        let (l, h) = if op == 0x7A { (l, h) } else { (!l, !h) };
                        self.flag(C, op == 0x9A);
                        self.a = self.adc(self.a, l);
                        self.y = self.adc(self.y, h);
                        self.flag(Z, self.a == 0 && self.y == 0);
                    }
                }
            }
            0xDA => {
                let o = self.fetch(b);
                self.load(b, o);
                self.store(b, o, self.a);
                self.store(b, o.wrapping_add(1), self.y);
            }
            0xCF => {
                b.read(self.pc);
                (0..7).for_each(|_| b.idle());
                let r = self.y as u16 * self.a as u16;
                self.a = r as u8;
                self.y = self.nz((r >> 8) as u8);
            }
            0x9E => {
                b.read(self.pc);
                (0..10).for_each(|_| b.idle());
                let (ya, x) = ((self.y as u32) << 8 | self.a as u32, self.x as u32);
                self.flag(H, self.y & 15 >= self.x & 15);
                self.flag(V, self.y >= self.x);
                // (It only has room for nine bits of answer.)
                if (self.y as u32) < x << 1 {
                    (self.a, self.y) = ((ya / x) as u8, (ya % x) as u8);
                } else {
                    let over = ya - (x << 9);
                    (self.a, self.y) = ((255 - over as i32 / (256 - x as i32)) as u8, (x + over % (256 - x)) as u8);
                }
                self.nz(self.a);
            }
            0xDF | 0xBE => {
                b.read(self.pc);
                b.idle();
                let add = op == 0xDF;
                let by = |a: u8, n: u8| if add { a.wrapping_add(n) } else { a.wrapping_sub(n) };
                if (self.psw & C != 0) == add || self.a > 0x99 {
                    self.a = by(self.a, 0x60);
                    self.flag(C, add);
                }
                if (self.psw & H != 0) == add || self.a & 15 > 9 {
                    self.a = by(self.a, 6);
                }
                self.nz(self.a);
            }
            0x9F => {
                b.read(self.pc);
                (0..3).for_each(|_| b.idle());
                self.a = self.nz(self.a.rotate_left(4));
            }
            0x0E | 0x4E => {
                let a = self.fetch16(b);
                let v = b.read(a);
                self.nz(self.a.wrapping_sub(v));
                b.read(a);
                b.write(a, if op == 0x0E { v | self.a } else { v & !self.a });
            }
            // Loops
            0x2E | 0xDE => {
                let mut o = self.fetch(b);
                if op == 0xDE {
                    b.idle();
                    o = o.wrapping_add(self.x);
                }
                let v = self.load(b, o);
                b.idle();
                self.branch(b, v != self.a);
            }
            0x6E => {
                let o = self.fetch(b);
                let v = self.load(b, o).wrapping_sub(1);
                self.store(b, o, v);
                self.branch(b, v != 0);
            }
            0xFE => {
                b.read(self.pc);
                b.idle();
                self.y = self.y.wrapping_sub(1);
                self.branch(b, self.y != 0);
            }
            0x2F => self.branch(b, true),
            // Calls and jumps
            0x5F => self.pc = self.fetch16(b),
            0x1F => {
                let a = self.fetch16(b).wrapping_add(self.x as u16);
                b.idle();
                let l = b.read(a);
                self.pc = l as u16 | (b.read(a.wrapping_add(1)) as u16) << 8;
            }
            0x3F => {
                let a = self.fetch16(b);
                b.idle();
                self.push16(b, self.pc);
                b.idle();
                b.idle();
                self.pc = a;
            }
            0x4F => {
                let o = self.fetch(b);
                b.idle();
                self.push16(b, self.pc);
                b.idle();
                self.pc = 0xFF00 | o as u16;
            }
            0x0F => {
                b.read(self.pc);
                self.push16(b, self.pc);
                self.push(b, self.psw);
                b.idle();
                let l = b.read(0xFFDE);
                self.pc = l as u16 | (b.read(0xFFDF) as u16) << 8;
                self.psw = self.psw & !I | B;
            }
            0x6F | 0x7F => {
                b.read(self.pc);
                b.idle();
                if op == 0x7F {
                    self.psw = self.pull(b);
                }
                self.pc = self.pull16(b);
            }
            // The stack
            0x0D | 0x2D | 0x4D | 0x6D => {
                b.read(self.pc);
                self.push(b, [self.psw, self.a, self.x, self.y][group as usize]);
                b.idle();
            }
            0x8E | 0xAE | 0xCE | 0xEE => {
                b.read(self.pc);
                b.idle();
                let v = self.pull(b);
                match op { 0x8E => self.psw = v, 0xAE => self.a = v, 0xCE => self.x = v, _ => self.y = v }
            }
            // Flags
            0x20 | 0x40 | 0x60 | 0x80 | 0xA0 | 0xC0 | 0xE0 | 0xED => {
                b.read(self.pc);
                match op {
                    0x20 => self.flag(P, false),
                    0x40 => self.flag(P, true),
                    0x60 => self.flag(C, false),
                    0x80 => self.flag(C, true),
                    0xE0 => self.flag(V | H, false),
                    _ => {
                        b.idle();
                        match op { 0xED => self.psw ^= C, _ => self.flag(I, op == 0xA0) }
                    }
                }
            }
            0xEF | 0xFF => {
                b.read(self.pc);
                b.idle();
                self.stopped = true;
            }
            _ => {
                b.read(self.pc);
            }
        }
    }
}
