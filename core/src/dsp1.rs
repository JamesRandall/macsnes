//! The DSP-1: the maths chip in Super Mario Kart and Pilotwings. This does
//! what its program does, sum for sum, without needing a copy of it; its
//! tables are worked out rather than read from the chip.

use crate::sync_fields;

fn sine(i: usize) -> i32 {
    // (Truncated, and never quite 1, as the chip's table is.)
    ((i as f64 * std::f64::consts::PI / 128.0).sin() * 32767.0) as i32
}
fn small(i: i32) -> i32 {
    (i as f64 * std::f64::consts::PI) as i32
}
fn sin(a: i16) -> i16 {
    if a == i16::MIN {
        return 0;
    }
    if a < 0 {
        return -sin(-a);
    }
    let a = a as i32;
    (sine(a as usize >> 8) + (small(a & 0xFF) * sine(0x40 + (a as usize >> 8)) >> 15)).min(32767) as i16
}
fn cos(a: i16) -> i16 {
    if a == i16::MIN {
        return i16::MIN;
    }
    let a = (a as i32).abs();
    let s = sine(0x40 + (a as usize >> 8)) - (small(a & 0xFF) * sine(a as usize >> 8) >> 15);
    if s < -32768 { -32767 } else { s as i16 }
}
/// A product of two fractions.
fn mul(a: i16, b: i16) -> i16 {
    (a as i32 * b as i32 >> 15) as i16
}
/// One over a number with an exponent.
fn inverse(c: i16, e: i16) -> (i16, i16) {
    if c == 0 {
        return (0x7FFF, 0x2F);
    }
    let (mut c, mut e, minus) = ((c as i32).abs().min(32767), e, c < 0);
    while c < 0x4000 {
        c <<= 1;
        e -= 1;
    }
    let r = if c == 0x4000 {
        if minus {
            e -= 1;
            -0x4000
        } else {
            0x7FFF
        }
    } else {
        let guess = ((1u32 << 29) as f64 / (0x4000 + ((c - 0x4000) >> 7) * 128) as f64).round().min(32767.0) as i32;
        let mut i = guess;
        for _ in 0..2 {
            i = ((i + (-i * (c * i >> 15) >> 15)) << 1) as i16 as i32;
        }
        if minus { -i } else { i }
    };
    (r as i16, 1 - e)
}
/// How far a number can go to the left.
fn room(m: i32) -> i16 {
    let mut i = 0x4000;
    let mut e = 0;
    while i != 0 && (m & i != 0) == (m < 0) {
        i >>= 1;
        e += 1;
    }
    e
}
fn normalise(m: i16, e: &mut i16) -> i16 {
    let n = room(m as i32);
    *e -= n;
    ((m as i32) << n) as i16
}
fn normalise_double(p: i32) -> (i16, i16) {
    let (n, m) = (p & 0x7FFF, p >> 15);
    let mut e = room(m as i16 as i32);
    let c = if e == 0 { m } else if e < 15 { (m << e) + (n << e >> 15) } else {
        let mut i = 0x4000;
        while i != 0 && (n & i != 0) == (m < 0) {
            i >>= 1;
            e += 1;
        }
        if e > 15 { n << (e - 15) } else { (m << 15) + n }
    };
    (c as i16, e)
}
fn truncate(c: i16, e: i16) -> i16 {
    match e {
        1.. => if c > 0 { 32767 } else if c < 0 { -32767 } else { c },
        0 => c,
        _ => (c as i32 >> (-e).min(31)) as i16,
    }
}

#[derive(Clone, Default)]
pub struct Dsp1 {
    input: [i16; 8],
    output: [i16; 8],
    pub command: u8,
    /// Bytes still to come in, and to go out, and how far along each is.
    to_come: u8,
    to_go: u8,
    at: u8,
    busy: bool,
    pub commands: u64,
    matrix: [[[i16; 3]; 3]; 3],
    centre: [i16; 3],
    g: [i16; 3],
    n: [i16; 3],
    les: i16,
    c_les: i16,
    e_les: i16,
    plane_c: i16,
    plane_e: i16,
    sin_aas: i16,
    cos_aas: i16,
    sin_azs: i16,
    cos_azs: i16,
    sec1: (i16, i16),
    sec2: (i16, i16),
    v_offset: i16,
}
sync_fields!(Dsp1 { input, output, command, to_come, to_go, at, busy, commands, matrix, centre, g, n, les, c_les, e_les, plane_c, plane_e, sin_aas, cos_aas, sin_azs, cos_azs, sec1, sec2, v_offset });

impl Dsp1 {
    pub fn status(&self) -> u8 {
        0x80
    }
    pub fn peek(&self) -> u8 {
        if self.to_go == 0 { 0x80 } else { self.output[(self.at / 2 & 7) as usize].to_le_bytes()[(self.at & 1) as usize] }
    }
    pub fn read(&mut self) -> u8 {
        let v = self.peek();
        if self.to_go > 0 {
            self.at += 1;
            self.to_go -= 1;
            if self.to_go == 0 && matches!(self.command & 0xCF, 0x0A) {
                // The raster goes on, a line at a time, until something else is asked for.
                self.input[0] = self.input[0].wrapping_add(1);
                self.raster();
                (self.at, self.to_go) = (0, 8);
            }
        }
        v
    }
    pub fn write(&mut self, v: u8) {
        if !self.busy {
            // (There's no answer to wait for in the raster's case.)
            let n = match v & 0x3F {
                0x00 | 0x20 | 0x10 | 0x30 | 0x04 | 0x24 | 0x0E | 0x1E | 0x2E | 0x3E => 2,
                0x08 | 0x28 | 0x0C | 0x2C | 0x06 | 0x16 | 0x26 | 0x36 => 3,
                0x09 | 0x0D | 0x39 | 0x3D | 0x19 | 0x1D | 0x29 | 0x2D | 0x03 | 0x33 | 0x13 | 0x23 | 0x0B | 0x3B | 0x1B | 0x2B => 3,
                0x18 | 0x38 | 0x01 | 0x05 | 0x31 | 0x35 | 0x11 | 0x15 | 0x21 | 0x25 => 4,
                0x1C | 0x3C | 0x14 | 0x34 => 6,
                0x02 | 0x12 | 0x22 | 0x32 => 7,
                0x0A | 0x1A | 0x2A | 0x3A | 0x07 | 0x0F | 0x2F | 0x1F | 0x27 | 0x37 | 0x3F | 0x17 => 1,
                _ => 0,
            };
            if v & 0x80 != 0 || n == 0 {
                return;
            }
            self.command = v;
            (self.to_come, self.to_go, self.at, self.busy) = (n * 2, 0, 0, true);
            return;
        }
        let i = (self.at / 2) as usize & 7;
        let mut b = self.input[i].to_le_bytes();
        b[(self.at & 1) as usize] = v;
        self.input[i] = i16::from_le_bytes(b);
        self.at += 1;
        self.to_come -= 1;
        if self.to_come == 0 {
            self.busy = false;
            self.at = 0;
            self.commands += 1;
            self.to_go = self.run() * 2;
        }
    }

    /// Does what's been asked, and says how many numbers there are to read.
    fn run(&mut self) -> u8 {
        let [a, b, c, d, e, f, ..] = self.input;
        let o = &mut self.output;
        match self.command & 0x3F {
            0x00 => {
                o[0] = mul(a, b);
                1
            }
            0x20 => {
                o[0] = mul(a, b).wrapping_add(1);
                1
            }
            0x10 | 0x30 => {
                (o[0], o[1]) = inverse(a, b);
                2
            }
            0x04 | 0x24 => {
                (o[0], o[1]) = (mul(sin(a), b), mul(cos(a), b));
                2
            }
            0x08 => {
                let s = Self::square(a, b, c).wrapping_shl(1);
                (o[0], o[1]) = (s as i16, (s >> 16) as i16);
                2
            }
            0x18 | 0x38 => {
                let s = Self::square(a, b, c).wrapping_sub(d as i32 * d as i32) >> 15;
                o[0] = (s + (self.command & 0x20 != 0) as i32) as i16;
                1
            }
            0x28 => {
                let s = Self::square(a, b, c);
                o[0] = if s == 0 { 0 } else {
                    let (mut c, e) = normalise_double(s);
                    if e & 1 != 0 {
                        c = mul(c, 0x4000);
                    }
                    let at = c as i32 * 0x40 >> 15;
                    let node = |p: i32| ((p as f64 / 64.0).sqrt() * 32767.0) as i32;
                    (((node(at + 1) - node(at)) * (c as i32 & 0x1FF) >> 9) + node(at) >> (e >> 1)) as i16
                };
                1
            }
            0x0C | 0x2C => {
                let (s, k) = (sin(a), cos(a));
                (o[0], o[1]) = (mul(c, s).wrapping_add(mul(b, k)), mul(c, k).wrapping_sub(mul(b, s)));
                2
            }
            0x1C | 0x3C => {
                // Turned about Z, then Y, then X.
                let (x1, y1) = (mul(e, sin(a)).wrapping_add(mul(d, cos(a))), mul(e, cos(a)).wrapping_sub(mul(d, sin(a))));
                let (z1, x2) = (mul(x1, sin(b)).wrapping_add(mul(f, cos(b))), mul(x1, cos(b)).wrapping_sub(mul(f, sin(b))));
                (o[0], o[1], o[2]) = (x2, mul(z1, sin(c)).wrapping_add(mul(y1, cos(c))), mul(z1, cos(c)).wrapping_sub(mul(y1, sin(c))));
                3
            }
            0x14 | 0x34 => {
                self.gyrate();
                3
            }
            0x01 | 0x05 | 0x31 | 0x35 | 0x11 | 0x15 | 0x21 | 0x25 => {
                let which = match self.command & 0x30 { 0x10 => 1, 0x20 => 2, _ => 0 };
                self.matrix[which] = attitude(a, b, c, d);
                0
            }
            k @ (0x09 | 0x0D | 0x39 | 0x3D | 0x19 | 0x1D | 0x29 | 0x2D | 0x03 | 0x33 | 0x13 | 0x23 | 0x0B | 0x3B | 0x1B | 0x2B) => {
                let m = &self.matrix[match k & 0x30 { 0x10 => 1, 0x20 => 2, _ => 0 }];
                let v = [a, b, c];
                match k & 0x0F {
                    0x03 => {
                        for i in 0..3 {
                            o[i] = (0..3).fold(0, |s: i16, j| s.wrapping_add(mul(v[j], m[j][i])));
                        }
                        3
                    }
                    0x0B => {
                        o[0] = ((0..3).fold(0i32, |s, j| s.wrapping_add(v[j] as i32 * m[0][j] as i32)) >> 15) as i16;
                        1
                    }
                    _ => {
                        for i in 0..3 {
                            o[i] = (0..3).fold(0, |s: i16, j| s.wrapping_add(mul(v[j], m[i][j])));
                        }
                        3
                    }
                }
            }
            0x02 | 0x12 | 0x22 | 0x32 => {
                self.parameter();
                4
            }
            0x0A | 0x1A | 0x2A | 0x3A => {
                self.raster();
                4
            }
            0x06 | 0x16 | 0x26 | 0x36 => {
                self.project();
                3
            }
            0x0E | 0x1E | 0x2E | 0x3E => {
                self.target();
                2
            }
            0x2F | 0x27 => {
                o[0] = 0x100;
                1
            }
            _ => {
                // (Its memory test: all's well.)
                o[0] = 0;
                1
            }
        }
    }

    fn square(x: i16, y: i16, z: i16) -> i32 {
        let s = |v: i16| v as i32 * v as i32;
        s(x).wrapping_add(s(y)).wrapping_add(s(z))
    }

    fn gyrate(&mut self) {
        let [zr, xr, yr, u, f, l, ..] = self.input;
        let (sec, e_sec) = inverse(cos(xr), 0);
        let (c, e) = normalise_double((u as i32 * cos(yr) as i32).wrapping_sub(f as i32 * sin(yr) as i32));
        let mut e = e_sec - e;
        let c = normalise(mul(c, sec), &mut e);
        self.output[0] = zr.wrapping_add(truncate(c, e));
        self.output[1] = xr.wrapping_add(mul(u, sin(yr))).wrapping_add(mul(f, cos(yr)));
        let (c, e) = normalise_double((u as i32 * cos(yr) as i32).wrapping_add(f as i32 * sin(yr) as i32));
        let mut e = e_sec - e;
        let s = normalise(sin(xr), &mut e);
        let tan = mul(sec, s);
        let c = normalise(mul(c, tan).wrapping_neg(), &mut e);
        self.output[2] = yr.wrapping_add(truncate(c, e)).wrapping_add(l);
    }

    /// Where the eye is and which way it looks, for the ones that follow.
    fn parameter(&mut self) {
        /// How far over it can look before the horizon's infinitely far, by how high it is.
        const MOST: [i16; 16] = [0x38B4, 0x38B7, 0x38BA, 0x38BE, 0x38C0, 0x38C4, 0x38C7, 0x38CA, 0x38CE, 0x38D0, 0x38D4, 0x38D7, 0x38DA, 0x38DD, 0x38E0, 0x38E4];
        let [fx, fy, fz, lfe, les, aas, mut azs, _] = self.input;
        (self.sin_aas, self.cos_aas, self.sin_azs, self.cos_azs) = (sin(aas), cos(aas), sin(azs), cos(azs));
        self.n = [mul(self.sin_azs, self.sin_aas.wrapping_neg()), mul(self.sin_azs, self.cos_aas), mul(self.cos_azs, 0x7FFF)];
        for (i, f) in [fx, fy, fz].into_iter().enumerate() {
            self.centre[i] = f.wrapping_add(mul(lfe, self.n[i]));
            self.g[i] = self.centre[i].wrapping_sub(mul(les, self.n[i]));
        }
        self.les = les;
        self.e_les = 0;
        self.c_les = normalise(les, &mut self.e_les);
        let mut e = 0;
        let c = normalise(self.centre[2], &mut e);
        (self.plane_c, self.plane_e) = (c, e);
        let mut most = MOST[(-e).clamp(0, 15) as usize];
        let mut held = azs;
        if held < 0 {
            most = -most;
            held = held.max(most + 1);
        } else {
            held = held.min(most);
        }
        let (sin_h, mut cos_h) = (sin(held), cos(held));
        self.sec1 = inverse(cos_h, 0);
        let c = normalise(mul(c, self.sec1.0), &mut e);
        e += self.sec1.1;
        let c = mul(truncate(c, e), sin_h);
        self.centre[0] = self.centre[0].wrapping_add(mul(c, self.sin_aas));
        self.centre[1] = self.centre[1].wrapping_sub(mul(c, self.cos_aas));
        let mut vof = 0i16;
        if azs != held || azs == most {
            // Further over than that: the picture's moved down instead. (These are the starts of tan and sec's series.)
            azs = azs.max(-32767);
            let mut c = azs.wrapping_sub(most);
            if c >= 0 {
                c -= 1;
            }
            let aux = !(c << 2);
            let t = mul(mul(aux, 0x14AC), aux).wrapping_add(0x6488);
            vof = vof.wrapping_sub(mul(mul(t, aux), les));
            let c = mul(aux, aux);
            let s = mul(c, 0x0A26).wrapping_add(0x277A);
            cos_h = cos_h.wrapping_add(mul(mul(c, s), cos_h));
        }
        self.v_offset = mul(les, cos_h);
        let (csec, mut e) = inverse(sin_h, 0);
        let c = normalise(self.v_offset, &mut e);
        let mut c = normalise(mul(c, csec), &mut e);
        if c == i16::MIN {
            c >>= 1;
            e += 1;
        }
        self.sec2 = inverse(cos_h, 0);
        self.output[..4].copy_from_slice(&[vof, truncate(-c, e), self.centre[0], self.centre[1]]);
    }

    /// Mode 7's matrix for a line of the ground.
    fn raster(&mut self) {
        let (c, mut e) = inverse(mul(self.input[0], self.sin_azs).wrapping_add(self.v_offset), 7);
        e += self.plane_e;
        let c1 = mul(c, self.plane_c);
        let mut e1 = e + self.sec2.1;
        let c = normalise(c1, &mut e);
        let c = truncate(c, e);
        self.output[0] = mul(c, self.cos_aas);
        self.output[2] = mul(c, self.sin_aas);
        let c = normalise(mul(c1, self.sec2.0), &mut e1);
        let c = truncate(c, e1);
        self.output[1] = mul(c, self.sin_aas.wrapping_neg());
        self.output[3] = mul(c, self.cos_aas);
    }

    /// Where something in the world is on the screen, and how big.
    fn project(&mut self) {
        let mut p = [0i16; 3];
        let mut es = [0i16; 3];
        for i in 0..3 {
            let (c, e) = normalise_double(self.input[i] as i32 - self.g[i] as i32);
            (p[i], es[i]) = (c >> 1, e - 1);
        }
        let least = *es.iter().min().unwrap();
        for i in 0..3 {
            p[i] >>= (es[i] - least).min(15);
        }
        let [px, py, pz] = p;
        let [nx, ny, nz] = self.n;
        let along = mul(px, nx).wrapping_neg().wrapping_add(mul(py, ny).wrapping_neg()).wrapping_add(mul(pz, nz).wrapping_neg());
        let e = 16 - least;
        let mut a = along as i32;
        a = if e >= 0 { a.wrapping_shl(e as u32) } else { a >> -e };
        if a == -1 {
            a = 0;
        }
        a >>= 1;
        let (c, e2) = normalise_double((self.les as u16 as i32).wrapping_add(a));
        let e2 = 15 - e2;
        let (c4, mut e4) = inverse(c, 0);
        let c2 = mul(c4, self.c_les);
        let place = |v: i16| {
            let mut e7 = 0;
            let c = normalise(mul(v, c2), &mut e7);
            truncate(c, self.e_les - e2 + e + e7)
        };
        let h = mul(px, mul(self.cos_aas, 0x7FFF)).wrapping_add(mul(py, mul(self.sin_aas, 0x7FFF)));
        let v = mul(px, mul(self.cos_azs, self.sin_aas.wrapping_neg())).wrapping_add(mul(py, mul(self.cos_azs, self.cos_aas))).wrapping_add(mul(pz, mul(self.sin_azs.wrapping_neg(), 0x7FFF)));
        self.output[0] = place(h);
        self.output[1] = place(v);
        let c6 = normalise(c2, &mut e4);
        self.output[2] = truncate(c6, e4 + self.e_les - e2 - 7);
    }

    /// What part of the ground is at a place on the screen.
    fn target(&mut self) {
        let [h, v, ..] = self.input;
        let (c, mut e) = inverse(mul(v, self.sin_azs).wrapping_add(self.v_offset), 8);
        e += self.plane_e;
        let c1 = mul(c, self.plane_c);
        let mut e1 = e + self.sec1.1;
        let c = normalise(c1, &mut e);
        let c = mul(truncate(c, e), h << 8);
        let x = self.centre[0].wrapping_add(mul(c, self.cos_aas));
        // (Taken away, where the raster adds it: so the chip does.)
        let y = self.centre[1].wrapping_sub(mul(c, self.sin_aas));
        let c = normalise(mul(c1, self.sec1.0), &mut e1);
        let c = mul(truncate(c, e1), v << 8);
        self.output[0] = x.wrapping_add(mul(c, self.sin_aas.wrapping_neg()));
        self.output[1] = y.wrapping_add(mul(c, self.cos_aas));
    }
}

fn attitude(m: i16, z: i16, y: i16, x: i16) -> [[i16; 3]; 3] {
    let m = m >> 1;
    let ((sz, cz), (sy, cy), (sx, cx)) = ((sin(z), cos(z)), (sin(y), cos(y)), (sin(x), cos(x)));
    let (ms, mc) = (mul(m, sz), mul(m, cz));
    [
        [mul(mc, cy), mul(ms, cy).wrapping_neg(), mul(m, sy)],
        [mul(ms, cx).wrapping_add(mul(mul(mc, sx), sy)), mul(mc, cx).wrapping_sub(mul(mul(ms, sx), sy)), mul(mul(m, sx), cy).wrapping_neg()],
        [mul(ms, sx).wrapping_sub(mul(mul(mc, cx), sy)), mul(mc, sx).wrapping_add(mul(mul(ms, cx), sy)), mul(mul(m, cx), cy)],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ask(d: &mut Dsp1, command: u8, input: &[i16], n: usize) -> Vec<i16> {
        d.write(command);
        input.iter().flat_map(|v| v.to_le_bytes()).for_each(|b| d.write(b));
        (0..n).map(|_| i16::from_le_bytes([d.read(), d.read()])).collect()
    }
    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} isn’t near {b}");
    }

    #[test]
    fn sums() {
        let mut d = Dsp1::default();
        assert_eq!(ask(&mut d, 0x00, &[0x4000, 0x2000], 1), [0x1000]);
        for v in [3i16, 100, -77, 12345, -32768, 0x4000, -0x4000] {
            let r = ask(&mut d, 0x10, &[v, 0], 2);
            let got = r[0] as f64 / 32768.0 * 2f64.powi(r[1] as i32);
            near(got * v as f64 / 32768.0, 1.0, 0.001);
        }
        for a in (-32000..32000i16).step_by(997) {
            let r = ask(&mut d, 0x04, &[a, 20000], 2);
            let t = a as f64 * std::f64::consts::PI / 32768.0;
            near(r[0] as f64, t.sin() * 20000.0, 8.0);
            near(r[1] as f64, t.cos() * 20000.0, 8.0);
        }
        near(ask(&mut d, 0x28, &[3000, 4000, 12000], 1)[0] as f64, 13000.0, 30.0);
        // Turned one way and back again.
        d.write(0x01);
        [0x7FFFi16, 5000, -9000, 12000].iter().flat_map(|v| v.to_le_bytes()).for_each(|b| d.write(b));
        let r = ask(&mut d, 0x0D, &[8000, -4000, 2000], 3);
        let back = ask(&mut d, 0x03, &r, 3);
        for (a, b) in back.iter().zip([8000, -4000, 2000]) {
            near(*a as f64 * 4.0, b as f64, 40.0);
        }
    }

    #[test]
    fn a_view_of_the_ground() {
        // (Facing straight ahead: the chip has a sign the other way round in where it’s targeted, which shows when it’s turned.)
        // Looking over the ground as a kart does: what's projected onto the screen is what's targeted from there.
        let mut d = Dsp1::default();
        let r = ask(&mut d, 0x02, &[1000, 2000, 0, 200, 256, 0, 0x2C00], 4);
        assert!(r[1] < 0, "the horizon’s above the middle: {r:?}");
        for (h, v) in [(0i16, 0i16), (40, 20), (-60, 50), (90, -10)] {
            let g = ask(&mut d, 0x0E, &[h, v], 2);
            let p = ask(&mut d, 0x06, &[g[0], g[1], 0], 3);
            near(p[0] as f64, h as f64, 3.0);
            near(p[1] as f64, v as f64, 3.0);
        }
        // Lines further down are nearer, so they’re magnified more.
        d.write(0x0A);
        20i16.to_le_bytes().iter().for_each(|b| d.write(*b));
        let mut last = f64::MAX;
        for _ in 0..80 {
            let m: Vec<f64> = (0..4).map(|_| i16::from_le_bytes([d.read(), d.read()]) as f64).collect();
            let size = m[0].hypot(m[2]);
            assert!(size <= last + 1.0 && size > 0.0, "{size} {last}");
            last = size;
        }
    }
}
