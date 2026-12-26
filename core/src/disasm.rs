//! The 65816's and SPC700's instructions, as text.

use crate::cpu::{Cpu, M, X};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Implied, Accumulator, ImmediateM, ImmediateX, Immediate8, Direct, DirectX, DirectY, Indirect, IndirectX, IndirectY, IndirectLong, IndirectLongY, Absolute, AbsoluteX, AbsoluteY,
    Long, LongX, JumpIndirect, JumpIndirectX, JumpIndirectLong, Stack, StackY, Relative, RelativeLong, Block, Push16,
}
use Mode::*;
impl Mode {
    /// Bytes after the opcode.
    pub fn size(self, p: u8) -> u32 {
        match self {
            Implied | Accumulator => 0,
            ImmediateM => if p & M != 0 { 1 } else { 2 },
            ImmediateX => if p & X != 0 { 1 } else { 2 },
            Absolute | AbsoluteX | AbsoluteY | JumpIndirect | JumpIndirectX | JumpIndirectLong | RelativeLong | Block | Push16 => 2,
            Long | LongX => 3,
            _ => 1,
        }
    }
}

const NAMES: &str = "\
brk ora cop ora tsb ora asl ora php ora asl phd tsb ora asl ora bpl ora ora ora trb ora asl ora clc ora inc tcs trb ora asl ora \
jsr and jsl and bit and rol and plp and rol pld bit and rol and bmi and and and bit and rol and sec and dec tsc bit and rol and \
rti eor wdm eor mvp eor lsr eor pha eor lsr phk jmp eor lsr eor bvc eor eor eor mvn eor lsr eor cli eor phy tcd jml eor lsr eor \
rts adc per adc stz adc ror adc pla adc ror rtl jmp adc ror adc bvs adc adc adc stz adc ror adc sei adc ply tdc jmp adc ror adc \
bra sta brl sta sty sta stx sta dey bit txa phb sty sta stx sta bcc sta sta sta sty sta stx sta tya sta txs txy stz sta stz sta \
ldy lda ldx lda ldy lda ldx lda tay lda tax plb ldy lda ldx lda bcs lda lda lda ldy lda ldx lda clv lda tsx tyx ldy lda ldx lda \
cpy cmp rep cmp cpy cmp dec cmp iny cmp dex wai cpy cmp dec cmp bne cmp cmp cmp pei cmp dec cmp cld cmp phx stp jml cmp dec cmp \
cpx sbc sep sbc cpx sbc inc sbc inx sbc nop xba cpx sbc inc sbc beq sbc sbc sbc pea sbc inc sbc sed sbc plx xce jsr sbc inc sbc";

pub fn name(op: u8) -> &'static str {
    NAMES.split(' ').nth(op as usize).unwrap()
}
pub fn mode(op: u8) -> Mode {
    match op {
        0x00 | 0x02 | 0x42 | 0xC2 | 0xE2 => return Immediate8,
        0x20 | 0x4C => return Absolute,
        0x22 | 0x5C => return Long,
        0x44 | 0x54 => return Block,
        0x62 | 0x82 => return RelativeLong,
        0x6C => return JumpIndirect,
        0x7C | 0xFC => return JumpIndirectX,
        0xDC => return JumpIndirectLong,
        0x80 => return Relative,
        0xD4 => return Indirect,
        0xF4 => return Push16,
        0x89 => return ImmediateM,
        0xA0 | 0xA2 | 0xC0 | 0xE0 => return ImmediateX,
        0x0A | 0x1A | 0x2A | 0x3A | 0x4A | 0x6A => return Accumulator,
        0x14 => return Direct,
        0x1C | 0x9C => return Absolute,
        0x96 | 0xB6 => return DirectY,
        0xBE => return AbsoluteY,
        0x40 | 0x60 => return Implied,
        _ => {}
    }
    match op & 0x1F {
        0x01 => IndirectX,
        0x03 => Stack,
        0x04..=0x06 => Direct,
        0x07 => IndirectLong,
        0x09 => ImmediateM,
        0x0C..=0x0E => Absolute,
        0x0F => Long,
        0x10 => Relative,
        0x11 => IndirectY,
        0x12 => Indirect,
        0x13 => StackY,
        0x14..=0x16 => DirectX,
        0x17 => IndirectLongY,
        0x19 => AbsoluteY,
        0x1C..=0x1E => AbsoluteX,
        0x1F => LongX,
        _ => Implied,
    }
}

pub struct Instruction {
    pub bytes: Vec<u8>,
    pub text: String,
    /// Where it goes to, if it's a jump, branch or call that says.
    pub target: Option<u32>,
    pub is_call: bool,
    /// The M and X flags after it, as far as can be told.
    pub p: u8,
}
impl Instruction {
    pub fn length(&self) -> u32 {
        self.bytes.len() as u32
    }
}

fn along(at: u32, by: u32) -> u32 {
    at & 0xFF_0000 | at.wrapping_add(by) & 0xFFFF
}

/// `p` says how wide the registers are; `label` names addresses; `db` is the data bank, for naming data.
pub fn disassemble(at: u32, p: u8, db: u8, read: &dyn Fn(u32) -> u8, label: &dyn Fn(u32) -> Option<String>) -> Instruction {
    let op = read(at);
    let mode = mode(op);
    let n = mode.size(p);
    let bytes: Vec<u8> = (0..=n).map(|i| read(along(at, i))).collect();
    let v = bytes[1..].iter().rev().fold(0u32, |v, b| v << 8 | *b as u32);
    let bank = at & 0xFF_0000;
    let name = name(op);
    let jumps = matches!(op, 0x20 | 0x22 | 0x4C | 0x5C);
    let data = (db as u32) << 16 | v;
    let mut target = None;
    let abs = |a: u32| label(a).unwrap_or(format!("${v:04X}"));
    // (A label for a long address needs telling apart from a shorter one.)
    let mut long = false;
    let mut far = |a: u32| match label(a) { Some(l) => { long = !jumps; l } None => format!("${a:06X}") };
    let args = match mode {
        Implied | Accumulator => String::new(),
        ImmediateM | ImmediateX | Immediate8 => format!("#${v:0w$X}", w = n as usize * 2),
        Push16 => format!("${v:04X}"),
        Direct => format!("${v:02X}"),
        DirectX => format!("${v:02X},x"),
        DirectY => format!("${v:02X},y"),
        Indirect => format!("(${v:02X})"),
        IndirectX => format!("(${v:02X},x)"),
        IndirectY => format!("(${v:02X}),y"),
        IndirectLong => format!("[${v:02X}]"),
        IndirectLongY => format!("[${v:02X}],y"),
        Absolute if jumps => {
            target = Some(bank | v);
            abs(bank | v)
        }
        Absolute => abs(data),
        AbsoluteX => format!("{},x", abs(data)),
        AbsoluteY => format!("{},y", abs(data)),
        Long => {
            if jumps {
                target = Some(v);
            }
            far(v)
        }
        LongX => format!("{},x", far(v)),
        JumpIndirect => format!("({})", abs(v)),
        JumpIndirectX => format!("({},x)", abs(bank | v)),
        JumpIndirectLong => format!("[{}]", abs(v)),
        Stack => format!("${v:02X},s"),
        StackY => format!("(${v:02X},s),y"),
        Relative | RelativeLong => {
            let off = if mode == Relative { v as u8 as i8 as u32 } else { v as u16 as i16 as u32 };
            let t = along(at, off.wrapping_add(n + 1));
            target = Some(t).filter(|_| op != 0x62);
            label(t).unwrap_or(format!("${:04X}", t & 0xFFFF))
        }
        Block => format!("${:02X},${:02X}", v >> 8, v & 0xFF),
    };
    let name = if long { format!("{name}.l") } else { name.into() };
    let text = if args.is_empty() { name } else { format!("{name:<5} {args}") };
    let p = match op { 0xC2 => p & !(v as u8 & 0x30), 0xE2 => p | v as u8 & 0x30, _ => p };
    Instruction { bytes, text, target, is_call: matches!(op, 0x20 | 0x22 | 0xFC), p }
}

/// The address an instruction's about to use, and how many bytes there; or none, for ones that don't.
pub fn address(c: &Cpu, read: &dyn Fn(u32) -> u8) -> Option<(u32, u32)> {
    let at = c.at();
    let op = read(at);
    let m = mode(op);
    let v = (1..=m.size(c.p)).rev().fold(0u32, |v, i| v << 8 | read(along(at, i)) as u32);
    let db = (c.db as u32) << 16;
    let word = |a: u32| read(a & 0xFFFF) as u32 | (read(a + 1 & 0xFFFF) as u32) << 8;
    let d = |o: u32| (c.d as u32).wrapping_add(o) & 0xFFFF;
    let (x, y) = (c.x as u32, c.y as u32);
    let a = match m {
        Direct => d(v),
        DirectX => d(v + x),
        DirectY => d(v + y),
        Indirect => db + word(d(v)),
        IndirectX => db + word(d(v + x)),
        IndirectY => db + word(d(v)) + y,
        IndirectLong => word(d(v)) | (read(d(v + 2)) as u32) << 16,
        IndirectLongY => (word(d(v)) | (read(d(v + 2)) as u32) << 16) + y,
        Absolute if !matches!(op, 0x20 | 0x4C) => db + v,
        AbsoluteX => db + v + x,
        AbsoluteY => db + v + y,
        Long if !matches!(op, 0x22 | 0x5C) => v,
        LongX => v + x,
        Stack => (c.s as u32 + v) & 0xFFFF,
        StackY => db + word(c.s as u32 + v) + y,
        _ => return None,
    } & 0xFF_FFFF;
    let index = matches!(name(op), "ldx" | "ldy" | "stx" | "sty" | "cpx" | "cpy");
    Some((a, if if index { c.x8() } else { c.m8() } { 1 } else { 2 }))
}

// MARK: The SPC700

/// In order. In the operands: d a direct address, s the one it's from, i a number, a an address, r a branch, b a bit of memory, u in the last page.
pub const SPC: &str = "\
nop|tcall 0|set1 d.0|bbs d.0,r|or A,d|or A,!a|or A,(X)|or A,[d+X]|or A,#i|or d,s|or1 C,b|asl d|asl !a|push PSW|tset1 !a|brk|\
bpl r|tcall 1|clr1 d.0|bbc d.0,r|or A,d+X|or A,!a+X|or A,!a+Y|or A,[d]+Y|or d,#i|or (X),(Y)|decw d|asl d+X|asl A|dec X|cmp X,!a|jmp [!a+X]|\
clrp|tcall 2|set1 d.1|bbs d.1,r|and A,d|and A,!a|and A,(X)|and A,[d+X]|and A,#i|and d,s|or1 C,/b|rol d|rol !a|push A|cbne d,r|bra r|\
bmi r|tcall 3|clr1 d.1|bbc d.1,r|and A,d+X|and A,!a+X|and A,!a+Y|and A,[d]+Y|and d,#i|and (X),(Y)|incw d|rol d+X|rol A|inc X|cmp X,d|call !a|\
setp|tcall 4|set1 d.2|bbs d.2,r|eor A,d|eor A,!a|eor A,(X)|eor A,[d+X]|eor A,#i|eor d,s|and1 C,b|lsr d|lsr !a|push X|tclr1 !a|pcall u|\
bvc r|tcall 5|clr1 d.2|bbc d.2,r|eor A,d+X|eor A,!a+X|eor A,!a+Y|eor A,[d]+Y|eor d,#i|eor (X),(Y)|cmpw YA,d|lsr d+X|lsr A|mov X,A|cmp Y,!a|jmp !a|\
clrc|tcall 6|set1 d.3|bbs d.3,r|cmp A,d|cmp A,!a|cmp A,(X)|cmp A,[d+X]|cmp A,#i|cmp d,s|and1 C,/b|ror d|ror !a|push Y|dbnz d,r|ret|\
bvs r|tcall 7|clr1 d.3|bbc d.3,r|cmp A,d+X|cmp A,!a+X|cmp A,!a+Y|cmp A,[d]+Y|cmp d,#i|cmp (X),(Y)|addw YA,d|ror d+X|ror A|mov A,X|cmp Y,d|reti|\
setc|tcall 8|set1 d.4|bbs d.4,r|adc A,d|adc A,!a|adc A,(X)|adc A,[d+X]|adc A,#i|adc d,s|eor1 C,b|dec d|dec !a|mov Y,#i|pop PSW|mov d,#i|\
bcc r|tcall 9|clr1 d.4|bbc d.4,r|adc A,d+X|adc A,!a+X|adc A,!a+Y|adc A,[d]+Y|adc d,#i|adc (X),(Y)|subw YA,d|dec d+X|dec A|mov X,SP|div YA,X|xcn A|\
ei|tcall 10|set1 d.5|bbs d.5,r|sbc A,d|sbc A,!a|sbc A,(X)|sbc A,[d+X]|sbc A,#i|sbc d,s|mov1 C,b|inc d|inc !a|cmp Y,#i|pop A|mov (X)+,A|\
bcs r|tcall 11|clr1 d.5|bbc d.5,r|sbc A,d+X|sbc A,!a+X|sbc A,!a+Y|sbc A,[d]+Y|sbc d,#i|sbc (X),(Y)|movw YA,d|inc d+X|inc A|mov SP,X|das A|mov A,(X)+|\
di|tcall 12|set1 d.6|bbs d.6,r|mov d,A|mov !a,A|mov (X),A|mov [d+X],A|cmp X,#i|mov !a,X|mov1 b,C|mov d,Y|mov !a,Y|mov X,#i|pop X|mul YA|\
bne r|tcall 13|clr1 d.6|bbc d.6,r|mov d+X,A|mov !a+X,A|mov !a+Y,A|mov [d]+Y,A|mov d,X|mov d+Y,X|movw d,YA|mov d+X,Y|dec Y|mov A,Y|cbne d+X,r|daa A|\
clrv|tcall 14|set1 d.7|bbs d.7,r|mov A,d|mov A,!a|mov A,(X)|mov A,[d+X]|mov A,#i|mov X,!a|not1 b|mov Y,d|mov Y,!a|notc|pop Y|sleep|\
beq r|tcall 15|clr1 d.7|bbc d.7,r|mov A,d+X|mov A,!a+X|mov A,!a+Y|mov A,[d]+Y|mov X,d|mov X,d+Y|mov d,s|mov Y,d+X|inc Y|mov Y,A|dbnz Y,r|stop";

pub fn spc_template(op: u8) -> &'static str {
    SPC.split('|').nth(op as usize).unwrap()
}
/// The operand letters of a template, in the order their bytes come.
pub fn spc_order(args: &str) -> Vec<char> {
    let mut v: Vec<char> = args.chars().filter(|c| "dsiarbu".contains(*c)).collect();
    // (What it's from is before where it's going.)
    if v.contains(&'s') || v == ['d', 'i'] {
        v.reverse();
    }
    v
}

pub fn disassemble_spc(at: u16, read: &dyn Fn(u16) -> u8) -> Instruction {
    let op = read(at);
    let t = spc_template(op);
    let (name, args) = t.split_once(' ').unwrap_or((t, ""));
    let order = spc_order(args);
    let mut bytes = vec![op];
    let mut next = || {
        let b = read(at.wrapping_add(bytes.len() as u16));
        bytes.push(b);
        b as u16
    };
    let mut values = vec![];
    for c in &order {
        values.push((*c, if matches!(c, 'a' | 'b') { let l = next(); l | next() << 8 } else { next() }));
    }
    let end = at.wrapping_add(bytes.len() as u16);
    let mut target = None;
    let text: String = args.chars().map(|c| {
        let Some((_, v)) = values.iter().find(|v| v.0 == c) else { return c.to_lowercase().to_string() };
        match c {
            'a' => {
                if matches!(op, 0x3F | 0x5F) {
                    target = Some(*v as u32);
                }
                format!("${v:04X}")
            }
            'b' => format!("${:04X}.{}", v & 0x1FFF, v >> 13),
            'u' => format!("$FF{v:02X}"),
            'r' => {
                let to = end.wrapping_add(*v as u8 as i8 as u16);
                target = Some(to as u32);
                format!("${to:04X}")
            }
            _ => format!("${v:02X}"),
        }
    }).collect();
    Instruction { bytes, text: if text.is_empty() { name.into() } else { format!("{name:<5} {text}") }, target, is_call: matches!(op, 0x3F | 0x4F), p: 0 }
}
