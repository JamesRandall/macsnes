//! What the hardware's registers are called, as Nintendo's manual has them.

pub const REGISTERS: [(u16, &str); 139] = [
    (0x2100, "INIDISP"), (0x2101, "OBSEL"), (0x2102, "OAMADDL"), (0x2103, "OAMADDH"), (0x2104, "OAMDATA"), (0x2105, "BGMODE"), (0x2106, "MOSAIC"), (0x2107, "BG1SC"), (0x2108, "BG2SC"), (0x2109, "BG3SC"), (0x210A, "BG4SC"), (0x210B, "BG12NBA"), (0x210C, "BG34NBA"),
    (0x210D, "BG1HOFS"), (0x210E, "BG1VOFS"), (0x210F, "BG2HOFS"), (0x2110, "BG2VOFS"), (0x2111, "BG3HOFS"), (0x2112, "BG3VOFS"), (0x2113, "BG4HOFS"), (0x2114, "BG4VOFS"), (0x2115, "VMAIN"), (0x2116, "VMADDL"), (0x2117, "VMADDH"), (0x2118, "VMDATAL"), (0x2119, "VMDATAH"),
    (0x211A, "M7SEL"), (0x211B, "M7A"), (0x211C, "M7B"), (0x211D, "M7C"), (0x211E, "M7D"), (0x211F, "M7X"), (0x2120, "M7Y"), (0x2121, "CGADD"), (0x2122, "CGDATA"), (0x2123, "W12SEL"), (0x2124, "W34SEL"), (0x2125, "WOBJSEL"), (0x2126, "WH0"), (0x2127, "WH1"), (0x2128, "WH2"), (0x2129, "WH3"),
    (0x212A, "WBGLOG"), (0x212B, "WOBJLOG"), (0x212C, "TM"), (0x212D, "TS"), (0x212E, "TMW"), (0x212F, "TSW"), (0x2130, "CGWSEL"), (0x2131, "CGADSUB"), (0x2132, "COLDATA"), (0x2133, "SETINI"), (0x2134, "MPYL"), (0x2135, "MPYM"), (0x2136, "MPYH"), (0x2137, "SLHV"), (0x2138, "OAMDATAREAD"),
    (0x2139, "VMDATALREAD"), (0x213A, "VMDATAHREAD"), (0x213B, "CGDATAREAD"), (0x213C, "OPHCT"), (0x213D, "OPVCT"), (0x213E, "STAT77"), (0x213F, "STAT78"), (0x2140, "APUIO0"), (0x2141, "APUIO1"), (0x2142, "APUIO2"), (0x2143, "APUIO3"), (0x2180, "WMDATA"), (0x2181, "WMADDL"), (0x2182, "WMADDM"), (0x2183, "WMADDH"),
    (0x4016, "JOYSER0"), (0x4017, "JOYSER1"), (0x4200, "NMITIMEN"), (0x4201, "WRIO"), (0x4202, "WRMPYA"), (0x4203, "WRMPYB"), (0x4204, "WRDIVL"), (0x4205, "WRDIVH"), (0x4206, "WRDIVB"), (0x4207, "HTIMEL"), (0x4208, "HTIMEH"), (0x4209, "VTIMEL"), (0x420A, "VTIMEH"), (0x420B, "MDMAEN"), (0x420C, "HDMAEN"), (0x420D, "MEMSEL"),
    (0x4210, "RDNMI"), (0x4211, "TIMEUP"), (0x4212, "HVBJOY"), (0x4213, "RDIO"), (0x4214, "RDDIVL"), (0x4215, "RDDIVH"), (0x4216, "RDMPYL"), (0x4217, "RDMPYH"), (0x4218, "JOY1L"), (0x4219, "JOY1H"), (0x421A, "JOY2L"), (0x421B, "JOY2H"), (0x421C, "JOY3L"), (0x421D, "JOY3H"), (0x421E, "JOY4L"), (0x421F, "JOY4H"),
    (0x2200, "CCNT"), (0x2201, "SIE"), (0x2202, "SIC"), (0x2203, "CRVL"), (0x2204, "CRVH"), (0x2205, "CNVL"), (0x2206, "CNVH"), (0x2207, "CIVL"), (0x2208, "CIVH"), (0x2209, "SCNT"), (0x220A, "CIE"), (0x220B, "CIC"), (0x2210, "TMC"), (0x2220, "CXB"), (0x2221, "DXB"), (0x2222, "EXB"), (0x2223, "FXB"), (0x2224, "BMAPS"), (0x2225, "BMAP"),
    (0x2230, "DCNT"), (0x2231, "CDMA"), (0x2250, "MCNT"), (0x2300, "SFR"), (0x2301, "CFR"), (0x3030, "GSU_SFR"), (0x3033, "GSU_BRAMR"), (0x3034, "GSU_PBR"), (0x3036, "GSU_ROMBR"), (0x3037, "GSU_CFGR"), (0x3038, "GSU_SCBR"), (0x3039, "GSU_CLSR"), (0x303A, "GSU_SCMR"), (0x303B, "GSU_VCR"), (0x303C, "GSU_RAMBR"), (0x303E, "GSU_CBR"),
];
const DMA: [&str; 11] = ["DMAP", "BBAD", "A1T#L", "A1T#H", "A1B", "DAS#L", "DAS#H", "DASB", "A2A#L", "A2A#H", "NTRL"];

/// A register's name, for an address it's at.
pub fn hardware(a: u32) -> Option<String> {
    if a >> 16 & 0x7F >= 0x40 {
        return None;
    }
    let a = a as u16;
    if a & 0xFF80 == 0x4300 {
        let n = (a >> 4 & 7).to_string();
        let s = DMA.get((a & 15) as usize)?;
        return Some(if s.contains('#') { s.replace('#', &n) } else { format!("{s}{n}") });
    }
    REGISTERS.iter().find(|r| r.0 == a).map(|r| r.1.into())
}
pub fn address(n: &str) -> Option<u32> {
    all().find(|r| r.0.eq_ignore_ascii_case(n)).map(|r| r.1)
}
pub fn all() -> impl Iterator<Item = (String, u32)> {
    let dma = (0..8u32).flat_map(|c| (0..11).map(move |i| 0x4300 + c * 16 + i)).filter_map(|a| hardware(a).map(|n| (n, a)));
    // (The low half of a pair does for both.)
    let pairs = [("OAMADD", 0x2102), ("VMADD", 0x2116), ("VMDATA", 0x2118), ("WMADD", 0x2181), ("WRDIV", 0x4204), ("HTIME", 0x4207), ("VTIME", 0x4209), ("RDDIV", 0x4214), ("RDMPY", 0x4216), ("JOY1", 0x4218), ("JOY2", 0x421A)];
    REGISTERS.iter().map(|r| (r.1.to_string(), r.0 as u32)).chain(dma).chain(pairs.map(|(n, a)| (n.to_string(), a)))
}

/// The DSP's registers.
pub fn dsp(r: u8) -> String {
    let (h, l) = (r >> 4, r & 15);
    match l {
        0..=9 => format!("V{h}{}", ["VOLL", "VOLR", "PITCHL", "PITCHH", "SRCN", "ADSR1", "ADSR2", "GAIN", "ENVX", "OUTX"][l as usize]),
        0xC => ["MVOLL", "MVOLR", "EVOLL", "EVOLR", "KON", "KOFF", "FLG", "ENDX"][h as usize & 7].into(),
        0xD => ["EFB", "", "PMON", "NON", "EON", "DIR", "ESA", "EDL"][h as usize & 7].into(),
        0xF => format!("FIR{h}"),
        _ => String::new(),
    }
}
