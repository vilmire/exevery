use super::*;

pub(super) fn sfnt_table_checksum(data: &[u8]) -> u32 {
    let mut sum: u32 = 0;
    let mut chunks = data.chunks_exact(4);
    for c in &mut chunks {
        sum = sum.wrapping_add(u32::from_be_bytes([c[0], c[1], c[2], c[3]]));
    }
    let rem = chunks.remainder();
    if !rem.is_empty() {
        let mut last = [0u8; 4];
        last[..rem.len()].copy_from_slice(rem);
        sum = sum.wrapping_add(u32::from_be_bytes(last));
    }
    sum
}

/// Makes a single-face `.ttf` from a face of a `.ttc` or `.ttf`: strips
/// embedded bitmap tables and synthesizes or patches `OS/2`, `head`, `post`,
/// `cmap`, `gasp` and `name` (English `0x0409` and Korean `0x0412` family
/// names; `post.isFixedPitch` and `OS/2.panose.bProportion` for fixed-pitch
/// faces). The same input always gives the same bytes.
pub fn synthesize_sfnt_font(
    raw_src: &[u8],
    face_index: usize,
    en_family: &str,
    ko_family: &str,
    ps_name: &str,
    fixed_pitch: bool,
    is_bold: bool,
) -> Result<Vec<u8>> {
    if raw_src.len() < 12 {
        bail!("SFNT source font is too small ({} bytes)", raw_src.len());
    }
    let face_offset = if &raw_src[0..4] == b"ttcf" {
        if raw_src.len() < 16 {
            bail!("invalid TTC header");
        }
        let num_fonts =
            u32::from_be_bytes([raw_src[8], raw_src[9], raw_src[10], raw_src[11]]) as usize;
        if num_fonts == 0 {
            bail!("TTC contains 0 font faces");
        }
        let idx = face_index.min(num_fonts - 1);
        let off_pos = 12 + idx * 4;
        if off_pos + 4 > raw_src.len() {
            bail!("TTC face offset out of bounds");
        }
        u32::from_be_bytes([
            raw_src[off_pos],
            raw_src[off_pos + 1],
            raw_src[off_pos + 2],
            raw_src[off_pos + 3],
        ]) as usize
    } else {
        0usize
    };

    if face_offset + 12 > raw_src.len() {
        bail!("SFNT face header out of bounds");
    }
    let sfnt_version = [
        raw_src[face_offset],
        raw_src[face_offset + 1],
        raw_src[face_offset + 2],
        raw_src[face_offset + 3],
    ];
    let num_tables =
        u16::from_be_bytes([raw_src[face_offset + 4], raw_src[face_offset + 5]]) as usize;
    if face_offset + 12 + num_tables * 16 > raw_src.len() {
        bail!("SFNT table directory out of bounds");
    }

    const STRIP_TAGS: &[&[u8; 4]] = &[
        b"bdat", b"bloc", b"EBDT", b"EBLC", b"EBSC", b"sbix", b"CBDT", b"CBLC", b"hdmx", b"VDMX",
        b"DSIG",
    ];

    // Keep large, unchanged glyph tables in the source buffer. Only tables
    // patched below need private storage while the output is assembled.
    use std::borrow::Cow;
    let mut tables: BTreeMap<[u8; 4], Cow<'_, [u8]>> = BTreeMap::new();
    for i in 0..num_tables {
        let rec = face_offset + 12 + i * 16;
        let tag = [
            raw_src[rec],
            raw_src[rec + 1],
            raw_src[rec + 2],
            raw_src[rec + 3],
        ];
        if STRIP_TAGS.contains(&&tag) {
            continue;
        }
        let t_off = u32::from_be_bytes([
            raw_src[rec + 8],
            raw_src[rec + 9],
            raw_src[rec + 10],
            raw_src[rec + 11],
        ]) as usize;
        let t_len = u32::from_be_bytes([
            raw_src[rec + 12],
            raw_src[rec + 13],
            raw_src[rec + 14],
            raw_src[rec + 15],
        ]) as usize;
        if t_off + t_len > raw_src.len() {
            bail!(
                "SFNT table {:?} slice out of bounds",
                std::str::from_utf8(&tag)
            );
        }
        tables.insert(tag, Cow::Borrowed(&raw_src[t_off..t_off + t_len]));
    }

    let mut upem: u16 = 1000;
    if let Some(head) = tables.get_mut(b"head") {
        if head.len() >= 54 {
            let head = head.to_mut();
            let parsed_upem = u16::from_be_bytes([head[18], head[19]]);
            if parsed_upem > 0 {
                upem = parsed_upem;
            }
            head[4..8].copy_from_slice(&0x00630000u32.to_be_bytes());
            head[8..12].copy_from_slice(&0u32.to_be_bytes());
            if fixed_pitch {
                head[36..38].copy_from_slice(&0i16.to_be_bytes());
                head[40..42].copy_from_slice(&(upem as i16).to_be_bytes());
            }
            let mac_style: u16 = if is_bold { 1 } else { 0 };
            head[44..46].copy_from_slice(&mac_style.to_be_bytes());
        }
    } else {
        bail!("SFNT font is missing required 'head' table");
    }

    let mut line_gap: i16 = 0;
    if let Some(hhea) = tables.get(b"hhea") {
        if hhea.len() >= 10 {
            line_gap = i16::from_be_bytes([hhea[8], hhea[9]]);
        }
    }

    let half_upem = (upem / 2) as i16;
    let weight_class: u16 = if is_bold { 700 } else { 400 };
    let fs_selection: u16 = if is_bold { 0x0020 } else { 0x0040 };
    let mut os2 = tables.remove(b"OS/2").unwrap_or_default().into_owned();
    if os2.len() < 96 {
        let win_asc: u16 = ((upem as u32 * 856) / 1000) as u16;
        let win_desc: u16 = upem.saturating_sub(win_asc);
        let mut synth = vec![0u8; 96];
        synth[0..2].copy_from_slice(&3u16.to_be_bytes()); // version 3
        synth[2..4].copy_from_slice(&half_upem.to_be_bytes()); // xAvgCharWidth
        synth[4..6].copy_from_slice(&weight_class.to_be_bytes()); // usWeightClass
        synth[6..8].copy_from_slice(&5u16.to_be_bytes()); // usWidthClass = Medium
        synth[8..10].copy_from_slice(&0u16.to_be_bytes()); // fsType
        synth[10..12].copy_from_slice(&half_upem.to_be_bytes());
        synth[12..14].copy_from_slice(&half_upem.to_be_bytes());
        synth[14..16].copy_from_slice(&0i16.to_be_bytes());
        synth[16..18].copy_from_slice(&(-(half_upem / 4)).to_be_bytes());
        synth[18..20].copy_from_slice(&half_upem.to_be_bytes());
        synth[20..22].copy_from_slice(&half_upem.to_be_bytes());
        synth[22..24].copy_from_slice(&0i16.to_be_bytes());
        synth[24..26].copy_from_slice(&((upem as i16) / 3).to_be_bytes());
        synth[26..28].copy_from_slice(&((upem as i16) / 20).to_be_bytes());
        synth[28..30].copy_from_slice(&((upem as i16) / 3).to_be_bytes());
        let prop_byte = if fixed_pitch { 9u8 } else { 2u8 };
        let weight_byte = if is_bold { 8u8 } else { 5u8 };
        synth[32..42].copy_from_slice(&[2, 11, weight_byte, prop_byte, 2, 2, 3, 2, 2, 7]);
        synth[42..46].copy_from_slice(&0xA00000FFu32.to_be_bytes());
        synth[46..50].copy_from_slice(&0x10000000u32.to_be_bytes());
        synth[50..54].copy_from_slice(&0x00000000u32.to_be_bytes());
        synth[54..58].copy_from_slice(&0x00000000u32.to_be_bytes());
        synth[58..62].copy_from_slice(b"PRFX");
        synth[62..64].copy_from_slice(&fs_selection.to_be_bytes());
        synth[64..66].copy_from_slice(&0x0020u16.to_be_bytes());
        synth[66..68].copy_from_slice(&0xFFFFu16.to_be_bytes());
        synth[68..70].copy_from_slice(&(win_asc as i16).to_be_bytes());
        synth[70..72].copy_from_slice(&(-(win_desc as i16)).to_be_bytes());
        synth[72..74].copy_from_slice(&line_gap.to_be_bytes());
        synth[74..76].copy_from_slice(&win_asc.to_be_bytes());
        synth[76..78].copy_from_slice(&win_desc.to_be_bytes());
        // ulCodePageRange1: Latin 1/2, Cyrillic, Greek, Turkish, Hebrew, Arabic, Baltic, Vietnamese,
        // Thai (1<<16), JIS (1<<17), GBK (1<<18), Korean Wansung (1<<19), Big5 (1<<20), Korean Johab (1<<21)
        synth[78..82].copy_from_slice(&0x003F01FFu32.to_be_bytes());
        synth[82..86].copy_from_slice(&0u32.to_be_bytes());
        synth[86..88].copy_from_slice(&half_upem.to_be_bytes());
        synth[88..90].copy_from_slice(&((upem as i16 * 7) / 10).to_be_bytes());
        synth[90..92].copy_from_slice(&0u16.to_be_bytes());
        synth[92..94].copy_from_slice(&0x0020u16.to_be_bytes());
        synth[94..96].copy_from_slice(&2u16.to_be_bytes());
        os2 = synth;
    } else {
        os2[4..6].copy_from_slice(&weight_class.to_be_bytes());
        if fixed_pitch {
            os2[2..4].copy_from_slice(&half_upem.to_be_bytes());
            os2[35] = 9; // panose.bProportion = 9 (Monospaced)
            let win_asc: u16 = ((upem as u32 * 856) / 1000) as u16;
            let win_desc: u16 = upem.saturating_sub(win_asc);
            os2[68..70].copy_from_slice(&(win_asc as i16).to_be_bytes());
            os2[70..72].copy_from_slice(&(-(win_desc as i16)).to_be_bytes());
            os2[72..74].copy_from_slice(&0i16.to_be_bytes());
            os2[74..76].copy_from_slice(&win_asc.to_be_bytes());
            os2[76..78].copy_from_slice(&win_desc.to_be_bytes());
            if let Some(hhea) = tables.get_mut(b"hhea") {
                if hhea.len() >= 10 {
                    let hhea = hhea.to_mut();
                    hhea[4..6].copy_from_slice(&(win_asc as i16).to_be_bytes());
                    hhea[6..8].copy_from_slice(&(-(win_desc as i16)).to_be_bytes());
                    hhea[8..10].copy_from_slice(&0i16.to_be_bytes());
                }
            }
        } else {
            os2[35] = 2;
        }
        // Ensure all global & CJK codepage bits (0x003F01FF) are set in ulCodePageRange1
        let cp1 = u32::from_be_bytes([os2[78], os2[79], os2[80], os2[81]]) | 0x003F01FF;
        os2[78..82].copy_from_slice(&cp1.to_be_bytes());
        os2[62..64].copy_from_slice(&fs_selection.to_be_bytes());
    }
    tables.insert(*b"OS/2", Cow::Owned(os2));

    if let Some(post) = tables.get_mut(b"post") {
        if post.len() >= 16 {
            let post = post.to_mut();
            let fp: u32 = if fixed_pitch { 1 } else { 0 };
            post[12..16].copy_from_slice(&fp.to_be_bytes());
        }
    }

    // Ensure `cmap` has a Windows Unicode BMP (3, 1) subtable record
    if let Some(cmap) = tables.get_mut(b"cmap") {
        if cmap.len() >= 4 {
            let num_sub = u16::from_be_bytes([cmap[2], cmap[3]]) as usize;
            if 4 + num_sub * 8 <= cmap.len() {
                let mut has_3_1 = false;
                let mut fmt4_off: Option<u32> = None;
                for i in 0..num_sub {
                    let pos = 4 + i * 8;
                    let pid = u16::from_be_bytes([cmap[pos], cmap[pos + 1]]);
                    let eid = u16::from_be_bytes([cmap[pos + 2], cmap[pos + 3]]);
                    let sub_off = u32::from_be_bytes([
                        cmap[pos + 4],
                        cmap[pos + 5],
                        cmap[pos + 6],
                        cmap[pos + 7],
                    ]);
                    if pid == 3 && eid == 1 {
                        has_3_1 = true;
                    }
                    if (sub_off as usize) + 2 <= cmap.len() {
                        let fmt = u16::from_be_bytes([
                            cmap[sub_off as usize],
                            cmap[sub_off as usize + 1],
                        ]);
                        if fmt == 4 && fmt4_off.is_none() {
                            fmt4_off = Some(sub_off);
                        }
                    }
                }
                if !has_3_1 {
                    if let Some(target_off) = fmt4_off {
                        let mut records: Vec<(u16, u16, u32)> = Vec::with_capacity(num_sub + 1);
                        for i in 0..num_sub {
                            let pos = 4 + i * 8;
                            let pid = u16::from_be_bytes([cmap[pos], cmap[pos + 1]]);
                            let eid = u16::from_be_bytes([cmap[pos + 2], cmap[pos + 3]]);
                            let sub_off = u32::from_be_bytes([
                                cmap[pos + 4],
                                cmap[pos + 5],
                                cmap[pos + 6],
                                cmap[pos + 7],
                            ]);
                            records.push((pid, eid, sub_off + 8));
                        }
                        records.push((3, 1, target_off + 8));
                        records.sort_by_key(|r| (r.0, r.1));
                        let mut new_cmap = Vec::with_capacity(cmap.len() + 8);
                        new_cmap.extend_from_slice(&0u16.to_be_bytes());
                        new_cmap.extend_from_slice(&(records.len() as u16).to_be_bytes());
                        for (pid, eid, sub_off) in records {
                            new_cmap.extend_from_slice(&pid.to_be_bytes());
                            new_cmap.extend_from_slice(&eid.to_be_bytes());
                            new_cmap.extend_from_slice(&sub_off.to_be_bytes());
                        }
                        new_cmap.extend_from_slice(&cmap[4 + num_sub * 8..]);
                        *cmap = Cow::Owned(new_cmap);
                    }
                }
            }
        }
    }

    // Set `gasp` Version 1 (0xFFFF -> 0x000F: gridfit + grayscale + symmetric ClearType smoothing)
    let mut gasp = Vec::with_capacity(8);
    gasp.extend_from_slice(&1u16.to_be_bytes());
    gasp.extend_from_slice(&1u16.to_be_bytes());
    gasp.extend_from_slice(&0xFFFFu16.to_be_bytes());
    gasp.extend_from_slice(&0x000Fu16.to_be_bytes());
    tables.insert(*b"gasp", Cow::Owned(gasp));

    // Build clean `name` table with Platform 1 (Mac EN + KO) and Platform 3 (Windows EN 0x0409 + KO 0x0412)
    let style_str = if is_bold { "Bold" } else { "Regular" };
    let full_en = if is_bold {
        format!("{en_family} Bold")
    } else {
        en_family.to_string()
    };
    let full_ko = if is_bold {
        format!("{ko_family} Bold")
    } else {
        ko_family.to_string()
    };
    let uniq_en = format!("Exevery:{ps_name}:2026");

    let mut name_records: Vec<(u16, u16, u16, u16, Vec<u8>)> = Vec::new();
    for (nid, val) in [
        (1u16, en_family),
        (2, style_str),
        (3, uniq_en.as_str()),
        (4, full_en.as_str()),
        (5, "Version 99.00"),
        (6, ps_name),
        (16, en_family),
        (17, style_str),
    ] {
        name_records.push((1, 0, 0, nid, val.as_bytes().to_vec()));
        name_records.push((3, 1, 0x0409, nid, encode_utf16be_bytes(val)));
    }
    for (nid, val) in [
        (1u16, ko_family),
        (2, style_str),
        (3, uniq_en.as_str()),
        (4, full_ko.as_str()),
        (5, "Version 99.00"),
        (6, ps_name),
        (16, ko_family),
        (17, style_str),
    ] {
        name_records.push((1, 3, 23, nid, encode_korean_mac_cp949_bytes(val)));
        let utf16_bytes = encode_utf16be_bytes(val);
        for lang_id in [0x0404u16, 0x0411, 0x0412, 0x0804] {
            name_records.push((3, 1, lang_id, nid, utf16_bytes.clone()));
        }
    }
    name_records.sort_by_key(|r| (r.0, r.1, r.2, r.3));

    let str_offset = 6 + name_records.len() * 12;
    let mut name_header = Vec::with_capacity(str_offset);
    name_header.extend_from_slice(&0u16.to_be_bytes());
    name_header.extend_from_slice(&(name_records.len() as u16).to_be_bytes());
    name_header.extend_from_slice(&(str_offset as u16).to_be_bytes());
    let mut str_pool = Vec::new();
    for (pid, eid, lid, nid, raw_bytes) in name_records {
        let cur_off = str_pool.len() as u16;
        let cur_len = raw_bytes.len() as u16;
        name_header.extend_from_slice(&pid.to_be_bytes());
        name_header.extend_from_slice(&eid.to_be_bytes());
        name_header.extend_from_slice(&lid.to_be_bytes());
        name_header.extend_from_slice(&nid.to_be_bytes());
        name_header.extend_from_slice(&cur_len.to_be_bytes());
        name_header.extend_from_slice(&cur_off.to_be_bytes());
        str_pool.extend_from_slice(&raw_bytes);
    }
    name_header.extend_from_slice(&str_pool);
    tables.insert(*b"name", Cow::Owned(name_header));

    let n_tables = tables.len() as u16;
    let mut max_pow2 = 1u16;
    let mut entry_sel = 0u16;
    while (max_pow2 << 1) <= n_tables {
        max_pow2 <<= 1;
        entry_sel += 1;
    }
    let search_range = max_pow2 * 16;
    let range_shift = n_tables * 16 - search_range;

    let dir_size = 12 + (n_tables as usize) * 16;
    let mut out = vec![0u8; dir_size];
    out[0..4].copy_from_slice(&sfnt_version);
    out[4..6].copy_from_slice(&n_tables.to_be_bytes());
    out[6..8].copy_from_slice(&search_range.to_be_bytes());
    out[8..10].copy_from_slice(&entry_sel.to_be_bytes());
    out[10..12].copy_from_slice(&range_shift.to_be_bytes());

    let mut head_offset: Option<usize> = None;
    for (idx, (tag, t_bytes)) in tables.iter().enumerate() {
        let t_off = out.len();
        if tag == b"head" {
            head_offset = Some(t_off);
        }
        let t_len = t_bytes.len();
        let csum = sfnt_table_checksum(t_bytes);
        let rec_pos = 12 + idx * 16;
        out[rec_pos..rec_pos + 4].copy_from_slice(tag);
        out[rec_pos + 4..rec_pos + 8].copy_from_slice(&csum.to_be_bytes());
        out[rec_pos + 8..rec_pos + 12].copy_from_slice(&(t_off as u32).to_be_bytes());
        out[rec_pos + 12..rec_pos + 16].copy_from_slice(&(t_len as u32).to_be_bytes());
        out.extend_from_slice(t_bytes);
        let pad = (4 - (t_len % 4)) % 4;
        if pad > 0 {
            out.extend(std::iter::repeat(0u8).take(pad));
        }
    }

    if let Some(h_off) = head_offset {
        if h_off + 12 <= out.len() {
            let total_csum = sfnt_table_checksum(&out);
            let adj = 0xB1B0AFBAu32.wrapping_sub(total_csum);
            out[h_off + 8..h_off + 12].copy_from_slice(&adj.to_be_bytes());
        }
    }

    Ok(out)
}

/// Marks a cache folder or a Windows environment that holds these fonts.
pub const CJK_FONTS_MARKER: &str = ".exevery-cjk-fonts-v6-ready";

/// Where the made fonts are kept, under the data folder. The name is on users'
/// disks and in the shell and the runner.
pub(super) const CJK_FONTS_CACHE: &str = "cache/korean-fonts-v6";

pub const CJK_FONT_FILES: &[&str] = &[
    // KO
    "malgun.ttf",
    "malgunbd.ttf",
    "gulim.ttf",
    "gulimche.ttf",
    "dotum.ttf",
    "dotumche.ttf",
    "batang.ttf",
    "malgunsl.ttf",
    // JA
    "meiryo.ttf",
    "meiryob.ttf",
    "msgothic.ttf",
    "mspgothic.ttf",
    "msuigothic.ttf",
    "yugothic.ttf",
    "yugothb.ttf",
    "yugothl.ttf",
    // ZH-CN
    "msyh.ttf",
    "msyhbd.ttf",
    "simsun.ttf",
    "nsimsun.ttf",
    "simhei.ttf",
    "msyhl.ttf",
    // ZH-TW / HK
    "msjh.ttf",
    "msjhbd.ttf",
    "mingliu.ttf",
    "pmingliu.ttf",
    "msjhl.ttf",
    // Core UI
    "tahoma.ttf",
    "tahomabd.ttf",
    "micross.ttf",
    "segoeui.ttf",
    "segoeuib.ttf",
    "segoeuil.ttf",
    "segoeuisl.ttf",
];

/// Tahoma, Segoe UI and Microsoft Sans Serif, made from the Mac's own CJK font. On
/// a Mac in another language they stay out: its programs use Wine's Tahoma, which
/// has the Latin, Greek and Cyrillic letters.
const CJK_UI_FACES: &[&str] = &[
    "tahoma.ttf",
    "tahomabd.ttf",
    "micross.ttf",
    "segoeui.ttf",
    "segoeuib.ttf",
    "segoeuil.ttf",
    "segoeuisl.ttf",
];

/// The files of [`CJK_FONT_FILES`] an environment gets on a Mac of `host_script`.
pub(super) fn cjk_font_files_for(host_script: &str) -> impl Iterator<Item = &'static str> {
    let ui = host_script != "neutral";
    CJK_FONT_FILES
        .iter()
        .copied()
        .filter(move |file| ui || !CJK_UI_FACES.contains(file))
}

/// The cached `file` for a Mac of `host_script`. The UI faces differ with the language, so
/// each language has a folder of its own, which `profiles/common/cjk-font-fix.sh` reads too.
pub(super) fn cached_font(cache_dir: &Path, host_script: &str, file: &str) -> PathBuf {
    if host_script != "neutral" && CJK_UI_FACES.contains(&file) {
        cache_dir.join(format!("ui-{host_script}")).join(file)
    } else {
        cache_dir.join(file)
    }
}

fn cache_is_complete(cache_dir: &Path, host_script: &str) -> bool {
    cache_dir.join(CJK_FONTS_MARKER).is_file()
        && CJK_FONT_FILES.iter().all(|file| {
            cache_dir.join(file).is_file() && cached_font(cache_dir, host_script, file).is_file()
        })
}

/// Windows names these families' files `.ttc`, and a program that opens a font
/// by file name asks for that name (`Msyh.ttc`, `YuGothR.ttc`). Each is a copy
/// of the face made for it.
pub const CJK_FONT_ALIASES: &[(&str, &str)] = &[
    ("msyh.ttc", "msyh.ttf"),
    ("msyhbd.ttc", "msyhbd.ttf"),
    ("msyhl.ttc", "msyhl.ttf"),
    ("msjh.ttc", "msjh.ttf"),
    ("msjhbd.ttc", "msjhbd.ttf"),
    ("msjhl.ttc", "msjhl.ttf"),
    ("yugothr.ttc", "yugothic.ttf"),
    ("yugothb.ttc", "yugothb.ttf"),
    ("yugothl.ttc", "yugothl.ttf"),
];

pub fn ensure_cached_cjk_fonts(cache_dir: &Path) -> Result<()> {
    let host_script = detect_host_cjk_script();
    if cache_is_complete(cache_dir, host_script) {
        return Ok(());
    }
    let cache_marker = cache_dir.join(CJK_FONTS_MARKER);
    // Without the marker the files may be from a set that was not finished.
    let keep = cache_marker.is_file();
    fs::create_dir_all(cache_dir)?;

    let gothic_src_candidates = [
        Path::new("/System/Library/Fonts/AppleSDGothicNeo.ttc"),
        Path::new("/System/Library/Fonts/Supplemental/AppleGothic.ttf"),
        Path::new("/System/Library/Fonts/AppleGothic.ttf"),
    ];
    let Some(gothic_src_path) = gothic_src_candidates.into_iter().find(|p| p.is_file()) else {
        bail!("no macOS Korean Gothic source font found under /System/Library/Fonts");
    };
    let myungjo_src_candidates = [
        Path::new("/System/Library/Fonts/Supplemental/AppleMyungjo.ttf"),
        Path::new("/System/Library/Fonts/AppleMyungjo.ttf"),
    ];
    let myungjo_src_path = myungjo_src_candidates
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or(gothic_src_path);

    let gothic_bytes = fs::read(gothic_src_path)?;
    let myungjo_bytes = if myungjo_src_path == gothic_src_path {
        gothic_bytes.clone()
    } else {
        fs::read(myungjo_src_path).unwrap_or_else(|_| gothic_bytes.clone())
    };

    let ja_reg_candidates = [
        Path::new("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc"),
        Path::new("/System/Library/Fonts/Hiragino Sans GB.ttc"),
    ];
    let ja_reg_bytes = ja_reg_candidates
        .into_iter()
        .find(|p| p.is_file())
        .and_then(|p| fs::read(p).ok())
        .unwrap_or_else(|| gothic_bytes.clone());

    let ja_bold_candidates = [
        Path::new("/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc"),
        Path::new("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc"),
    ];
    let ja_bold_bytes = ja_bold_candidates
        .into_iter()
        .find(|p| p.is_file())
        .and_then(|p| fs::read(p).ok())
        .unwrap_or_else(|| ja_reg_bytes.clone());

    let stheiti_light_path = Path::new("/System/Library/Fonts/STHeiti Light.ttc");
    let stheiti_med_path = Path::new("/System/Library/Fonts/STHeiti Medium.ttc");
    let hiragino_gb_path = Path::new("/System/Library/Fonts/Hiragino Sans GB.ttc");
    let (zh_light_bytes, zh_sc_reg_face, zh_tc_reg_face) = if stheiti_light_path.is_file() {
        (
            fs::read(stheiti_light_path).unwrap_or_else(|_| gothic_bytes.clone()),
            1usize,
            0usize,
        )
    } else if hiragino_gb_path.is_file() {
        (
            fs::read(hiragino_gb_path).unwrap_or_else(|_| gothic_bytes.clone()),
            0usize,
            0usize,
        )
    } else {
        (gothic_bytes.clone(), 0usize, 0usize)
    };

    let (zh_med_bytes, zh_sc_bold_face, zh_tc_bold_face) = if stheiti_med_path.is_file() {
        (
            fs::read(stheiti_med_path).unwrap_or_else(|_| zh_light_bytes.clone()),
            1usize,
            0usize,
        )
    } else if hiragino_gb_path.is_file() {
        (
            fs::read(hiragino_gb_path).unwrap_or_else(|_| zh_light_bytes.clone()),
            2usize,
            2usize,
        )
    } else {
        (gothic_bytes.clone(), 6usize, 6usize)
    };

    let songti_path = Path::new("/System/Library/Fonts/Supplemental/Songti.ttc");
    let (songti_bytes, songti_sc_face, songti_tc_face) = if songti_path.is_file() {
        (
            fs::read(songti_path).unwrap_or_else(|_| zh_light_bytes.clone()),
            6usize,
            7usize,
        )
    } else {
        (zh_light_bytes.clone(), zh_sc_reg_face, zh_tc_reg_face)
    };

    let (ui_reg_bytes, ui_reg_face, ui_bold_bytes, ui_bold_face): (&[u8], usize, &[u8], usize) =
        match host_script {
            "ja" => (&ja_reg_bytes, 0, &ja_bold_bytes, 0),
            "zh-cn" => (
                &zh_light_bytes,
                zh_sc_reg_face,
                &zh_med_bytes,
                zh_sc_bold_face,
            ),
            "zh-tw" => (
                &zh_light_bytes,
                zh_tc_reg_face,
                &zh_med_bytes,
                zh_tc_bold_face,
            ),
            _ => (&gothic_bytes, 0, &gothic_bytes, 6),
        };

    // Light faces. Windows ships a light weight of each UI family, and a
    // program that draws text itself opens it by file name and may give up
    // without it. Face 8 of Apple SD Gothic Neo is its Light.
    let gothic_light_face = if gothic_src_path.ends_with("AppleSDGothicNeo.ttc") {
        8
    } else {
        0
    };
    let (ui_light_bytes, ui_light_face): (&[u8], usize) = match host_script {
        "ja" => (&ja_reg_bytes, 0),
        "zh-cn" => (&zh_light_bytes, zh_sc_reg_face),
        "zh-tw" => (&zh_light_bytes, zh_tc_reg_face),
        _ => (&gothic_bytes, gothic_light_face),
    };

    let specs: &[(&str, &[u8], usize, &str, &str, &str, bool, bool)] = &[
        // Korean (7)
        (
            "malgun.ttf",
            &gothic_bytes,
            0,
            "Malgun Gothic",
            "맑은 고딕",
            "MalgunGothic",
            false,
            false,
        ),
        (
            "malgunbd.ttf",
            &gothic_bytes,
            6,
            "Malgun Gothic",
            "맑은 고딕",
            "MalgunGothicBold",
            false,
            true,
        ),
        (
            "malgunsl.ttf",
            &gothic_bytes,
            gothic_light_face,
            "Malgun Gothic Semilight",
            "맑은 고딕 Semilight",
            "MalgunGothic-Semilight",
            false,
            false,
        ),
        (
            "gulim.ttf",
            &gothic_bytes,
            0,
            "Gulim",
            "굴림",
            "Gulim",
            false,
            false,
        ),
        (
            "gulimche.ttf",
            &gothic_bytes,
            0,
            "GulimChe",
            "굴림체",
            "GulimChe",
            true,
            false,
        ),
        (
            "dotum.ttf",
            &gothic_bytes,
            0,
            "Dotum",
            "돋움",
            "Dotum",
            false,
            false,
        ),
        (
            "dotumche.ttf",
            &gothic_bytes,
            0,
            "DotumChe",
            "돋움체",
            "DotumChe",
            true,
            false,
        ),
        (
            "batang.ttf",
            &myungjo_bytes,
            0,
            "Batang",
            "바탕",
            "Batang",
            false,
            false,
        ),
        // Japanese (7)
        (
            "meiryo.ttf",
            &ja_reg_bytes,
            0,
            "Meiryo",
            "メイリオ",
            "Meiryo",
            false,
            false,
        ),
        (
            "meiryob.ttf",
            &ja_bold_bytes,
            0,
            "Meiryo",
            "メイリオ",
            "Meiryo-Bold",
            false,
            true,
        ),
        (
            "msgothic.ttf",
            &ja_reg_bytes,
            0,
            "MS Gothic",
            "ＭＳ ゴシック",
            "MSGothic",
            true,
            false,
        ),
        (
            "mspgothic.ttf",
            &ja_reg_bytes,
            0,
            "MS PGothic",
            "ＭＳ Ｐゴシック",
            "MSPGothic",
            false,
            false,
        ),
        (
            "msuigothic.ttf",
            &ja_reg_bytes,
            0,
            "MS UI Gothic",
            "MS UI Gothic",
            "MSUIGothic",
            false,
            false,
        ),
        (
            "yugothic.ttf",
            &ja_reg_bytes,
            0,
            "Yu Gothic",
            "游ゴシック",
            "YuGothic-Regular",
            false,
            false,
        ),
        (
            "yugothb.ttf",
            &ja_bold_bytes,
            0,
            "Yu Gothic",
            "游ゴシック",
            "YuGothic-Bold",
            false,
            true,
        ),
        (
            "yugothl.ttf",
            &ja_reg_bytes,
            0,
            "Yu Gothic Light",
            "游ゴシック Light",
            "YuGothic-Light",
            false,
            false,
        ),
        // Simplified Chinese (5)
        (
            "msyh.ttf",
            &zh_light_bytes,
            zh_sc_reg_face,
            "Microsoft YaHei",
            "微软雅黑",
            "MicrosoftYaHei",
            false,
            false,
        ),
        (
            "msyhbd.ttf",
            &zh_med_bytes,
            zh_sc_bold_face,
            "Microsoft YaHei",
            "微软雅黑",
            "MicrosoftYaHei-Bold",
            false,
            true,
        ),
        (
            "msyhl.ttf",
            &zh_light_bytes,
            zh_sc_reg_face,
            "Microsoft YaHei Light",
            "微软雅黑 Light",
            "MicrosoftYaHeiLight",
            false,
            false,
        ),
        (
            "simsun.ttf",
            &songti_bytes,
            songti_sc_face,
            "SimSun",
            "宋体",
            "SimSun",
            false,
            false,
        ),
        (
            "nsimsun.ttf",
            &songti_bytes,
            songti_sc_face,
            "NSimSun",
            "新宋体",
            "NSimSun",
            true,
            false,
        ),
        (
            "simhei.ttf",
            &zh_med_bytes,
            zh_sc_bold_face,
            "SimHei",
            "黑体",
            "SimHei",
            false,
            false,
        ),
        // Traditional Chinese (4)
        (
            "msjh.ttf",
            &zh_light_bytes,
            zh_tc_reg_face,
            "Microsoft JhengHei",
            "微軟正黑體",
            "MicrosoftJhengHeiRegular",
            false,
            false,
        ),
        (
            "msjhbd.ttf",
            &zh_med_bytes,
            zh_tc_bold_face,
            "Microsoft JhengHei",
            "微軟正黑體",
            "MicrosoftJhengHeiBold",
            false,
            true,
        ),
        (
            "msjhl.ttf",
            &zh_light_bytes,
            zh_tc_reg_face,
            "Microsoft JhengHei Light",
            "微軟正黑體 Light",
            "MicrosoftJhengHeiLight",
            false,
            false,
        ),
        (
            "mingliu.ttf",
            &songti_bytes,
            songti_tc_face,
            "MingLiU",
            "細明體",
            "MingLiU",
            true,
            false,
        ),
        (
            "pmingliu.ttf",
            &songti_bytes,
            songti_tc_face,
            "PMingLiU",
            "新細明體",
            "PMingLiU",
            false,
            false,
        ),
        // Core UI (5) — primary script follows host language
        (
            "tahoma.ttf",
            ui_reg_bytes,
            ui_reg_face,
            "Tahoma",
            "Tahoma",
            "Tahoma",
            false,
            false,
        ),
        (
            "tahomabd.ttf",
            ui_bold_bytes,
            ui_bold_face,
            "Tahoma",
            "Tahoma",
            "Tahoma-Bold",
            false,
            true,
        ),
        (
            "micross.ttf",
            ui_reg_bytes,
            ui_reg_face,
            "Microsoft Sans Serif",
            "Microsoft Sans Serif",
            "MicrosoftSansSerif",
            false,
            false,
        ),
        (
            "segoeui.ttf",
            ui_reg_bytes,
            ui_reg_face,
            "Segoe UI",
            "Segoe UI",
            "SegoeUI",
            false,
            false,
        ),
        (
            "segoeuib.ttf",
            ui_bold_bytes,
            ui_bold_face,
            "Segoe UI",
            "Segoe UI",
            "SegoeUI-Bold",
            false,
            true,
        ),
        (
            "segoeuil.ttf",
            ui_light_bytes,
            ui_light_face,
            "Segoe UI Light",
            "Segoe UI Light",
            "SegoeUI-Light",
            false,
            false,
        ),
        (
            "segoeuisl.ttf",
            ui_light_bytes,
            ui_light_face,
            "Segoe UI Semilight",
            "Segoe UI Semilight",
            "SegoeUI-Semilight",
            false,
            false,
        ),
    ];

    let mut made = Vec::new();
    let result = specs.iter().try_for_each(
        |&(filename, src_bytes, face_idx, en_fam, ko_fam, ps_name, fixed_pitch, is_bold)| {
            // The shell and the runner look for the UI faces beside the others.
            let mut places = vec![
                cache_dir.join(filename),
                cached_font(cache_dir, host_script, filename),
            ];
            places.dedup();
            places.retain(|path| !keep || !path.is_file());
            if places.is_empty() {
                return Ok(());
            }
            let font = synthesize_sfnt_font(
                src_bytes,
                face_idx,
                en_fam,
                ko_fam,
                ps_name,
                fixed_pitch,
                is_bold,
            )?;
            for out_path in places {
                let folder = out_path.parent().unwrap_or(cache_dir);
                fs::create_dir_all(folder)?;
                let tmp_path = folder.join(format!(".{filename}.tmp.{}", std::process::id()));
                made.push(tmp_path.clone());
                fs::write(&tmp_path, &font)?;
                fs::rename(&tmp_path, &out_path)?;
                made.push(out_path);
            }
            anyhow::Ok(())
        },
    );
    if let Err(error) = result.and_then(|()| Ok(fs::write(&cache_marker, b"v6\n")?)) {
        // Together they take over 500 MB: a set that a full disk cut short
        // gives its space back.
        for path in made {
            let _ = fs::remove_file(path);
        }
        return Err(error.context(format!("cannot make the fonts in {}", cache_dir.display())));
    }
    Ok(())
}

/// Puts the fonts into a Windows environment, making the cached copies first
/// when there are none. What fails is noted in the log, and the next launch
/// tries again.
pub fn provision_cjk_fonts(prefix_dir: &Path) {
    let fonts_dir = prefix_dir.join("drive_c/windows/Fonts");
    let prefix_marker = prefix_dir.join(CJK_FONTS_MARKER);
    let fonts_marker = fonts_dir.join(CJK_FONTS_MARKER);

    let cache_dir = infer_data_dir_from_prefix(prefix_dir)
        .map(|d| d.join(CJK_FONTS_CACHE))
        .or_else(|| {
            let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
            crate::runtime::host_install_locations_visible()
                .then(|| crate::edition::app_folder(Path::new(&home), CJK_FONTS_CACHE))
        })
        .unwrap_or_else(|| prefix_dir.join(".korean-fonts-v6-cache"));

    let host_script = detect_host_cjk_script();
    let in_place = prefix_marker.is_file()
        && fonts_marker.is_file()
        && cache_is_complete(&cache_dir, host_script)
        && cjk_font_files_for(host_script).all(|f| fonts_dir.join(f).is_file())
        && CJK_FONT_ALIASES
            .iter()
            .all(|(alias, _)| fonts_dir.join(alias).is_file());
    if !in_place && let Err(error) = place_cjk_fonts(&cache_dir, &fonts_dir, &prefix_marker) {
        eprintln!("note: Windows fonts are missing until the next launch can add them: {error:#}");
    }
    ensure_cleartype_font_smoothing_in_prefix_regs(prefix_dir);
}

fn place_cjk_fonts(cache_dir: &Path, fonts_dir: &Path, prefix_marker: &Path) -> Result<()> {
    fs::create_dir_all(fonts_dir)?;
    ensure_cached_cjk_fonts(cache_dir)?;
    let refresh = !prefix_marker.is_file();
    let host_script = detect_host_cjk_script();
    let copies = cjk_font_files_for(host_script)
        .map(|file| (file, file))
        .chain(CJK_FONT_ALIASES.iter().copied());
    for (name, file) in copies {
        let dst = fonts_dir.join(name);
        if refresh || !dst.is_file() {
            clone_or_copy_file(&cached_font(cache_dir, host_script, file), &dst)
                .with_context(|| format!("cannot copy {name}"))?;
        }
    }
    let sd_src = Path::new("/System/Library/Fonts/AppleSDGothicNeo.ttc");
    let sd_dst = fonts_dir.join("AppleSDGothicNeo.ttc");
    if sd_src.is_file() && !sd_dst.is_file() {
        clone_or_copy_file(sd_src, &sd_dst).context("cannot copy AppleSDGothicNeo.ttc")?;
    }
    fs::write(prefix_marker, b"v6\n")?;
    fs::write(fonts_dir.join(CJK_FONTS_MARKER), b"v6\n")?;
    Ok(())
}
