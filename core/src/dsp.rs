//! The S-DSP: eight voices of compressed samples, their envelopes, noise,
//! and an echo through a filter. It's worked out a sample at a time: 32,000
//! a second, 32 of the SPC700's cycles each.

use crate::state::{State, Sync};
use crate::sync_fields;

pub const VOICES: usize = 8;
const BUFFER: usize = 12;

#[rustfmt::skip]
const GAUSS: [i32; 512] = [
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1,1,1,1,1,1,1,1,1,1,1,2,2,2,2,2,2,2,3,3,3,3,3,4,4,4,4,4,5,5,5,5,6,6,6,6,7,7,7,8,8,8,9,9,9,10,10,10,
    11,11,11,12,12,13,13,14,14,15,15,15,16,16,17,17,18,19,19,20,20,21,21,22,23,23,24,24,25,26,27,27,28,29,29,30,31,32,32,33,34,35,36,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55,56,
    58,59,60,61,62,64,65,66,67,69,70,71,73,74,76,77,78,80,81,83,84,86,87,89,90,92,94,95,97,99,100,102,104,106,107,109,111,113,115,117,118,120,122,124,126,128,130,132,134,137,139,141,143,145,147,150,152,154,156,159,161,163,166,168,
    171,173,175,178,180,183,186,188,191,193,196,199,201,204,207,210,212,215,218,221,224,227,230,233,236,239,242,245,248,251,254,257,260,263,267,270,273,276,280,283,286,290,293,297,300,304,307,311,314,318,321,325,328,332,336,339,343,347,351,354,358,362,366,370,
    374,378,381,385,389,393,397,401,405,410,414,418,422,426,430,434,439,443,447,451,456,460,464,469,473,477,482,486,491,495,499,504,508,513,517,522,527,531,536,540,545,550,554,559,563,568,573,577,582,587,592,596,601,606,611,615,620,625,630,635,640,644,649,654,
    659,664,669,674,678,683,688,693,698,703,708,713,718,723,728,732,737,742,747,752,757,762,767,772,777,782,787,792,797,802,806,811,816,821,826,831,836,841,846,851,855,860,865,870,875,880,884,889,894,899,904,908,913,918,923,927,932,937,941,946,951,955,960,965,
    969,974,978,983,988,992,997,1001,1005,1010,1014,1019,1023,1027,1032,1036,1040,1045,1049,1053,1057,1061,1066,1070,1074,1078,1082,1086,1090,1094,1098,1102,1106,1109,1113,1117,1121,1125,1128,1132,1136,1139,1143,1146,1150,1153,1157,1160,1164,1167,1170,1174,1177,1180,1183,1186,1190,1193,1196,1199,1202,1205,1207,1210,
    1213,1216,1219,1221,1224,1227,1229,1232,1234,1237,1239,1241,1244,1246,1248,1251,1253,1255,1257,1259,1261,1263,1265,1267,1269,1270,1272,1274,1275,1277,1279,1280,1282,1283,1284,1286,1287,1288,1290,1291,1292,1293,1294,1295,1296,1297,1297,1298,1299,1300,1300,1301,1302,1302,1303,1303,1303,1304,1304,1304,1304,1304,1305,1305,
];

/// How many samples between steps of an envelope or the noise, for each rate.
const RATES: [u32; 32] = [30721, 2048, 1536, 1280, 1024, 768, 640, 512, 384, 320, 256, 192, 160, 128, 96, 80, 64, 48, 40, 32, 24, 20, 16, 12, 10, 8, 6, 5, 4, 3, 2, 1];
const COUNTER: u32 = 2048 * 5 * 3;

pub const ATTACK: u8 = 0;
pub const DECAY: u8 = 1;
pub const SUSTAIN: u8 = 2;
pub const RELEASE: u8 = 3;

#[derive(Clone, Copy, Default)]
pub struct Voice {
    buf: [i16; BUFFER],
    buf_pos: usize,
    /// Where it is in the four samples it has: 12 bits of fraction.
    position: u16,
    pub address: u16,
    offset: u16,
    header: u8,
    delay: u8,
    pub mode: u8,
    pub envelope: i32,
    hidden: i32,
    pub output: i32,
}
sync_fields!(Voice { buf, buf_pos, position, address, offset, header, delay, mode, envelope, hidden, output });

pub struct Dsp {
    pub regs: [u8; 128],
    pub voices: [Voice; VOICES],
    counter: u32,
    other: bool,
    new_kon: u8,
    kon: u8,
    koff: u8,
    noise: i32,
    history: [[i16; 2]; 8],
    history_at: usize,
    echo_at: u32,
    echo_length: u32,
    /// Voices the user's silenced (not part of the machine).
    pub muted: u8,
    /// Left and right in turn.
    pub output: Vec<i16>,
}

impl Default for Dsp {
    fn default() -> Self {
        let mut regs = [0; 128];
        regs[0x6C] = 0xE0;
        Dsp {
            regs, voices: [Voice { mode: RELEASE, offset: 1, ..Voice::default() }; VOICES], counter: 0, other: true, new_kon: 0, kon: 0, koff: 0, noise: 0x4000,
            history: [[0; 2]; 8], history_at: 0, echo_at: 0, echo_length: 0, muted: 0, output: Vec::new(),
        }
    }
}
impl Sync for Dsp {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.regs);
        self.voices.sync(s);
        self.counter.sync(s);
        self.other.sync(s);
        self.new_kon.sync(s);
        self.kon.sync(s);
        self.koff.sync(s);
        self.noise.sync(s);
        self.history.sync(s);
        self.history_at.sync(s);
        self.echo_at.sync(s);
        self.echo_length.sync(s);
        if s.loading() {
            // (Whatever a damaged file says, these stay inside their buffers.)
            self.history_at &= 7;
            self.voices.iter_mut().for_each(|v| { v.buf_pos %= BUFFER; v.position = v.position.min(0x7FFF); v.delay = v.delay.min(5); });
        }
    }
}

fn clamp(v: i32) -> i32 {
    v.clamp(-32768, 32767)
}

impl Dsp {
    pub fn read(&self, r: u8) -> u8 {
        self.regs[(r & 0x7F) as usize]
    }
    pub fn write(&mut self, r: u8, v: u8) {
        if r >= 0x80 {
            return;
        }
        self.regs[r as usize] = v;
        match r {
            0x4C => self.new_kon = v,
            0x7C => self.regs[0x7C] = 0,
            _ => {}
        }
    }

    /// Whether something at this rate moves on this sample.
    fn due(&self, rate: usize) -> bool {
        // (The three sorts of rate are out of step with each other.)
        let offset = match rate { 0 => 1, 30 | 31 => 0, r => [536, 0, 1040][r % 3] };
        (self.counter + offset) % RATES[rate] == 0
    }

    fn directory(&self, ram: &[u8], voice: usize, looped: bool) -> u16 {
        let at = ((self.regs[0x5D] as u16) << 8).wrapping_add(self.regs[voice * 16 + 4] as u16 * 4 + looped as u16 * 2);
        ram[at as usize] as u16 | (ram[at.wrapping_add(1) as usize] as u16) << 8
    }

    fn decode(v: &mut Voice, ram: &[u8]) {
        let (shift, filter) = (v.header >> 4, v.header >> 2 & 3);
        for i in 0..4u16 {
            let byte = ram[v.address.wrapping_add(v.offset + i / 2) as usize];
            let n = if i & 1 == 0 { byte as i8 >> 4 } else { (byte << 4) as i8 >> 4 } as i32;
            let mut s = if shift <= 12 { n << shift >> 1 } else { n >> 3 << 11 };
            let p1 = v.buf[(v.buf_pos + BUFFER - 1) % BUFFER] as i32;
            let p2 = v.buf[(v.buf_pos + BUFFER - 2) % BUFFER] as i32 >> 1;
            s += match filter {
                0 => 0,
                1 => (p1 >> 1) + (-p1 >> 5),
                2 => p1 - p2 + (p2 >> 4) + (p1 * -3 >> 6),
                _ => p1 - p2 + (p1 * -13 >> 7) + (p2 * 3 >> 4),
            };
            v.buf[v.buf_pos] = (clamp(s) * 2) as i16;
            v.buf_pos = (v.buf_pos + 1) % BUFFER;
        }
    }

    fn interpolate(v: &Voice) -> i32 {
        let o = (v.position >> 4 & 0xFF) as usize;
        let at = v.buf_pos + (v.position >> 12) as usize;
        let s = |i: usize| v.buf[(at + i) % BUFFER] as i32;
        let r = (GAUSS[255 - o] * s(0) >> 11) + (GAUSS[511 - o] * s(1) >> 11) + (GAUSS[256 + o] * s(2) >> 11);
        clamp(r as i16 as i32 + (GAUSS[o] * s(3) >> 11)) & !1
    }

    fn run_envelope(&mut self, n: usize) {
        let [adsr1, adsr2, gain] = [5, 6, 7].map(|r| self.regs[n * 16 + r]);
        let v = &mut self.voices[n];
        let mut e = v.envelope;
        if v.mode == RELEASE {
            v.envelope = (e - 8).max(0);
            return;
        }
        let rate;
        let mut level = adsr2;
        if adsr1 & 0x80 != 0 {
            if v.mode == ATTACK {
                rate = (adsr1 & 15) as usize * 2 + 1;
                e += if rate < 31 { 0x20 } else { 0x400 };
            } else {
                e -= 1;
                e -= e >> 8;
                rate = if v.mode == DECAY { (adsr1 >> 3 & 0x0E) as usize + 0x10 } else { (adsr2 & 31) as usize };
            }
        } else {
            level = gain;
            if gain < 0x80 {
                e = gain as i32 * 16;
                rate = 31;
            } else {
                rate = (gain & 31) as usize;
                match gain >> 5 {
                    4 => e -= 0x20,
                    5 => {
                        e -= 1;
                        e -= e >> 8;
                    }
                    6 => e += 0x20,
                    _ => e += if v.hidden as u32 >= 0x600 { 8 } else { 0x20 },
                }
            }
        }
        if v.mode == DECAY && e >> 8 == (level >> 5) as i32 {
            v.mode = SUSTAIN;
        }
        v.hidden = e;
        if !(0..=0x7FF).contains(&e) {
            e = e.clamp(0, 0x7FF);
            if v.mode == ATTACK {
                v.mode = DECAY;
            }
        }
        if self.due(rate) {
            self.voices[n].envelope = e;
        }
    }

    /// Makes one sample, reading (and, for the echo, writing) the sound memory.
    pub fn sample(&mut self, ram: &mut [u8]) {
        let flags = self.regs[0x6C];
        self.other = !self.other;
        if self.other {
            // Keys are looked at every other sample.
            self.new_kon &= !self.kon;
            self.kon = self.new_kon;
            self.koff = self.regs[0x5C];
        }
        self.counter = if self.counter == 0 { COUNTER - 1 } else { self.counter - 1 };
        if self.due((flags & 31) as usize) {
            self.noise = (self.noise << 13 ^ self.noise << 14) & 0x4000 ^ self.noise >> 1;
        }

        let (mut main, mut heard, mut echo) = ([0i32; 2], [0i32; 2], [0i32; 2]);
        let mut before = 0;
        for n in 0..VOICES {
            let (r, bit) = (n * 16, 1u8 << n);
            let mut pitch = (self.regs[r + 3] as i32 & 0x3F) << 8 | self.regs[r + 2] as i32;
            if n > 0 && self.regs[0x2D] & bit != 0 {
                pitch += (before >> 5) * pitch >> 10;
            }
            let start = self.directory(ram, n, false);
            let v = &mut self.voices[n];
            if v.delay > 0 {
                // It takes five samples to get going.
                if v.delay == 5 {
                    v.address = start;
                    v.offset = 1;
                    v.buf_pos = 0;
                    self.regs[0x7C] &= !bit;
                }
                v.envelope = 0;
                v.hidden = 0;
                v.delay -= 1;
                v.position = if v.delay & 3 != 0 { 0x4000 } else { 0 };
                pitch = 0;
            }
            let was_header = v.header;
            v.header = ram[v.address as usize];
            if v.delay == 4 {
                v.header = 0;
            }
            let mut out = Self::interpolate(v);
            if self.regs[0x3D] & bit != 0 {
                out = (self.noise * 2) as i16 as i32;
            }
            out = (out * v.envelope >> 11) & !1;
            v.output = out;
            before = out;
            self.regs[r + 8] = (v.envelope >> 4) as u8;
            self.regs[r + 9] = (out >> 8) as u8;
            let _ = was_header;
            if flags & 0x80 != 0 || v.header & 3 == 1 {
                v.mode = RELEASE;
                v.envelope = 0;
            }
            if self.other {
                if self.koff & bit != 0 {
                    v.mode = RELEASE;
                }
                if self.kon & bit != 0 {
                    v.delay = 5;
                    v.mode = ATTACK;
                }
            }
            if v.delay == 0 {
                self.run_envelope(n);
            }
            let v = &mut self.voices[n];
            if v.position >= 0x4000 {
                Self::decode(v, ram);
                v.offset += 2;
                if v.offset >= 9 {
                    v.offset = 1;
                    v.address = v.address.wrapping_add(9);
                    if v.header & 1 != 0 {
                        self.regs[0x7C] |= bit;
                        self.voices[n].address = self.directory(ram, n, true);
                    }
                }
            }
            let v = &mut self.voices[n];
            v.position = ((v.position & 0x3FFF) as i32 + pitch).clamp(0, 0x7FFF) as u16;
            for c in 0..2 {
                let amp = out * self.regs[r + c] as i8 as i32 >> 7;
                main[c] = clamp(main[c] + amp);
                if self.muted & bit == 0 {
                    heard[c] = clamp(heard[c] + amp);
                }
                if self.regs[0x4D] & bit != 0 {
                    echo[c] = clamp(echo[c] + amp);
                }
            }
        }

        // The echo: what went by a while ago, filtered, and put back in.
        let at = ((self.regs[0x6D] as u32) << 8).wrapping_add(self.echo_at) as u16;
        self.history_at = (self.history_at + 1) & 7;
        let mut out = [0i32; 2];
        for c in 0..2 {
            let a = at.wrapping_add(c as u16 * 2);
            let (l, h) = (a as usize, a.wrapping_add(1) as usize);
            self.history[self.history_at][c] = i16::from_le_bytes([ram[l], ram[h]]) >> 1;
            let tap = |i: usize| self.history[(self.history_at + i + 1) & 7][c] as i32 * self.regs[i * 16 + 15] as i8 as i32 >> 6;
            let sum = (0..7).map(tap).sum::<i32>() as i16 as i32;
            let filtered = clamp(sum + tap(7) as i16 as i32) & !1;
            let volume = |r: usize| self.regs[r + c * 16] as i8 as i32;
            out[c] = clamp((heard[c] * volume(0x0C) >> 7) as i16 as i32 + (filtered * volume(0x2C) >> 7) as i16 as i32);
            let back = clamp(echo[c] + (filtered * self.regs[0x0D] as i8 as i32 >> 7) as i16 as i32) & !1;
            if flags & 0x20 == 0 {
                [ram[l], ram[h]] = (back as i16).to_le_bytes();
            }
        }
        if self.echo_at == 0 {
            self.echo_length = (self.regs[0x7D] as u32 & 15) * 0x800;
        }
        self.echo_at += 4;
        if self.echo_at >= self.echo_length {
            self.echo_at = 0;
        }
        if flags & 0x40 != 0 {
            out = [0; 2];
        }
        self.output.extend(out.map(|v| v as i16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_curve_adds_up() {
        // The four taps a sample's made from always come to about 1 (2048).
        for i in 0..256 {
            let sum = GAUSS[255 - i] + GAUSS[511 - i] + GAUSS[256 + i] + GAUSS[i];
            assert!((2045..=2051).contains(&sum), "{i}: {sum}");
        }
        assert!(GAUSS.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] <= 6));
    }
}
