use super::*;

pub(super) fn contains_ascii_subslice_case_insensitive(
    haystack: &[u8],
    needle_lower: &[u8],
) -> bool {
    if needle_lower.is_empty() || haystack.len() < needle_lower.len() {
        return false;
    }
    let first = needle_lower[0];
    let nlen = needle_lower.len();
    let mut i = 0usize;
    while i + nlen <= haystack.len() {
        if haystack[i].eq_ignore_ascii_case(&first)
            && haystack[i..i + nlen].eq_ignore_ascii_case(needle_lower)
        {
            return true;
        }
        i += 1;
    }
    false
}

pub(super) fn contains_utf16le_subslice_case_insensitive(
    haystack: &[u8],
    needle_lower_ascii: &[u8],
) -> bool {
    let needed = needle_lower_ascii.len() * 2;
    if needed == 0 || haystack.len() < needed {
        return false;
    }
    haystack.windows(needed).any(|w| {
        needle_lower_ascii.iter().enumerate().all(|(i, &c)| {
            let lo = w[i * 2].to_ascii_lowercase();
            let hi = w[i * 2 + 1];
            lo == c && hi == 0
        })
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeAnalysisResult {
    pub path: String,
    pub architecture: String,
    pub is_64bit: bool,
    pub is_16bit_or_dos: bool,
    pub imported_graphics_dlls: Vec<String>,
    pub recommended_engine: String,
    pub recommended_graphics_backend: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imported_dlls: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detected_resource_lang_ids: Vec<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_locale: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_redistributable_packs: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PeSectionRange {
    virtual_address: u32,
    virtual_span: u32,
    raw_offset: u32,
    raw_size: u32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PeSectionEntry {
    range: PeSectionRange,
    name: [u8; 8],
}

/// Larger images are scanned in their headers and string-heavy sections only.
pub(super) const PE_BINARY_FULL_SCAN_MAX_BYTES: usize = 2 * 1024 * 1024;
pub(super) const PE_HEADER_SCAN_BYTES: usize = 4096;

pub(super) fn pe_section_entry_name(entry: &PeSectionEntry) -> &[u8] {
    let n = entry.name.iter().position(|&b| b == 0).unwrap_or(8);
    &entry.name[..n]
}

pub(super) fn pe_section_file_span(
    entry: &PeSectionEntry,
    file_len: usize,
) -> Option<(usize, usize)> {
    let start = entry.range.raw_offset as usize;
    let size = entry.range.raw_size as usize;
    if size == 0 || start >= file_len {
        return None;
    }
    Some((start, (start + size).min(file_len)))
}

pub(super) fn pe_section_scans_binary_markers(name: &[u8]) -> bool {
    name.starts_with(b".rdata")
        || name.starts_with(b".data")
        || name.starts_with(b".idata")
        || name.starts_with(b".rsrc")
        || name.starts_with(b".edata")
        || name.starts_with(b".didat")
        || name.starts_with(b".rodata")
}

pub(super) fn merge_byte_ranges(ranges: &mut Vec<(usize, usize)>) {
    if ranges.len() <= 1 {
        return;
    }
    ranges.sort_by_key(|r| r.0);
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges.drain(..) {
        if let Some((_, last_end)) = merged.last_mut() {
            if start <= *last_end {
                *last_end = (*last_end).max(end);
                continue;
            }
        }
        merged.push((start, end));
    }
    *ranges = merged;
}

pub(super) fn parse_pe_coff_sections(bytes: &[u8], pe_offset: usize) -> Vec<PeSectionEntry> {
    let mut sections = Vec::new();
    if pe_offset + 24 > bytes.len() {
        return sections;
    }
    let num_sections = u16::from_le_bytes([bytes[pe_offset + 6], bytes[pe_offset + 7]]) as usize;
    let size_opt_hdr = u16::from_le_bytes([bytes[pe_offset + 20], bytes[pe_offset + 21]]) as usize;
    let opt_off = pe_offset + 24;
    if size_opt_hdr < 2 || opt_off + size_opt_hdr > bytes.len() {
        return sections;
    }
    let sec_table_off = opt_off + size_opt_hdr;
    for i in 0..num_sections.min(96) {
        let s_off = sec_table_off + i * 40;
        if s_off + 40 > bytes.len() {
            break;
        }
        let mut name = [0u8; 8];
        name.copy_from_slice(&bytes[s_off..s_off + 8]);
        let virtual_span = u32::from_le_bytes([
            bytes[s_off + 8],
            bytes[s_off + 9],
            bytes[s_off + 10],
            bytes[s_off + 11],
        ]);
        let virtual_address = u32::from_le_bytes([
            bytes[s_off + 12],
            bytes[s_off + 13],
            bytes[s_off + 14],
            bytes[s_off + 15],
        ]);
        let raw_size = u32::from_le_bytes([
            bytes[s_off + 16],
            bytes[s_off + 17],
            bytes[s_off + 18],
            bytes[s_off + 19],
        ]);
        let raw_offset = u32::from_le_bytes([
            bytes[s_off + 20],
            bytes[s_off + 21],
            bytes[s_off + 22],
            bytes[s_off + 23],
        ]);
        sections.push(PeSectionEntry {
            range: PeSectionRange {
                virtual_address,
                virtual_span,
                raw_offset,
                raw_size,
            },
            name,
        });
    }
    sections
}

pub(super) fn pe_binary_marker_scan_ranges(bytes: &[u8], pe_offset: usize) -> Vec<(usize, usize)> {
    if bytes.len() <= PE_BINARY_FULL_SCAN_MAX_BYTES {
        return vec![(0, bytes.len())];
    }
    let sections = parse_pe_coff_sections(bytes, pe_offset);
    let mut ranges = vec![(0, PE_HEADER_SCAN_BYTES.min(bytes.len()))];
    for sec in &sections {
        if pe_section_scans_binary_markers(pe_section_entry_name(sec)) {
            if let Some(span) = pe_section_file_span(sec, bytes.len()) {
                ranges.push(span);
            }
        }
    }
    merge_byte_ranges(&mut ranges);
    if sections.is_empty() {
        vec![(0, PE_HEADER_SCAN_BYTES.min(bytes.len()))]
    } else {
        ranges
    }
}

pub(super) fn pe_marker_scan_ranges_for_bytes(bytes: &[u8]) -> Vec<(usize, usize)> {
    if bytes.is_empty() {
        return Vec::new();
    }
    if bytes.len() < 64 || &bytes[0..2] != b"MZ" {
        return vec![(0, bytes.len().min(65536))];
    }
    let pe_offset = u32::from_le_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]) as usize;
    if pe_offset + 6 > bytes.len() || &bytes[pe_offset..pe_offset + 4] != b"PE\0\0" {
        return vec![(0, bytes.len().min(65536))];
    }
    pe_binary_marker_scan_ranges(bytes, pe_offset)
}

pub(super) fn scan_pe_varfileinfo_translation_lang_ids(
    bytes: &[u8],
    scan_start: usize,
    scan_end: usize,
    lang_ids: &mut Vec<u16>,
) {
    let trans_pat: [u8; 24] = [
        b'T', 0, b'r', 0, b'a', 0, b'n', 0, b's', 0, b'l', 0, b'a', 0, b't', 0, b'i', 0, b'o', 0,
        b'n', 0, 0, 0,
    ];
    if scan_end.saturating_sub(scan_start) < trans_pat.len() + 8 {
        return;
    }
    let end = scan_end.min(bytes.len());
    let mut idx = scan_start;
    while idx + trans_pat.len() + 8 <= end {
        if bytes[idx..idx + trans_pat.len()] == trans_pat {
            let val_off = (idx + trans_pat.len() + 3) & !3;
            if val_off + 4 <= bytes.len() {
                let lang_id = u16::from_le_bytes([bytes[val_off], bytes[val_off + 1]]);
                if lang_id != 0 && !lang_ids.contains(&lang_id) {
                    lang_ids.push(lang_id);
                }
            }
        }
        idx += 1;
    }
}

pub(super) fn rva_to_file_offset(
    rva: u32,
    sections: &[PeSectionRange],
    file_len: usize,
) -> Option<usize> {
    if rva == 0 {
        return None;
    }
    for sec in sections {
        let span = sec.virtual_span.max(sec.raw_size);
        if rva >= sec.virtual_address && rva < sec.virtual_address.saturating_add(span) {
            let delta = rva - sec.virtual_address;
            if delta < sec.raw_size {
                let off = sec.raw_offset.saturating_add(delta) as usize;
                if off < file_len {
                    return Some(off);
                }
            }
        }
    }
    let direct = rva as usize;
    if sections.is_empty() && direct < file_len {
        Some(direct)
    } else {
        None
    }
}

/// COFF machine and export-directory name of a PE image held in memory. The
/// export name is the DLL's own idea of its name (`MFC100U.dll`), which
/// survives an installer storing the file as `F_CENTRAL_mfc100u_x86`.
pub(crate) fn pe_machine_and_export_name(bytes: &[u8]) -> Option<(u16, Option<String>)> {
    if bytes.len() < 64 || &bytes[0..2] != b"MZ" {
        return None;
    }
    let pe = u32::from_le_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]) as usize;
    if pe.checked_add(26)? > bytes.len() || &bytes[pe..pe + 4] != b"PE\0\0" {
        return None;
    }
    let machine = u16::from_le_bytes([bytes[pe + 4], bytes[pe + 5]]);
    let opt = pe + 24;
    let data_dirs = match u16::from_le_bytes([bytes[opt], bytes[opt + 1]]) {
        0x10b => opt + 96,
        0x20b => opt + 112,
        _ => return Some((machine, None)),
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let b = bytes.get(off..off.checked_add(4)?)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let sections: Vec<PeSectionRange> = parse_pe_coff_sections(bytes, pe)
        .iter()
        .map(|s| s.range)
        .collect();
    let name = read_u32(data_dirs)
        .and_then(|rva| rva_to_file_offset(rva, &sections, bytes.len()))
        .and_then(|dir| read_u32(dir.checked_add(12)?))
        .and_then(|rva| rva_to_file_offset(rva, &sections, bytes.len()))
        .and_then(|off| read_ascii_cstring(bytes, off, 260));
    Some((machine, name))
}

/// An ARM64X or ARM64EC image says AMD64 in its COFF header but holds ARM64
/// code: it carries CHPE metadata in its load config (ARM64X also an
/// `.a64xrm` section). Microsoft's x64 redistributables ship such builds next
/// to the plain x64 ones, under the same name.
pub(crate) fn pe_is_arm64_hybrid(bytes: &[u8]) -> bool {
    if bytes.len() < 64 || &bytes[0..2] != b"MZ" {
        return false;
    }
    let pe = u32::from_le_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]) as usize;
    if pe.saturating_add(26) > bytes.len() || &bytes[pe..pe + 4] != b"PE\0\0" {
        return false;
    }
    let sections = parse_pe_coff_sections(bytes, pe);
    if sections.iter().any(|s| s.name.starts_with(b".a64xrm")) {
        return true;
    }
    let opt = pe + 24;
    if bytes.get(opt..opt + 2) != Some(&0x20bu16.to_le_bytes()[..]) {
        return false;
    }
    let read = |off: usize, n: usize| -> Option<u64> {
        let b = bytes.get(off..off.checked_add(n)?)?;
        Some(
            b.iter()
                .rev()
                .fold(0u64, |acc, &x| (acc << 8) | u64::from(x)),
        )
    };
    // Data directory 10 is the load config; CHPEMetadataPointer sits at 0xC8.
    let ranges: Vec<PeSectionRange> = sections.iter().map(|s| s.range).collect();
    (|| {
        let rva = read(opt + 112 + 10 * 8, 4)? as u32;
        let dir = rva_to_file_offset(rva, &ranges, bytes.len())?;
        let size = read(dir, 4)?;
        (size >= 0xd0).then_some(())?;
        Some(read(dir + 0xc8, 8)? != 0)
    })()
    .unwrap_or(false)
}

pub(super) fn read_ascii_cstring(bytes: &[u8], offset: usize, max_len: usize) -> Option<String> {
    if offset >= bytes.len() {
        return None;
    }
    let end = (offset + max_len).min(bytes.len());
    let slice = &bytes[offset..end];
    let nul_pos = slice.iter().position(|&b| b == 0)?;
    if nul_pos == 0 {
        return None;
    }
    let name_bytes = &slice[..nul_pos];
    if !name_bytes
        .iter()
        .all(|&b| b.is_ascii_graphic() || b == b' ')
    {
        return None;
    }
    Some(String::from_utf8_lossy(name_bytes).to_string())
}

/// Reads a PE image's data directories:
/// - imports (1): the DLL names of its `IMAGE_IMPORT_DESCRIPTOR`s;
/// - resources (2): the languages of the `Type -> Name -> Language` tree and
///   the `(LANGID, CodePage)` pairs of `VS_VERSION_INFO`'s
///   `VarFileInfo\Translation`.
pub(super) fn parse_pe_import_and_resource_tables(
    bytes: &[u8],
    pe_offset: usize,
) -> (Vec<String>, Vec<u16>) {
    let mut imported_dlls: Vec<String> = Vec::new();
    let mut lang_ids: Vec<u16> = Vec::new();

    if pe_offset + 24 > bytes.len() {
        return (imported_dlls, lang_ids);
    }
    let size_opt_hdr = u16::from_le_bytes([bytes[pe_offset + 20], bytes[pe_offset + 21]]) as usize;
    let opt_off = pe_offset + 24;
    let sections = parse_pe_coff_sections(bytes, pe_offset);
    let section_ranges: Vec<PeSectionRange> = sections.iter().map(|s| s.range).collect();
    let mut rsrc_file_scan: Option<(usize, usize)> = None;

    if size_opt_hdr >= 2 && opt_off + size_opt_hdr <= bytes.len() {
        let opt_magic = u16::from_le_bytes([bytes[opt_off], bytes[opt_off + 1]]);
        let (num_rva_off, dd_off) = match opt_magic {
            0x010b => (opt_off + 92, opt_off + 96),   // PE32
            0x020b => (opt_off + 108, opt_off + 112), // PE32+
            _ => (0, 0),
        };

        if dd_off > 0 && num_rva_off + 4 <= bytes.len() {
            let num_dirs = u32::from_le_bytes([
                bytes[num_rva_off],
                bytes[num_rva_off + 1],
                bytes[num_rva_off + 2],
                bytes[num_rva_off + 3],
            ]) as usize;

            if num_dirs > 1 && dd_off + 16 <= bytes.len() {
                let import_rva = u32::from_le_bytes([
                    bytes[dd_off + 8],
                    bytes[dd_off + 9],
                    bytes[dd_off + 10],
                    bytes[dd_off + 11],
                ]);
                if let Some(mut desc_off) =
                    rva_to_file_offset(import_rva, &section_ranges, bytes.len())
                {
                    for _ in 0..512 {
                        if desc_off + 20 > bytes.len() {
                            break;
                        }
                        let orig_first_thunk = u32::from_le_bytes([
                            bytes[desc_off],
                            bytes[desc_off + 1],
                            bytes[desc_off + 2],
                            bytes[desc_off + 3],
                        ]);
                        let name_rva = u32::from_le_bytes([
                            bytes[desc_off + 12],
                            bytes[desc_off + 13],
                            bytes[desc_off + 14],
                            bytes[desc_off + 15],
                        ]);
                        let first_thunk = u32::from_le_bytes([
                            bytes[desc_off + 16],
                            bytes[desc_off + 17],
                            bytes[desc_off + 18],
                            bytes[desc_off + 19],
                        ]);
                        if orig_first_thunk == 0 && name_rva == 0 && first_thunk == 0 {
                            break;
                        }
                        if let Some(name_off) =
                            rva_to_file_offset(name_rva, &section_ranges, bytes.len())
                        {
                            if let Some(dll_name) = read_ascii_cstring(bytes, name_off, 128) {
                                let lower = dll_name.to_ascii_lowercase();
                                if !imported_dlls.contains(&lower) {
                                    imported_dlls.push(lower);
                                }
                            }
                        }
                        desc_off += 20;
                    }
                }
            }

            if num_dirs > 2 && dd_off + 24 <= bytes.len() {
                let rsrc_rva = u32::from_le_bytes([
                    bytes[dd_off + 16],
                    bytes[dd_off + 17],
                    bytes[dd_off + 18],
                    bytes[dd_off + 19],
                ]);
                let rsrc_size = u32::from_le_bytes([
                    bytes[dd_off + 20],
                    bytes[dd_off + 21],
                    bytes[dd_off + 22],
                    bytes[dd_off + 23],
                ]) as usize;
                if let Some(rsrc_base) = rva_to_file_offset(rsrc_rva, &section_ranges, bytes.len())
                {
                    collect_pe_resource_lang_ids(bytes, rsrc_base, 0, 0, &mut lang_ids);
                    let end = rsrc_base.saturating_add(rsrc_size).min(bytes.len());
                    if end > rsrc_base {
                        rsrc_file_scan = Some((rsrc_base, end));
                    }
                }
            }
        }
    }

    // Also `Translation\0` in UTF-16LE inside VS_VERSION_INFO.
    let trans_scan = rsrc_file_scan.or_else(|| {
        if bytes.len() <= PE_BINARY_FULL_SCAN_MAX_BYTES {
            Some((0, bytes.len()))
        } else {
            None
        }
    });
    if let Some((start, end)) = trans_scan {
        scan_pe_varfileinfo_translation_lang_ids(bytes, start, end, &mut lang_ids);
    }

    (imported_dlls, lang_ids)
}

pub(super) fn collect_pe_resource_lang_ids(
    bytes: &[u8],
    rsrc_base: usize,
    dir_rel_offset: usize,
    depth: usize,
    out_langs: &mut Vec<u16>,
) {
    if depth > 2 {
        return;
    }
    let dir_off = rsrc_base.saturating_add(dir_rel_offset);
    if dir_off + 16 > bytes.len() {
        return;
    }
    let named_count = u16::from_le_bytes([bytes[dir_off + 12], bytes[dir_off + 13]]) as usize;
    let id_count = u16::from_le_bytes([bytes[dir_off + 14], bytes[dir_off + 15]]) as usize;
    let total = named_count.saturating_add(id_count).min(64);
    for i in 0..total {
        let entry_off = dir_off + 16 + i * 8;
        if entry_off + 8 > bytes.len() {
            break;
        }
        let name_or_id = u32::from_le_bytes([
            bytes[entry_off],
            bytes[entry_off + 1],
            bytes[entry_off + 2],
            bytes[entry_off + 3],
        ]);
        let data_or_subdir = u32::from_le_bytes([
            bytes[entry_off + 4],
            bytes[entry_off + 5],
            bytes[entry_off + 6],
            bytes[entry_off + 7],
        ]);
        if depth == 2 && (name_or_id & 0x8000_0000) == 0 {
            let lang_id = (name_or_id & 0xFFFF) as u16;
            if lang_id != 0 && !out_langs.contains(&lang_id) {
                out_langs.push(lang_id);
            }
        } else if (data_or_subdir & 0x8000_0000) != 0 {
            let next_rel = (data_or_subdir & 0x7FFF_FFFF) as usize;
            if next_rel > dir_rel_offset {
                collect_pe_resource_lang_ids(bytes, rsrc_base, next_rel, depth + 1, out_langs);
            }
        }
    }
}

/// Inspects a Windows `.exe`, or a folder with some, for its architecture
/// (16-bit DOS/NE, 32-bit x86, 64-bit x86_64) and its DirectX, Vulkan,
/// DirectDraw and VC++ imports. Returns the engine and the graphics backend
/// (`auto`, `dxmt` or `d3dmetal`).
pub fn inspect_pe_executable(target_path: &Path) -> Result<PeAnalysisResult> {
    let exe_to_inspect = if target_path.is_dir() {
        if let Some(rel) = find_primary_exe_in_dir(target_path) {
            target_path.join(rel)
        } else {
            return Ok(PeAnalysisResult {
                path: target_path.to_string_lossy().to_string(),
                architecture: "unknown".to_string(),
                is_64bit: false,
                is_16bit_or_dos: false,
                imported_graphics_dlls: Vec::new(),
                recommended_engine: ENGINE_HOST_METAL_V1.to_string(),
                recommended_graphics_backend: "dxmt".to_string(),
                reason: "No .exe in the folder.".to_string(),
                imported_dlls: Vec::new(),
                detected_resource_lang_ids: Vec::new(),
                detected_locale: None,
                required_redistributable_packs: Vec::new(),
            });
        }
    } else {
        target_path.to_path_buf()
    };

    let bytes = fs::read(&exe_to_inspect)
        .with_context(|| format!("failed to read executable {}", exe_to_inspect.display()))?;

    Ok(analyze_pe_bytes(&exe_to_inspect, &bytes))
}

pub fn analyze_pe_bytes(path: &Path, bytes: &[u8]) -> PeAnalysisResult {
    let path_str = path.to_string_lossy().to_string();
    if bytes.len() < 64 || &bytes[0..2] != b"MZ" {
        return PeAnalysisResult {
            path: path_str,
            architecture: "dos_16bit".to_string(),
            is_64bit: false,
            is_16bit_or_dos: true,
            imported_graphics_dlls: Vec::new(),
            recommended_engine: ENGINE_HOST_METAL_V1.to_string(),
            recommended_graphics_backend: "auto".to_string(),
            reason: "An MS-DOS or unknown program, not a Windows one: it may not run.".to_string(),
            imported_dlls: Vec::new(),
            detected_resource_lang_ids: Vec::new(),
            detected_locale: None,
            required_redistributable_packs: Vec::new(),
        };
    }

    let pe_offset = u32::from_le_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]) as usize;
    if pe_offset + 6 > bytes.len() || &bytes[pe_offset..pe_offset + 4] != b"PE\0\0" {
        return PeAnalysisResult {
            path: path_str,
            architecture: "dos_or_win16".to_string(),
            is_64bit: false,
            is_16bit_or_dos: true,
            imported_graphics_dlls: Vec::new(),
            recommended_engine: ENGINE_HOST_METAL_V1.to_string(),
            recommended_graphics_backend: "auto".to_string(),
            reason: "A 16-bit Windows (NE) or DOS program: it may not run.".to_string(),
            imported_dlls: Vec::new(),
            detected_resource_lang_ids: Vec::new(),
            detected_locale: None,
            required_redistributable_packs: Vec::new(),
        };
    }

    let machine = u16::from_le_bytes([bytes[pe_offset + 4], bytes[pe_offset + 5]]);
    let (architecture, is_64bit) = match machine {
        0x8664 => ("x86_64".to_string(), true),
        0x014c => ("x86_32".to_string(), false),
        0xaa64 => ("arm64".to_string(), true),
        _ => (format!("0x{machine:04x}"), false),
    };

    let (mut imported_dlls, detected_resource_lang_ids) =
        parse_pe_import_and_resource_tables(bytes, pe_offset);
    let marker_scan_ranges = pe_binary_marker_scan_ranges(bytes, pe_offset);
    let mut detected_locale =
        infer_locale_from_lang_ids(&detected_resource_lang_ids).map(str::to_string);
    // A multilingual program follows the Mac, whatever texts it carries.
    let multilingual = lang_ids_are_multilingual(&detected_resource_lang_ids);
    if !multilingual
        && (contains_korean_hangul(&path_str)
            || contains_subslice_in_ranges(
                bytes,
                &marker_scan_ranges,
                b"\xbb\xd1\xbf\xe4\xbb\xd1\xbf\xe4",
            )
            || contains_subslice_in_ranges(
                bytes,
                &marker_scan_ranges,
                b"\xc8\xaf\xbc\xbc\xc3\xeb\xc8\xa3\xc0\xfc",
            )
            || bytes_contain_korean_patch_indicators_in_ranges(bytes, &marker_scan_ranges))
    {
        detected_locale = Some("ko-KR".to_string());
    } else if !multilingual
        && detected_locale.is_none()
        && (contains_japanese_kana(&path_str)
            || bytes_contain_japanese_vn_indicators_in_ranges(bytes, &marker_scan_ranges))
    {
        detected_locale = Some("ja-JP".to_string());
    }

    // Known graphics and redistributable DLL names anywhere in the image, which
    // also covers delay-loaded DLLs.
    let known_graphics_dlls = [
        "d3d12.dll",
        "d3d11.dll",
        "d3d10core.dll",
        "d3d10.dll",
        "dxgi.dll",
        "d3d9.dll",
        "d3d8.dll",
        "ddraw.dll",
        "vulkan-1.dll",
        "opengl32.dll",
    ];
    let mut imported_graphics_dlls = Vec::new();
    for dll in known_graphics_dlls {
        if imported_dlls.iter().any(|d| d == dll)
            || contains_ascii_subslice_case_insensitive_in_ranges(
                bytes,
                &marker_scan_ranges,
                dll.as_bytes(),
            )
        {
            imported_graphics_dlls.push(dll.to_string());
            if !imported_dlls.iter().any(|d| d == dll) {
                imported_dlls.push(dll.to_string());
            }
        }
    }
    for spec in REDISTRIBUTABLE_CATALOG {
        for &trig in spec.trigger_dlls {
            if !imported_dlls.iter().any(|d| d == trig)
                && contains_ascii_subslice_case_insensitive_in_ranges(
                    bytes,
                    &marker_scan_ranges,
                    trig.as_bytes(),
                )
            {
                imported_dlls.push(trig.to_string());
            }
        }
    }
    for common_win_dll in [
        "gdi32.dll",
        "user32.dll",
        "dsound.dll",
        "winmm.dll",
        "wing32.dll",
        "sdl2.dll",
        "advapi32.dll",
        "kernel32.dll",
    ] {
        if !imported_dlls
            .iter()
            .any(|d| d.eq_ignore_ascii_case(common_win_dll))
            && contains_ascii_subslice_case_insensitive_in_ranges(
                bytes,
                &marker_scan_ranges,
                common_win_dll.as_bytes(),
            )
        {
            imported_dlls.push(common_win_dll.to_string());
        }
    }
    let required_redistributable_packs = redistributable_packs_for_imported_dlls(&imported_dlls);

    let has_d3d12 = imported_graphics_dlls.iter().any(|d| d == "d3d12.dll");
    let has_d3d11 = imported_graphics_dlls
        .iter()
        .any(|d| d == "d3d11.dll" || d == "d3d10.dll" || d == "d3d10core.dll");
    let has_dxgi = imported_graphics_dlls.iter().any(|d| d == "dxgi.dll");
    let has_d3d9 = imported_graphics_dlls
        .iter()
        .any(|d| d == "d3d9.dll" || d == "d3d8.dll");
    let has_vulkan = imported_graphics_dlls.iter().any(|d| d == "vulkan-1.dll");
    let has_ddraw = imported_graphics_dlls.iter().any(|d| d == "ddraw.dll");

    let (recommended_engine, recommended_graphics_backend, reason) = if has_d3d12 {
        let user_gptk_available = detect_user_installed_d3dmetal(Path::new("")).is_some();
        if user_gptk_available {
            (
                ENGINE_HOST_METAL_V1.to_string(),
                "d3dmetal".to_string(),
                "Imports Direct3D 12, and D3DMetal is installed.".to_string(),
            )
        } else {
            (
                ENGINE_HOST_METAL_V1.to_string(),
                "dxmt".to_string(),
                "Imports Direct3D 12.".to_string(),
            )
        }
    } else if has_d3d11 || (is_64bit && has_dxgi) || has_vulkan {
        (
            ENGINE_HOST_METAL_V1.to_string(),
            "dxmt".to_string(),
            "Imports Direct3D 11, DXGI or Vulkan.".to_string(),
        )
    } else if has_d3d9 && !has_ddraw {
        (
            ENGINE_HOST_METAL_V1.to_string(),
            "auto".to_string(),
            "Imports Direct3D 8 or 9.".to_string(),
        )
    } else if !is_64bit && has_ddraw {
        (
            ENGINE_HOST_METAL_V1.to_string(),
            "dxmt".to_string(),
            "A 32-bit DirectDraw game: cnc-ddraw is used.".to_string(),
        )
    } else if is_64bit {
        (
            ENGINE_HOST_METAL_V1.to_string(),
            "dxmt".to_string(),
            "A 64-bit Windows program.".to_string(),
        )
    } else {
        (
            ENGINE_HOST_METAL_V1.to_string(),
            "dxmt".to_string(),
            "A 32-bit Windows program.".to_string(),
        )
    };

    PeAnalysisResult {
        path: path_str,
        architecture,
        is_64bit,
        is_16bit_or_dos: false,
        imported_graphics_dlls,
        recommended_engine,
        recommended_graphics_backend,
        reason,
        imported_dlls,
        detected_resource_lang_ids,
        detected_locale,
        required_redistributable_packs,
    }
}

pub(super) fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    contains_subslice_in_range(haystack, 0, haystack.len(), needle)
}

pub(super) fn contains_subslice_in_range(
    bytes: &[u8],
    start: usize,
    end: usize,
    needle: &[u8],
) -> bool {
    if needle.is_empty() {
        return false;
    }
    let end = end.min(bytes.len());
    if end.saturating_sub(start) < needle.len() {
        return false;
    }
    let hay = &bytes[start..end];
    let first = needle[0];
    let nlen = needle.len();
    let mut i = 0usize;
    while i + nlen <= hay.len() {
        if hay[i] == first && hay[i..i + nlen] == *needle {
            return true;
        }
        i += 1;
    }
    false
}

pub(super) fn contains_subslice_in_ranges(
    bytes: &[u8],
    ranges: &[(usize, usize)],
    needle: &[u8],
) -> bool {
    ranges
        .iter()
        .any(|&(start, end)| contains_subslice_in_range(bytes, start, end, needle))
}

pub(super) fn contains_ascii_subslice_case_insensitive_in_ranges(
    bytes: &[u8],
    ranges: &[(usize, usize)],
    needle_lower: &[u8],
) -> bool {
    ranges.iter().any(|&(start, end)| {
        let end = end.min(bytes.len());
        if end.saturating_sub(start) < needle_lower.len() {
            return false;
        }
        contains_ascii_subslice_case_insensitive(&bytes[start..end], needle_lower)
    })
}

/// A PE file Wine marks as its own ("Wine builtin DLL" in the DOS stub, or
/// "Wine placeholder DLL" where a module lives in a folder of its own, as the
/// Direct3D ones do). The loader replaces such a file with the builtin of the
/// same name from the runtime, so changing the copy in a prefix changes nothing
/// that runs.
pub(super) fn is_wine_builtin_pe(path: &Path) -> bool {
    let head = pe_head(path);
    [&b"Wine builtin DLL"[..], b"Wine placeholder DLL"]
        .iter()
        .any(|mark| head.windows(mark.len()).any(|w| w == *mark))
}

pub(super) fn pe_is_i386(path: &Path) -> bool {
    let head = pe_head(path);
    let Some(at) = head.get(0x3c..0x40) else {
        return false;
    };
    let at = u32::from_le_bytes([at[0], at[1], at[2], at[3]]) as usize;
    head.get(at..at.saturating_add(6)) == Some(b"PE\0\0\x4c\x01")
}

fn pe_head(path: &Path) -> Vec<u8> {
    let mut head = Vec::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = std::io::Read::read_to_end(&mut std::io::Read::take(file, 0x400), &mut head);
    }
    head
}
