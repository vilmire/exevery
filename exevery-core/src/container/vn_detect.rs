use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VnEngineDetection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archive_indicators: Vec<String>,
    pub has_korean_patch: bool,
    pub has_japanese_indicators: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommended_locale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommended_codepage: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_proxy_dlls: Vec<String>,
}

pub(super) fn contains_japanese_kana(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{FF66}'..='\u{FF9F}'
        )
    })
}

/// Whether `token` stands in a text that zeros end on both sides. Four bytes alone
/// also turn up by chance in the code of a large program.
fn token_in_text(bytes: &[u8], token: &[u8], unit: usize) -> bool {
    const LONGEST: usize = 256;
    let is_text = |c: &[u8]| match *c {
        [b] => matches!(b, b'\t' | b'\n' | b'\r' | 0x20..=0x7e | 0xa1..=0xfe),
        [low, high] => match u16::from_le_bytes([low, high]) {
            0x09
            | 0x0a
            | 0x0d
            | 0x20..=0x7e
            | 0x3000..=0x303f
            | 0x3131..=0x318e
            | 0xac00..=0xd7a3
            | 0xff01..=0xff5e => true,
            _ => false,
        },
        _ => false,
    };
    let is_end = |c: &[u8]| c.iter().all(|&b| b == 0);
    // Text up to a zero; the edge of the bytes counts as one.
    let ends = |mut units: Box<dyn Iterator<Item = &[u8]> + '_>| {
        units
            .by_ref()
            .take(LONGEST)
            .find(|c| !is_text(c))
            .is_none_or(is_end)
    };
    let mut from = 0;
    while let Some(step) = bytes[from..].iter().position(|&b| b == token[0]) {
        let at = from + step;
        from = at + 1;
        if bytes[at..].starts_with(token)
            && ends(Box::new(bytes[..at].rchunks_exact(unit)))
            && ends(Box::new(bytes[at + token.len()..].chunks_exact(unit)))
        {
            return true;
        }
    }
    false
}

pub(super) fn bytes_contain_korean_patch_indicators(bytes: &[u8]) -> bool {
    let ranges = pe_marker_scan_ranges_for_bytes(bytes);
    bytes_contain_korean_patch_indicators_in_ranges(bytes, &ranges)
}

pub(super) fn bytes_contain_korean_patch_indicators_in_ranges(
    bytes: &[u8],
    ranges: &[(usize, usize)],
) -> bool {
    // Font names and words of Korean programs, in CP949 ("굴림", "돋움", "바탕",
    // "맑은", "한글", "한패") and in UTF-16LE ("굴림", "맑은", "한글"). The name of a
    // code page or of the language is no sign: Steam and ICU carry those.
    let cp949_tokens: &[&[u8]] = &[
        b"\xb1\xbc\xb8\xb2",
        b"\xb5\xb8\xc0\xf2",
        b"\xb9\xd9\xc5\xc1",
        b"\xb8\xbc\xc0\xba",
        b"\xc7\xd1\xb1\xdb",
        b"\xc7\xd1\xc6\xd0",
    ];
    let utf16_tokens: &[&[u8]] = &[
        b"\x74\xae\x38\xb9",
        b"\x11\xb9\x40\xc7",
        b"\x5c\xd5\x00\xae",
    ];
    if ranges.iter().any(|&(start, end)| {
        let part = bytes.get(start..end).unwrap_or_default();
        cp949_tokens.iter().any(|t| token_in_text(part, t, 1))
            || utf16_tokens.iter().any(|t| token_in_text(part, t, 2))
    }) {
        return true;
    }
    for &(start, end) in ranges {
        let len = end.saturating_sub(start).min(65536);
        if len == 0 || start + len > bytes.len() {
            continue;
        }
        if let Ok(utf8_prefix) = std::str::from_utf8(&bytes[start..start + len]) {
            if contains_korean_hangul(utf8_prefix) {
                return true;
            }
        }
    }
    false
}

pub(super) fn bytes_contain_japanese_vn_indicators(bytes: &[u8]) -> bool {
    let ranges = pe_marker_scan_ranges_for_bytes(bytes);
    bytes_contain_japanese_vn_indicators_in_ranges(bytes, &ranges)
}

pub(super) fn bytes_contain_japanese_vn_indicators_in_ranges(
    bytes: &[u8],
    ranges: &[(usize, usize)],
) -> bool {
    // Shift-JIS ("ＭＳ ゴシック", "ＭＳ Ｐゴシック", "ＭＳ 明朝", "メイリオ"), the
    // same in UTF-16LE, and visual-novel engine names.
    let sjis_and_u16_tokens: &[&[u8]] = &[
        b"\x82\x6c\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4e",
        b"\x82\x6c\x82\x72 \x82\x6f\x83\x53\x83\x56\x83\x62\x83\x4e",
        b"\x82\x6c\x82\x72 \x96\xbe\x92\xa9",
        b"\x83\x81\x83\x43\x83\x8a\x83\x49",
        b"\x2d\xff\x33\xff\x20\x00\x54\x30\x57\x30\x63\x30\x4f\x30",
        b"\x2d\xff\x33\xff\x20\x00\x0e\x66\x1d\x67",
        b"TVP(KIRIKIRI)",
        b"Kirikiri",
        b"BGI/Ethornell",
        b"Buriko General Interpreter",
        b"SiglusEngine",
        b"CatSystem2",
        b"RealLive",
        b"YU-RIS",
        b"ArtemiS Engine",
    ];
    for tok in sjis_and_u16_tokens {
        if contains_subslice_in_ranges(bytes, ranges, tok) {
            return true;
        }
    }
    false
}

pub(super) const CORE_SYSTEM_DLL_EXCLUSIONS: &[&str] = &[
    "kernel32",
    "kernelbase",
    "ntdll",
    "user32",
    "gdi32",
    "advapi32",
    "win32u",
    "rpcrt4",
    "ole32",
    "oleaut32",
    "shell32",
    "shlwapi",
    "comctl32",
    "comdlg32",
    "ws2_32",
    "ucrtbase",
    "msvcrt",
    "sechost",
    "combase",
    "imm32",
    "winemac",
    "wow64",
    "wow64win",
    "wow64cpu",
    "wow64fex",
];

pub fn detect_vn_engine_and_cjk_in_dir(dir: &Path, target_exe: Option<&Path>) -> VnEngineDetection {
    let mut det = VnEngineDetection::default();
    if !dir.is_dir() {
        if let Some(exe) = target_exe.filter(|p| p.is_file()) {
            if let Ok(pe) = inspect_pe_executable(exe) {
                if pe.detected_resource_lang_ids.contains(&0x0412)
                    || pe.detected_locale.as_deref() == Some("ko-KR")
                {
                    det.has_korean_patch = true;
                    det.recommended_locale = Some("ko_KR.UTF-8".to_string());
                    det.recommended_codepage = Some("949".to_string());
                } else if pe.detected_resource_lang_ids.contains(&0x0411)
                    || pe.detected_locale.as_deref() == Some("ja-JP")
                {
                    det.has_japanese_indicators = true;
                    det.recommended_locale = Some("ja_JP.UTF-8".to_string());
                    det.recommended_codepage = Some("932".to_string());
                }
            }
        }
        return det;
    }

    let managed_ddraw = is_exevery_managed_ddraw_dir(dir);
    let mut dirs_to_scan = vec![dir.to_path_buf()];
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let dname = nfc_lower(p.file_name().and_then(|n| n.to_str()).unwrap_or(""));
                if !dname.starts_with('.')
                    && !matches!(
                        dname.as_str(),
                        "errors" | "logs" | "log" | "temp" | "tmp" | "crash" | "crashes"
                    )
                {
                    dirs_to_scan.push(p);
                }
            }
        }
    }

    let mut has_int_archive = false;
    let mut has_cs2_indicator = false;

    for scan_dir in &dirs_to_scan {
        let is_top_dir = scan_dir == dir;
        let Ok(entries) = fs::read_dir(scan_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let fname_raw = nfc_string(path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
            let fname_low = nfc_lower(&fname_raw);
            if fname_low.is_empty() || fname_low.starts_with('.') {
                continue;
            }
            if contains_korean_hangul(&fname_raw) {
                det.has_korean_patch = true;
            }
            if contains_japanese_kana(&fname_raw) {
                det.has_japanese_indicators = true;
            }
            if !path.is_file() {
                continue;
            }
            let file_len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            // 1. DLLs beside the program, Korean text hooks among them.
            if is_top_dir && ext == "dll" && file_len > 0 {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if stem == "ddraw" && managed_ddraw {
                    // The app's own cnc-ddraw.
                } else if !stem.is_empty()
                    && !CORE_SYSTEM_DLL_EXCLUSIONS.iter().any(|&ex| ex == stem)
                {
                    if !det.local_proxy_dlls.contains(&stem) {
                        det.local_proxy_dlls.push(stem.clone());
                    }
                    if let Ok(bytes) = fs::read(&path) {
                        if bytes_contain_korean_patch_indicators(&bytes) {
                            det.has_korean_patch = true;
                        }
                        let pe = analyze_pe_bytes(&path, &bytes);
                        if pe.detected_resource_lang_ids.contains(&0x0412) {
                            det.has_korean_patch = true;
                        }
                    }
                }
            }

            // 2. Visual-novel engine archives and configuration files.
            if ext == "xp3" || fname_low.ends_with(".xp3") {
                if det.engine_name.is_none() {
                    det.engine_name = Some("Kirikiri2/Z".to_string());
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
                if matches!(
                    fname_low.as_str(),
                    "han.xp3"
                        | "kor.xp3"
                        | "kr.xp3"
                        | "korean.xp3"
                        | "patch_kr.xp3"
                        | "patch_han.xp3"
                        | "hangul.xp3"
                ) || fname_low.contains("kor")
                    || fname_low.contains("han")
                {
                    det.has_korean_patch = true;
                } else if fname_low.starts_with("patch")
                    && file_len > 0
                    && file_len <= 4 * 1024 * 1024
                {
                    if let Ok(bytes) = fs::read(&path) {
                        if bytes_contain_korean_patch_indicators(&bytes) {
                            det.has_korean_patch = true;
                        }
                    }
                }
            } else if ext == "cf" || ext == "tjs" || ext == "ks" {
                if det.engine_name.is_none() && (ext == "cf" || ext == "tjs" || ext == "ks") {
                    det.engine_name = Some("Kirikiri2/Z".to_string());
                }
                if file_len > 0 && file_len <= 512 * 1024 {
                    if let Ok(bytes) = fs::read(&path) {
                        if bytes_contain_korean_patch_indicators(&bytes) {
                            det.has_korean_patch = true;
                        }
                    }
                }
            } else if ext == "arc"
                || fname_low == "bgi.gdb"
                || fname_low == "sysgrp.arc"
                || fname_low.starts_with("data0") && ext == "arc"
            {
                if det.engine_name.is_none() {
                    det.engine_name = Some("BGI/Ethornell".to_string());
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            } else if fname_low == "gameexe.dat" || fname_low == "scene.pck" {
                det.engine_name = Some("SiglusEngine".to_string());
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            } else if ext == "int" {
                has_int_archive = true;
                if matches!(
                    fname_low.as_str(),
                    "scene.int" | "image.int" | "pst.int" | "pcm.int" | "config.int"
                ) {
                    has_cs2_indicator = true;
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            } else if fname_low.starts_with("cs2") && ext == "exe" || fname_low == "startup.xml" {
                has_cs2_indicator = true;
            } else if ext == "ypf" || fname_low == "ysbin" {
                if det.engine_name.is_none() {
                    det.engine_name = Some("YU-RIS".to_string());
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            } else if fname_low == "seen.txt"
                || fname_low == "gameexe.ini"
                || fname_low == "reallive.exe"
                || fname_low == "avg32.exe"
            {
                if det.engine_name.is_none() {
                    det.engine_name = Some("RealLive".to_string());
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            } else if ext == "pfs" || fname_low.starts_with("root.pfs") {
                if det.engine_name.is_none() {
                    det.engine_name = Some("ArtemiS".to_string());
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            } else if fname_low == "nscript.dat"
                || fname_low == "arc.nsa"
                || fname_low == "arc1.nsa"
                || fname_low == "0.txt"
                || fname_low == "00.txt"
            {
                if det.engine_name.is_none() {
                    det.engine_name = Some("NScripter".to_string());
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            } else if ext == "wolf" {
                if det.engine_name.is_none() {
                    det.engine_name = Some("Wolf RPG Editor".to_string());
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            } else if matches!(ext.as_str(), "rgssad" | "rgss2a" | "rgss3a") {
                if det.engine_name.is_none() {
                    det.engine_name = Some("RPG Maker".to_string());
                }
                if !det.archive_indicators.contains(&fname_raw) {
                    det.archive_indicators.push(fname_raw.clone());
                }
            }
        }
    }

    if det.engine_name.is_none() && has_int_archive && has_cs2_indicator {
        det.engine_name = Some("CatSystem2".to_string());
    } else if det.engine_name.is_none() && has_int_archive {
        det.engine_name = Some("CatSystem2".to_string());
    }

    det.local_proxy_dlls.sort();

    let exe_to_check = target_exe
        .filter(|p| p.is_file())
        .map(Path::to_path_buf)
        .or_else(|| find_primary_exe_in_dir(dir).map(|rel| dir.join(rel)));
    if let Some(exe_path) = exe_to_check {
        if let Ok(bytes) = fs::read(&exe_path) {
            if bytes_contain_korean_patch_indicators(&bytes) {
                det.has_korean_patch = true;
            }
            if bytes_contain_japanese_vn_indicators(&bytes) {
                det.has_japanese_indicators = true;
            }
            let pe = analyze_pe_bytes(&exe_path, &bytes);
            if pe.detected_resource_lang_ids.contains(&0x0412)
                || pe.detected_locale.as_deref() == Some("ko-KR")
            {
                det.has_korean_patch = true;
            }
            if pe.detected_resource_lang_ids.contains(&0x0411)
                || pe.detected_locale.as_deref() == Some("ja-JP")
            {
                det.has_japanese_indicators = true;
            }
            if det.engine_name.is_none() {
                if contains_subslice(&bytes, b"TVP(KIRIKIRI)")
                    || contains_subslice(&bytes, b"Kirikiri")
                {
                    det.engine_name = Some("Kirikiri2/Z".to_string());
                } else if contains_subslice(&bytes, b"Buriko General Interpreter")
                    || contains_subslice(&bytes, b"BGI/Ethornell")
                {
                    det.engine_name = Some("BGI/Ethornell".to_string());
                } else if contains_subslice(&bytes, b"SiglusEngine") {
                    det.engine_name = Some("SiglusEngine".to_string());
                } else if contains_subslice(&bytes, b"CatSystem2") {
                    det.engine_name = Some("CatSystem2".to_string());
                }
            }
        }
    }

    if det.engine_name.is_some() && !det.has_korean_patch {
        det.has_japanese_indicators = true;
    }

    if det.has_korean_patch {
        det.recommended_locale = Some("ko_KR.UTF-8".to_string());
        det.recommended_codepage = Some("949".to_string());
    } else if det.has_japanese_indicators {
        det.recommended_locale = Some("ja_JP.UTF-8".to_string());
        det.recommended_codepage = Some("932".to_string());
    }

    det
}
