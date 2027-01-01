use super::*;

pub(super) fn contains_korean_hangul(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}'
        )
    })
}

pub(super) fn find_repo_cjk_font_fix_script(prefix_dir: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(env_prof) = std::env::var("EXEVERY_PROFILES_DIR") {
        let trimmed = env_prof.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed).join("common/cjk-font-fix.sh"));
        }
    }
    if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
        if let Some(data_dir) = inst_dir.parent().and_then(Path::parent) {
            candidates.push(data_dir.join("profiles/common/cjk-font-fix.sh"));
        }
    }
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(exe_dir) = cur_exe.parent() {
            candidates.push(exe_dir.join("../profiles/common/cjk-font-fix.sh"));
            candidates.push(exe_dir.join("../Resources/profiles/common/cjk-font-fix.sh"));
            candidates.push(exe_dir.join("../../profiles/common/cjk-font-fix.sh"));
            candidates.push(exe_dir.join("../../../profiles/common/cjk-font-fix.sh"));
        }
    }
    if let Some(repo_root) = crate::source_root() {
        candidates.push(repo_root.join("profiles/common/cjk-font-fix.sh"));
    }
    candidates.push(PathBuf::from(
        "/Applications/Exevery.app/Contents/Resources/profiles/common/cjk-font-fix.sh",
    ));
    candidates.into_iter().find(|p| p.is_file())
}

pub(super) fn upsert_wine_reg_section(
    reg_path: &Path,
    section_header: &str,
    marker: &str,
    body: &str,
) {
    let mut content = if reg_path.is_file() {
        fs::read_to_string(reg_path).unwrap_or_default()
    } else {
        String::from("WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n")
    };
    if !content.contains(marker) {
        content.push_str(&format!("\n{marker}\n{section_header}\n{body}\n"));
        let _ = fs::write(reg_path, content);
    }
}

/// Decode a quoted Wine v2 value name (server/unicode.c: parse_strW).
/// Reject malformed/unknown escapes and invalid UTF-16 rather than aliasing a
/// custom value through lossy decoding. No Unicode normalization is applied.
pub(super) fn cjk_wine_value_name(raw: &str) -> Option<String> {
    let raw = raw.trim().strip_prefix('"')?.strip_suffix('"')?;
    let mut chars = raw.chars().peekable();
    let mut units = Vec::new();
    while let Some(ch) = chars.next() {
        if ch == '"' || ch.is_control() {
            return None;
        }
        if ch != '\\' {
            units.extend(ch.encode_utf16(&mut [0; 2]).iter().copied());
            continue;
        }
        let escaped = chars.next()?;
        let unit = match escaped {
            '\\' => b'\\' as u16,
            '"' => b'"' as u16,
            'a' => 7,
            'b' => 8,
            'e' => 27,
            'f' => 12,
            'n' => 10,
            'r' => 13,
            't' => 9,
            'v' => 11,
            'x' | '0'..='7' => {
                let (radix, limit, mut value, mut count) = if escaped == 'x' {
                    (16, 4, 0, 0)
                } else {
                    (8, 3, escaped.to_digit(8)?, 1)
                };
                while count < limit {
                    let Some(digit) = chars.peek().and_then(|c| c.to_digit(radix)) else {
                        break;
                    };
                    chars.next();
                    value = value * radix + digit;
                    count += 1;
                }
                if count == 0 {
                    return None;
                }
                value as u16
            }
            _ => return None,
        };
        units.push(unit);
    }
    String::from_utf16(&units).ok()
}

pub(super) fn cjk_wine_names_equal(left: &str, right: &str) -> bool {
    match (cjk_wine_value_name(left), cjk_wine_value_name(right)) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(&right),
        _ => false,
    }
}

/// Reconcile only core-owned font values, including duplicate serialized sections.
/// Comments are disposable and cannot certify the registry's desired state.
pub(super) fn reconcile_cjk_font_registry(reg_path: &Path, body: &str) {
    let mut content = fs::read_to_string(reg_path)
        .unwrap_or_else(|_| String::from("WINE REGISTRY Version 2\n\n"));
    let desired = format!(
        "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontSubstitutes]\n{body}"
    );
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    for line in desired.lines() {
        if line.starts_with('[') {
            let section = line[1..line.find(']').unwrap()].to_string();
            sections.push((section, Vec::new()));
        } else if line.starts_with('"') && line.contains('=') {
            sections.last_mut().unwrap().1.push(line.to_string());
        }
    }
    for (header, values) in sections {
        let mut in_section = false;
        content = content
            .lines()
            .map(|line| {
                let trimmed = line.trim();
                if trimmed.starts_with('[') {
                    in_section = trimmed
                        .find(']')
                        .is_some_and(|end| trimmed[1..end].eq_ignore_ascii_case(&header));
                }
                if in_section {
                    if let Some((key, _)) = trimmed.split_once('=') {
                        if let Some(value) = values.iter().find(|value| {
                            cjk_wine_names_equal(value.split_once('=').unwrap().0, key.trim())
                        }) {
                            return value.clone();
                        }
                    }
                }
                line.to_string()
            })
            .collect::<Vec<_>>()
            .join("\n");
        content.push('\n');
        // Missing values may go in the first section: every existing equivalent
        // in later sections is repaired above.
        let token = format!("[{header}]");
        if let Some(start) = content.find(&token) {
            let body_start = content[start..].find('\n').unwrap() + start + 1;
            let body_end = content[body_start..]
                .find("\n[")
                .map_or(content.len(), |end| body_start + end);
            let existing = &content[body_start..body_end];
            let missing = values
                .iter()
                .filter(|value| {
                    let key = value.split_once('=').unwrap().0;
                    !existing.lines().any(|line| {
                        line.split_once('=')
                            .is_some_and(|(name, _)| cjk_wine_names_equal(name.trim(), key))
                    })
                })
                .map(|value| format!("{value}\n"))
                .collect::<String>();
            content.insert_str(body_start, &missing);
        } else {
            content.push_str(&format!("\n{token} 1760000000\n{}\n", values.join("\n")));
        }
    }
    // The runner reads this as an ownership hint; it proves nothing here.
    let marker = "# Exevery CJK FontSubstitutes and FontLink v6";
    if !content.contains(marker) {
        content.push_str(&format!("\n{marker}\n"));
    }
    if fs::read_to_string(reg_path).ok().as_deref() != Some(&content) {
        let _ = fs::write(reg_path, content);
    }
}

pub(super) fn encode_korean_mac_cp949_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2);
    for ch in s.chars() {
        match ch {
            '맑' => out.extend_from_slice(&[0xB8, 0xBC]),
            '은' => out.extend_from_slice(&[0xC0, 0xBA]),
            '고' => out.extend_from_slice(&[0xB0, 0xED]),
            '딕' => out.extend_from_slice(&[0xB5, 0xF1]),
            '굴' => out.extend_from_slice(&[0xB1, 0xBC]),
            '림' => out.extend_from_slice(&[0xB8, 0xB2]),
            '체' => out.extend_from_slice(&[0xC3, 0xBC]),
            '돋' => out.extend_from_slice(&[0xB5, 0xB8]),
            '움' => out.extend_from_slice(&[0xBF, 0xF2]),
            '바' => out.extend_from_slice(&[0xB9, 0xD9]),
            '탕' => out.extend_from_slice(&[0xC5, 0xC1]),
            c if c.is_ascii() => out.push(c as u8),
            _ => out.push(b'?'),
        }
    }
    out
}

pub(super) fn encode_utf16be_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_be_bytes());
    }
    out
}

pub(super) fn cjk_script_of_locale(raw: &str) -> Option<&'static str> {
    let low = raw.trim().to_ascii_lowercase();
    if low.starts_with("ja") {
        Some("ja")
    } else if low.starts_with("zh_tw")
        || low.starts_with("zh-tw")
        || low.starts_with("zh_hk")
        || low.starts_with("zh-hk")
        || low.contains("hant")
    {
        Some("zh-tw")
    } else if low.starts_with("zh") {
        Some("zh-cn")
    } else if low.starts_with("ko") {
        Some("ko")
    } else {
        None
    }
}

/// The CJK script this Mac is set to, or `"neutral"` for every other language. GUI apps
/// usually have no `LANG`, so the system setting decides when the environment does not.
pub fn detect_host_cjk_script() -> &'static str {
    if let Ok(explicit) = std::env::var("EXEVERY_HOST_LANG") {
        if !explicit.trim().is_empty() {
            return cjk_script_of_locale(&explicit).unwrap_or("neutral");
        }
    }
    for var_name in ["LC_ALL", "LANG"] {
        if let Some(script) = std::env::var(var_name)
            .ok()
            .and_then(|val| cjk_script_of_locale(&val))
        {
            return script;
        }
    }
    std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| cjk_script_of_locale(&String::from_utf8_lossy(&out.stdout)))
        .unwrap_or("neutral")
}

/// The face standing in for Windows UI fonts. Arial covers the non-CJK Windows code pages.
pub fn primary_ui_font_for_script(host_script: &str) -> &'static str {
    match host_script {
        "ja" => "Meiryo",
        "zh-cn" => "Microsoft YaHei",
        "zh-tw" => "Microsoft JhengHei",
        "ko" => "Malgun Gothic",
        _ => "Arial",
    }
}

pub fn host_ordered_fontlink_chain(host_script: &str) -> String {
    let entries: &[&str] = match host_script {
        "ja" => &[
            "meiryo.ttf,Meiryo",
            "msgothic.ttf,MS Gothic",
            "malgun.ttf,Malgun Gothic",
            "msyh.ttf,Microsoft YaHei",
            "msjh.ttf,Microsoft JhengHei",
            "simsun.ttf,SimSun",
            "gulim.ttf,Gulim",
            "AppleSDGothicNeo.ttc,Apple SD Gothic Neo",
        ],
        "zh-cn" => &[
            "msyh.ttf,Microsoft YaHei",
            "simsun.ttf,SimSun",
            "simhei.ttf,SimHei",
            "msjh.ttf,Microsoft JhengHei",
            "meiryo.ttf,Meiryo",
            "malgun.ttf,Malgun Gothic",
            "msgothic.ttf,MS Gothic",
            "gulim.ttf,Gulim",
            "AppleSDGothicNeo.ttc,Apple SD Gothic Neo",
        ],
        "zh-tw" => &[
            "msjh.ttf,Microsoft JhengHei",
            "pmingliu.ttf,PMingLiU",
            "msyh.ttf,Microsoft YaHei",
            "simsun.ttf,SimSun",
            "meiryo.ttf,Meiryo",
            "malgun.ttf,Malgun Gothic",
            "msgothic.ttf,MS Gothic",
            "gulim.ttf,Gulim",
            "AppleSDGothicNeo.ttc,Apple SD Gothic Neo",
        ],
        _ => &[
            "malgun.ttf,Malgun Gothic",
            "gulim.ttf,Gulim",
            "meiryo.ttf,Meiryo",
            "msgothic.ttf,MS Gothic",
            "msyh.ttf,Microsoft YaHei",
            "msjh.ttf,Microsoft JhengHei",
            "simsun.ttf,SimSun",
            "AppleSDGothicNeo.ttc,Apple SD Gothic Neo",
        ],
    };
    let mut s = String::new();
    for e in entries.iter().chain(SCRIPT_FALLBACK_LINKS) {
        s.push_str(e);
        s.push_str("\\0");
    }
    s
}

/// After the CJK faces, a macOS face for each script a Windows UI font draws
/// and the one standing in for it here does not, such as Thai. Wine links them
/// in when the selected font lacks a character and skips one the Mac does not
/// have. Each covers its own script only, so the order favours no language.
const SCRIPT_FALLBACK_LINKS: &[&str] = &[
    "Thonburi.ttc,Thonburi",
    "GeezaPro.ttc,Geeza Pro",
    "ArialHB.ttc,Arial Hebrew",
    "Kohinoor.ttc,Kohinoor Devanagari",
    "KohinoorBangla.ttc,Kohinoor Bangla",
    "KohinoorGujarati.ttc,Kohinoor Gujarati",
    "KohinoorTelugu.ttc,Kohinoor Telugu",
    "Gurmukhi MN.ttc,Gurmukhi MN",
    "Kannada MN.ttc,Kannada MN",
    "Malayalam MN.ttc,Malayalam MN",
    "Tamil MN.ttc,Tamil MN",
    "Oriya MN.ttc,Oriya MN",
    "Sinhala MN.ttc,Sinhala MN",
    "Khmer MN.ttc,Khmer MN",
    "Lao MN.ttc,Lao MN",
    "Myanmar MN.ttc,Myanmar MN",
    "NotoSansArmenian.ttc,Noto Sans Armenian",
    "NotoSansSyriac-Regular.ttf,Noto Sans Syriac",
    "KefaIII.ttf,Kefa III",
    "PlantagenetCherokee.ttf,Plantagenet Cherokee",
    "Apple Symbols.ttf,Apple Symbols",
];

pub(super) fn ensure_keys_in_reg_section(
    updated: &mut String,
    section_header: &str,
    required_keys: &[(&str, &str)],
) {
    if let Some(sec_idx) = updated.find(section_header) {
        let after_header = &updated[sec_idx..];
        let line_end_rel = after_header.find('\n').unwrap_or(after_header.len());
        let sec_body_start = sec_idx + line_end_rel;
        let next_sec_rel = updated[sec_body_start..]
            .find("\n[")
            .unwrap_or(updated.len() - sec_body_start);
        let sec_end = sec_body_start + next_sec_rel;
        let sec_slice = &updated[sec_body_start..sec_end];
        let mut missing_lines = String::new();
        for &(prefix, full_line) in required_keys {
            if !sec_slice.contains(prefix) {
                missing_lines.push('\n');
                missing_lines.push_str(full_line);
            }
        }
        if !missing_lines.is_empty() {
            updated.insert_str(sec_body_start, &missing_lines);
        }
    }
}

/// `dpi` is the app's Windows DPI (`windows_dpi_for_display_limit`): every
/// `LogPixels` this file holds is brought to it, so the programs that start
/// before the launch-time registry import see the scale the rest will.
pub fn replace_font_smoothing_in_reg_content_at_dpi(content: &str, dpi: u32) -> (String, bool) {
    let log_pixels = format!("\"LogPixels\"=dword:{dpi:08x}");
    let mut updated = content
        .replace("\"FontSmoothing\"=\"0\"", "\"FontSmoothing\"=\"2\"")
        .replace("\"FontSmoothing\"=\"1\"", "\"FontSmoothing\"=\"2\"")
        .replace(
            "\"FontSmoothingType\"=dword:00000000",
            "\"FontSmoothingType\"=dword:00000002",
        )
        .replace(
            "\"FontSmoothingType\"=dword:00000001",
            "\"FontSmoothingType\"=dword:00000002",
        )
        .replace(
            "\"FontSmoothingGamma\"=dword:00000000",
            "\"FontSmoothingGamma\"=dword:00000578",
        )
        .replace(
            "\"FontSmoothingOrientation\"=dword:00000000",
            "\"FontSmoothingOrientation\"=dword:00000001",
        )
        .replace("\"RetinaMode\"=\"n\"", "\"RetinaMode\"=\"y\"")
        .replace("\"RetinaMode\"=\"N\"", "\"RetinaMode\"=\"y\"")
        .replace("\"RetinaMode\"=\"0\"", "\"RetinaMode\"=\"y\"")
        .replace("\"RetinaMode\"=\"false\"", "\"RetinaMode\"=\"y\"")
        .replace(
            "\"DisableEmbeddedBitmaps\"=\"N\"",
            "\"DisableEmbeddedBitmaps\"=\"Y\"",
        )
        .replace(
            "\"DisableEmbeddedBitmaps\"=\"n\"",
            "\"DisableEmbeddedBitmaps\"=\"Y\"",
        )
        .replace(
            "00,00,00,00,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00",
            "00,00,00,01,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00",
        )
        .replace(
            "00,00,00,01,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00",
            "00,00,00,01,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00",
        )
        .replace(
            "00,00,00,81,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00",
            "00,00,00,81,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00",
        )
        .replace(
            "\"MS Shell Dlg\"=\"NanumGothic\"",
            "\"MS Shell Dlg\"=\"Malgun Gothic\"",
        )
        .replace(
            "\"MS Shell Dlg 2\"=\"NanumGothic\"",
            "\"MS Shell Dlg 2\"=\"Malgun Gothic\"",
        )
        .replace("\"Tahoma\"=\"NanumGothic\"", "\"Tahoma\"=\"Malgun Gothic\"")
        .replace(
            "\"Segoe UI\"=\"NanumGothic\"",
            "\"Segoe UI\"=\"Malgun Gothic\"",
        )
        .replace(
            "\"Microsoft Sans Serif\"=\"NanumGothic\"",
            "\"Microsoft Sans Serif\"=\"Malgun Gothic\"",
        )
        .replace(
            "\"MS Sans Serif\"=\"NanumGothic\"",
            "\"MS Sans Serif\"=\"Malgun Gothic\"",
        )
        .replace("\"Arial\"=\"NanumGothic\"", "\"Arial\"=\"Malgun Gothic\"")
        .replace("\"System\"=\"NanumGothic\"", "\"System\"=\"Malgun Gothic\"")
        .replace(
            "\"Malgun Gothic\"=\"NanumGothic\"",
            "\"Malgun Gothic\"=\"Malgun Gothic\"",
        )
        .replace("\"Gulim\"=\"NanumGothic\"", "\"Gulim\"=\"Gulim\"")
        .replace("\"GulimChe\"=\"NanumGothic\"", "\"GulimChe\"=\"GulimChe\"")
        .replace("\"Dotum\"=\"NanumGothic\"", "\"Dotum\"=\"Dotum\"")
        .replace("\"DotumChe\"=\"NanumGothic\"", "\"DotumChe\"=\"DotumChe\"")
        .replace("\"Batang\"=\"NanumGothic\"", "\"Batang\"=\"Batang\"")
        .replace("\"BatangChe\"=\"NanumGothic\"", "\"BatangChe\"=\"Batang\"")
        .replace(
            "\"맑은 고딕\"=\"NanumGothic\"",
            "\"맑은 고딕\"=\"Malgun Gothic\"",
        )
        .replace("\"굴림\"=\"NanumGothic\"", "\"굴림\"=\"Gulim\"")
        .replace("\"굴림체\"=\"NanumGothic\"", "\"굴림체\"=\"GulimChe\"")
        .replace("\"돋움\"=\"NanumGothic\"", "\"돋움\"=\"Dotum\"")
        .replace("\"돋움체\"=\"NanumGothic\"", "\"돋움체\"=\"DotumChe\"")
        .replace("\"바탕\"=\"NanumGothic\"", "\"바탕\"=\"Batang\"")
        .replace("\"바탕체\"=\"NanumGothic\"", "\"바탕체\"=\"Batang\"")
        .replace("\"Gungsuh\"=\"NanumGothic\"", "\"Gungsuh\"=\"Batang\"")
        .replace(
            "\"GungsuhChe\"=\"NanumGothic\"",
            "\"GungsuhChe\"=\"Batang\"",
        )
        .replace(
            "\"\\xad74\\xb9bc\"=\"NanumGothic\"",
            "\"\\xad74\\xb9bc\"=\"Gulim\"",
        )
        .replace(
            "\"\\xad74\\xb9bc\\xccb4\"=\"NanumGothic\"",
            "\"\\xad74\\xb9bc\\xccb4\"=\"GulimChe\"",
        )
        .replace(
            "\"\\xb3cb\\xc6c0\"=\"NanumGothic\"",
            "\"\\xb3cb\\xc6c0\"=\"Dotum\"",
        )
        .replace(
            "\"\\xb3cb\\xc6c0\\xccb4\"=\"NanumGothic\"",
            "\"\\xb3cb\\xc6c0\\xccb4\"=\"DotumChe\"",
        )
        .replace(
            "\"\\xbc14\\xd0d5\"=\"NanumGothic\"",
            "\"\\xbc14\\xd0d5\"=\"Batang\"",
        )
        .replace(
            "\"\\xbc14\\xd0d5\\xccb4\"=\"NanumGothic\"",
            "\"\\xbc14\\xd0d5\\xccb4\"=\"Batang\"",
        )
        .replace(
            "\"\\xad81\\xc11c\"=\"NanumGothic\"",
            "\"\\xad81\\xc11c\"=\"Batang\"",
        )
        .replace(
            "\"\\xad81\\xc11c\\xccb4\"=\"NanumGothic\"",
            "\"\\xad81\\xc11c\\xccb4\"=\"Batang\"",
        )
        .replace("=\"NanumGothic\"", "=\"Malgun Gothic\"");
    for other in [96u32, 120, 144, 168, 192] {
        if other != dpi {
            updated = updated.replace(&format!("\"LogPixels\"=dword:{other:08x}"), &log_pixels);
        }
    }

    let desktop_required_keys = [
        ("\"FontSmoothing\"=", "\"FontSmoothing\"=\"2\""),
        (
            "\"FontSmoothingType\"=",
            "\"FontSmoothingType\"=dword:00000002",
        ),
        (
            "\"FontSmoothingGamma\"=",
            "\"FontSmoothingGamma\"=dword:00000578",
        ),
        (
            "\"FontSmoothingOrientation\"=",
            "\"FontSmoothingOrientation\"=dword:00000001",
        ),
        ("\"LogPixels\"=", log_pixels.as_str()),
    ];
    ensure_keys_in_reg_section(
        &mut updated,
        "[Control Panel\\\\Desktop]",
        &desktop_required_keys,
    );
    ensure_keys_in_reg_section(
        &mut updated,
        "[Software\\\\Wine\\\\Mac Driver]",
        &[("\"RetinaMode\"=", "\"RetinaMode\"=\"y\"")],
    );
    for dpi_sec in [
        "[Software\\\\Fonts]",
        "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI]",
        "[System\\\\CurrentControlSet\\\\Hardware Profiles\\\\Current\\\\Software\\\\Fonts]",
    ] {
        ensure_keys_in_reg_section(
            &mut updated,
            dpi_sec,
            &[("\"LogPixels\"=", log_pixels.as_str())],
        );
    }
    ensure_keys_in_reg_section(
        &mut updated,
        "[Software\\\\Wine\\\\Fonts]",
        &[
            (
                "\"DisableEmbeddedBitmaps\"=",
                "\"DisableEmbeddedBitmaps\"=\"Y\"",
            ),
            (
                "\"AntialiasFakeBoldOrItalic\"=",
                "\"AntialiasFakeBoldOrItalic\"=\"Y\"",
            ),
            ("\"LogPixels\"=", log_pixels.as_str()),
        ],
    );

    let changed = updated != content;
    (updated, changed)
}

pub fn ensure_windows_nt_current_version_metadata_in_system_reg(system_reg: &Path) {
    let win_nt_marker = "# Exevery Windows NT CurrentVersion Metadata v1";
    let win_nt_body = concat!(
        "\"CurrentBuild\"=\"19045\"\n",
        "\"CurrentBuildNumber\"=\"19045\"\n",
        "\"ProductName\"=\"Windows 10 Pro\"\n",
        "\"EditionID\"=\"Professional\""
    );
    upsert_wine_reg_section(
        system_reg,
        "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion] 1760000000",
        win_nt_marker,
        win_nt_body,
    );
}

pub fn build_cjk_font_substitutes_fonts_and_fontlink_body(host_script: &str) -> String {
    let primary_ui_font = primary_ui_font_for_script(host_script);
    let chain = host_ordered_fontlink_chain(host_script);
    format!(
        concat!(
            "\"MS Shell Dlg\"=\"{ui}\"\n",
            "\"MS Shell Dlg 2\"=\"{ui}\"\n",
            "\"Tahoma\"=\"{ui}\"\n",
            "\"Segoe UI\"=\"{ui}\"\n",
            "\"Microsoft Sans Serif\"=\"{ui}\"\n",
            "\"MS Sans Serif\"=\"{ui}\"\n",
            "\"Arial\"=\"{ui}\"\n",
            "\"System\"=\"{ui}\"\n",
            "\"Fixedsys\"=\"GulimChe\"\n",
            "\"Gulim,129\"=\"Gulim\"\n",
            "\"GulimChe,129\"=\"GulimChe\"\n",
            "\"Dotum,129\"=\"Dotum\"\n",
            "\"DotumChe,129\"=\"DotumChe\"\n",
            "\"Batang,129\"=\"Batang\"\n",
            "\"Malgun Gothic,129\"=\"Malgun Gothic\"\n",
            "\"굴림,129\"=\"굴림\"\n",
            "\"굴림체,129\"=\"굴림체\"\n",
            "\"돋움,129\"=\"돋움\"\n",
            "\"돋움체,129\"=\"돋움체\"\n",
            "\"바탕,129\"=\"바탕\"\n",
            "\"맑은 고딕,129\"=\"맑은 고딕\"\n",
            "\"Gulim\"=\"Gulim\"\n",
            "\"GulimChe\"=\"GulimChe\"\n",
            "\"Dotum\"=\"Dotum\"\n",
            "\"DotumChe\"=\"DotumChe\"\n",
            "\"Batang\"=\"Batang\"\n",
            "\"BatangChe\"=\"Batang\"\n",
            "\"Gungsuh\"=\"Batang\"\n",
            "\"GungsuhChe\"=\"Batang\"\n",
            "\"Malgun Gothic\"=\"Malgun Gothic\"\n",
            "\"굴림\"=\"굴림\"\n",
            "\"굴림체\"=\"굴림체\"\n",
            "\"돋움\"=\"돋움\"\n",
            "\"돋움체\"=\"돋움체\"\n",
            "\"바탕\"=\"바탕\"\n",
            "\"바탕체\"=\"바탕\"\n",
            "\"궁서\"=\"바탕\"\n",
            "\"궁서체\"=\"바탕\"\n",
            "\"맑은 고딕\"=\"맑은 고딕\"\n",
            "\"@Gulim\"=\"Gulim\"\n",
            "\"@GulimChe\"=\"GulimChe\"\n",
            "\"@Dotum\"=\"Dotum\"\n",
            "\"@DotumChe\"=\"DotumChe\"\n",
            "\"@Batang\"=\"Batang\"\n",
            "\"@Malgun Gothic\"=\"Malgun Gothic\"\n",
            "\"@굴림\"=\"굴림\"\n",
            "\"@굴림체\"=\"굴림체\"\n",
            "\"@돋움\"=\"돋움\"\n",
            "\"@돋움체\"=\"돋움체\"\n",
            "\"@바탕\"=\"바탕\"\n",
            "\"@바탕체\"=\"바탕\"\n",
            "\"@맑은 고딕\"=\"맑은 고딕\"\n",
            "\"MS Gothic\"=\"MS Gothic\"\n",
            "\"MS PGothic\"=\"MS PGothic\"\n",
            "\"MS UI Gothic\"=\"MS UI Gothic\"\n",
            "\"MS Mincho\"=\"MS PGothic\"\n",
            "\"MS PMincho\"=\"MS PGothic\"\n",
            "\"Meiryo\"=\"Meiryo\"\n",
            "\"Meiryo UI\"=\"Meiryo\"\n",
            "\"Yu Gothic\"=\"Yu Gothic\"\n",
            "\"Yu Gothic UI\"=\"Yu Gothic\"\n",
            "\"ＭＳ ゴシック\"=\"MS Gothic\"\n",
            "\"ＭＳ Ｐゴシック\"=\"MS PGothic\"\n",
            "\"ＭＳ 明朝\"=\"MS PGothic\"\n",
            "\"ＭＳ Ｐ明朝\"=\"MS PGothic\"\n",
            "\"メイリオ\"=\"Meiryo\"\n",
            "\"游ゴシック\"=\"Yu Gothic\"\n",
            "\"@MS Gothic\"=\"MS Gothic\"\n",
            "\"@MS PGothic\"=\"MS PGothic\"\n",
            "\"@MS UI Gothic\"=\"MS UI Gothic\"\n",
            "\"@MS Mincho\"=\"MS PGothic\"\n",
            "\"@MS PMincho\"=\"MS PGothic\"\n",
            "\"@Meiryo\"=\"Meiryo\"\n",
            "\"@Yu Gothic\"=\"Yu Gothic\"\n",
            "\"@ＭＳ ゴシック\"=\"MS Gothic\"\n",
            "\"@ＭＳ Ｐゴシック\"=\"MS PGothic\"\n",
            "\"@ＭＳ 明朝\"=\"MS PGothic\"\n",
            "\"@ＭＳ Ｐ明朝\"=\"MS PGothic\"\n",
            "\"@メイリオ\"=\"Meiryo\"\n",
            "\"@游ゴシック\"=\"Yu Gothic\"\n",
            "\"Microsoft YaHei\"=\"Microsoft YaHei\"\n",
            "\"Microsoft YaHei UI\"=\"Microsoft YaHei\"\n",
            "\"微软雅黑\"=\"Microsoft YaHei\"\n",
            "\"@Microsoft YaHei\"=\"Microsoft YaHei\"\n",
            "\"@微软雅黑\"=\"Microsoft YaHei\"\n",
            "\"SimSun\"=\"SimSun\"\n",
            "\"NSimSun\"=\"NSimSun\"\n",
            "\"SimHei\"=\"SimHei\"\n",
            "\"宋体\"=\"SimSun\"\n",
            "\"新宋体\"=\"NSimSun\"\n",
            "\"黑体\"=\"SimHei\"\n",
            "\"@SimSun\"=\"SimSun\"\n",
            "\"@NSimSun\"=\"NSimSun\"\n",
            "\"@SimHei\"=\"SimHei\"\n",
            "\"@宋体\"=\"SimSun\"\n",
            "\"@新宋体\"=\"NSimSun\"\n",
            "\"@黑体\"=\"SimHei\"\n",
            "\"Microsoft JhengHei\"=\"Microsoft JhengHei\"\n",
            "\"Microsoft JhengHei UI\"=\"Microsoft JhengHei\"\n",
            "\"微軟正黑體\"=\"Microsoft JhengHei\"\n",
            "\"@Microsoft JhengHei\"=\"Microsoft JhengHei\"\n",
            "\"@微軟正黑體\"=\"Microsoft JhengHei\"\n",
            "\"MingLiU\"=\"MingLiU\"\n",
            "\"PMingLiU\"=\"PMingLiU\"\n",
            "\"細明體\"=\"MingLiU\"\n",
            "\"新細明體\"=\"PMingLiU\"\n",
            "\"@MingLiU\"=\"MingLiU\"\n",
            "\"@PMingLiU\"=\"PMingLiU\"\n",
            "\"@細明體\"=\"MingLiU\"\n",
            "\"@新細明體\"=\"PMingLiU\"\n\n",
            "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\Fonts] 1700000000\n",
            "\"Malgun Gothic (TrueType)\"=\"malgun.ttf\"\n",
            "\"Malgun Gothic Bold (TrueType)\"=\"malgunbd.ttf\"\n",
            "\"맑은 고딕 (TrueType)\"=\"malgun.ttf\"\n",
            "\"Gulim (TrueType)\"=\"gulim.ttf\"\n",
            "\"굴림 (TrueType)\"=\"gulim.ttf\"\n",
            "\"GulimChe (TrueType)\"=\"gulimche.ttf\"\n",
            "\"굴림체 (TrueType)\"=\"gulimche.ttf\"\n",
            "\"Dotum (TrueType)\"=\"dotum.ttf\"\n",
            "\"돋움 (TrueType)\"=\"dotum.ttf\"\n",
            "\"DotumChe (TrueType)\"=\"dotumche.ttf\"\n",
            "\"돋움체 (TrueType)\"=\"dotumche.ttf\"\n",
            "\"Batang (TrueType)\"=\"batang.ttf\"\n",
            "\"바탕 (TrueType)\"=\"batang.ttf\"\n",
            "\"BatangChe (TrueType)\"=\"batang.ttf\"\n",
            "\"바탕체 (TrueType)\"=\"batang.ttf\"\n",
            "\"Meiryo (TrueType)\"=\"meiryo.ttf\"\n",
            "\"Meiryo Bold (TrueType)\"=\"meiryob.ttf\"\n",
            "\"メイリオ (TrueType)\"=\"meiryo.ttf\"\n",
            "\"MS Gothic (TrueType)\"=\"msgothic.ttf\"\n",
            "\"ＭＳ ゴシック (TrueType)\"=\"msgothic.ttf\"\n",
            "\"MS PGothic (TrueType)\"=\"mspgothic.ttf\"\n",
            "\"ＭＳ Ｐゴシック (TrueType)\"=\"mspgothic.ttf\"\n",
            "\"MS UI Gothic (TrueType)\"=\"msuigothic.ttf\"\n",
            "\"Yu Gothic (TrueType)\"=\"yugothic.ttf\"\n",
            "\"Yu Gothic Bold (TrueType)\"=\"yugothb.ttf\"\n",
            "\"游ゴシック (TrueType)\"=\"yugothic.ttf\"\n",
            "\"Microsoft YaHei (TrueType)\"=\"msyh.ttf\"\n",
            "\"Microsoft YaHei Bold (TrueType)\"=\"msyhbd.ttf\"\n",
            "\"微软雅黑 (TrueType)\"=\"msyh.ttf\"\n",
            "\"SimSun (TrueType)\"=\"simsun.ttf\"\n",
            "\"宋体 (TrueType)\"=\"simsun.ttf\"\n",
            "\"NSimSun (TrueType)\"=\"nsimsun.ttf\"\n",
            "\"新宋体 (TrueType)\"=\"nsimsun.ttf\"\n",
            "\"SimHei (TrueType)\"=\"simhei.ttf\"\n",
            "\"黑体 (TrueType)\"=\"simhei.ttf\"\n",
            "\"Microsoft JhengHei (TrueType)\"=\"msjh.ttf\"\n",
            "\"Microsoft JhengHei Bold (TrueType)\"=\"msjhbd.ttf\"\n",
            "\"微軟正黑體 (TrueType)\"=\"msjh.ttf\"\n",
            "\"MingLiU (TrueType)\"=\"mingliu.ttf\"\n",
            "\"細明體 (TrueType)\"=\"mingliu.ttf\"\n",
            "\"PMingLiU (TrueType)\"=\"pmingliu.ttf\"\n",
            "\"新細明體 (TrueType)\"=\"pmingliu.ttf\"\n",
            "\"Tahoma (TrueType)\"=\"tahoma.ttf\"\n",
            "\"Tahoma Bold (TrueType)\"=\"tahomabd.ttf\"\n",
            "\"Microsoft Sans Serif (TrueType)\"=\"micross.ttf\"\n",
            "\"Segoe UI (TrueType)\"=\"segoeui.ttf\"\n",
            "\"Segoe UI Bold (TrueType)\"=\"segoeuib.ttf\"\n",
            "\"Apple SD Gothic Neo (TrueType)\"=\"AppleSDGothicNeo.ttc\"\n\n",
            "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontLink\\\\SystemLink] 1700000000\n",
            "\"Tahoma\"=str(7):\"{chain}\"\n",
            "\"MS Shell Dlg\"=str(7):\"{chain}\"\n",
            "\"MS Shell Dlg 2\"=str(7):\"{chain}\"\n",
            "\"Microsoft Sans Serif\"=str(7):\"{chain}\"\n",
            "\"MS Sans Serif\"=str(7):\"{chain}\"\n",
            "\"Lucida Grande\"=str(7):\"{chain}\"\n",
            "\"Lucida Sans Unicode\"=str(7):\"{chain}\"\n",
            "\"Arial\"=str(7):\"{chain}\"\n",
            "\"Segoe UI\"=str(7):\"{chain}\"\n",
            "\"System\"=str(7):\"{chain}\"\n",
            "\"Verdana\"=str(7):\"{chain}\"\n",
            "\"Trebuchet MS\"=str(7):\"{chain}\"\n",
            "\"Fixedsys\"=str(7):\"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0{chain}\"\n",
            "\"Consolas\"=str(7):\"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0{chain}\"\n",
            "\"Courier New\"=str(7):\"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0{chain}\"\n",
            "\"MS Gothic\"=str(7):\"msgothic.ttf,MS Gothic\\0meiryo.ttf,Meiryo\\0{chain}\"\n",
            "\"MS PGothic\"=str(7):\"mspgothic.ttf,MS PGothic\\0meiryo.ttf,Meiryo\\0{chain}\"\n",
            "\"MS UI Gothic\"=str(7):\"msuigothic.ttf,MS UI Gothic\\0meiryo.ttf,Meiryo\\0{chain}\"\n",
            "\"MS Mincho\"=str(7):\"mspgothic.ttf,MS PGothic\\0meiryo.ttf,Meiryo\\0{chain}\"\n",
            "\"MS PMincho\"=str(7):\"mspgothic.ttf,MS PGothic\\0meiryo.ttf,Meiryo\\0{chain}\"\n",
            "\"Meiryo\"=str(7):\"meiryo.ttf,Meiryo\\0msgothic.ttf,MS Gothic\\0{chain}\"\n",
            "\"Yu Gothic\"=str(7):\"yugothic.ttf,Yu Gothic\\0meiryo.ttf,Meiryo\\0{chain}\"\n",
            "\"Microsoft YaHei\"=str(7):\"msyh.ttf,Microsoft YaHei\\0simsun.ttf,SimSun\\0{chain}\"\n",
            "\"SimSun\"=str(7):\"simsun.ttf,SimSun\\0msyh.ttf,Microsoft YaHei\\0{chain}\"\n",
            "\"NSimSun\"=str(7):\"nsimsun.ttf,NSimSun\\0msyh.ttf,Microsoft YaHei\\0{chain}\"\n",
            "\"SimHei\"=str(7):\"simhei.ttf,SimHei\\0msyh.ttf,Microsoft YaHei\\0{chain}\"\n",
            "\"Microsoft JhengHei\"=str(7):\"msjh.ttf,Microsoft JhengHei\\0pmingliu.ttf,PMingLiU\\0{chain}\"\n",
            "\"MingLiU\"=str(7):\"mingliu.ttf,MingLiU\\0msjh.ttf,Microsoft JhengHei\\0{chain}\"\n",
            "\"PMingLiU\"=str(7):\"pmingliu.ttf,PMingLiU\\0msjh.ttf,Microsoft JhengHei\\0{chain}\"\n",
            "\"Gulim\"=str(7):\"gulim.ttf,Gulim\\0malgun.ttf,Malgun Gothic\\0{chain}\"\n",
            "\"GulimChe\"=str(7):\"gulimche.ttf,GulimChe\\0gulim.ttf,Gulim\\0{chain}\"\n",
            "\"Dotum\"=str(7):\"dotum.ttf,Dotum\\0malgun.ttf,Malgun Gothic\\0{chain}\"\n",
            "\"DotumChe\"=str(7):\"dotumche.ttf,DotumChe\\0dotum.ttf,Dotum\\0{chain}\"\n",
            "\"Batang\"=str(7):\"batang.ttf,Batang\\0malgun.ttf,Malgun Gothic\\0{chain}\"\n",
            "\"Malgun Gothic\"=str(7):\"malgun.ttf,Malgun Gothic\\0gulim.ttf,Gulim\\0{chain}\""
        ),
        ui = primary_ui_font,
        chain = chain
    )
}

pub fn ensure_cleartype_font_smoothing_in_prefix_regs(prefix_dir: &Path) {
    let _ = fs::create_dir_all(prefix_dir);
    let user_reg = prefix_dir.join("user.reg");
    let system_reg = prefix_dir.join("system.reg");
    let userdef_reg = prefix_dir.join("userdef.reg");
    let host_script = detect_host_cjk_script();
    let primary_ui_font = primary_ui_font_for_script(host_script);

    let user_cleartype_marker = "# Exevery CJK ClearType FontSmoothing v6";
    let user_cleartype_body = format!(
        concat!(
            "\"FontSmoothing\"=\"2\"\n",
            "\"FontSmoothingType\"=dword:00000002\n",
            "\"FontSmoothingGamma\"=dword:00000578\n",
            "\"FontSmoothingOrientation\"=dword:00000001\n",
            "\"LogPixels\"=dword:000000c0\n\n",
            "[Software\\\\Wine\\\\Mac Driver] 1760000000\n",
            "\"RetinaMode\"=\"y\"\n\n",
            "[Software\\\\Fonts] 1760000000\n",
            "\"LogPixels\"=dword:000000c0\n\n",
            "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI] 1760000000\n",
            "\"LogPixels\"=dword:000000c0\n\n",
            "[System\\\\CurrentControlSet\\\\Hardware Profiles\\\\Current\\\\Software\\\\Fonts] 1760000000\n",
            "\"LogPixels\"=dword:000000c0\n\n",
            "[Software\\\\Wine\\\\Fonts] 1760000000\n",
            "\"DisableEmbeddedBitmaps\"=\"Y\"\n",
            "\"AntialiasFakeBoldOrItalic\"=\"Y\"\n",
            "\"LogPixels\"=dword:000000c0\n\n",
            "[Software\\\\Wine\\\\Fonts\\\\Replacements] 1760000000\n",
            "\"Arial\"=\"{ui}\"\n",
            "\"Fixedsys\"=\"GulimChe\"\n",
            "\"Microsoft Sans Serif\"=\"{ui}\"\n",
            "\"MS Sans Serif\"=\"{ui}\"\n",
            "\"MS Shell Dlg\"=\"{ui}\"\n",
            "\"MS Shell Dlg 2\"=\"{ui}\"\n",
            "\"Segoe UI\"=\"{ui}\"\n",
            "\"System\"=\"{ui}\"\n",
            "\"Tahoma\"=\"{ui}\""
        ),
        ui = primary_ui_font
    );
    upsert_wine_reg_section(
        &user_reg,
        "[Control Panel\\\\Desktop] 1760000000",
        user_cleartype_marker,
        &user_cleartype_body,
    );
    upsert_wine_reg_section(
        &userdef_reg,
        "[Control Panel\\\\Desktop] 1760000000",
        user_cleartype_marker,
        &user_cleartype_body,
    );

    let sys_cleartype_marker = "# Exevery CJK ClearType FontSmoothing v6";
    let sys_cleartype_body = concat!(
        "\"FontSmoothing\"=\"2\"\n",
        "\"FontSmoothingType\"=dword:00000002\n",
        "\"FontSmoothingGamma\"=dword:00000578\n",
        "\"FontSmoothingOrientation\"=dword:00000001\n",
        "\"LogPixels\"=dword:000000c0\n\n",
        "[Software\\\\Wine\\\\Mac Driver] 1760000000\n",
        "\"RetinaMode\"=\"y\"\n\n",
        "[Software\\\\Fonts] 1760000000\n",
        "\"LogPixels\"=dword:000000c0\n\n",
        "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI] 1760000000\n",
        "\"LogPixels\"=dword:000000c0\n\n",
        "[System\\\\CurrentControlSet\\\\Hardware Profiles\\\\Current\\\\Software\\\\Fonts] 1760000000\n",
        "\"LogPixels\"=dword:000000c0"
    );
    upsert_wine_reg_section(
        &system_reg,
        "[Control Panel\\\\Desktop] 1760000000",
        sys_cleartype_marker,
        sys_cleartype_body,
    );

    let cjk_sys_body = build_cjk_font_substitutes_fonts_and_fontlink_body(host_script);
    reconcile_cjk_font_registry(&system_reg, &cjk_sys_body);

    ensure_windows_nt_current_version_metadata_in_system_reg(&system_reg);

    for reg_file in [&user_reg, &system_reg, &userdef_reg] {
        if reg_file.is_file() {
            if let Ok(raw) = fs::read_to_string(reg_file) {
                let (patched, changed) = replace_font_smoothing_in_reg_content_at_dpi(
                    &raw,
                    super::config::windows_dpi_for_prefix(prefix_dir),
                );
                if changed {
                    let _ = fs::write(reg_file, patched);
                }
            }
        }
    }

    let compat_reg = prefix_dir.join(".exevery-runtime-links/host-metal-compat.reg");
    if compat_reg.is_file() {
        if let Ok(raw_compat) = fs::read_to_string(&compat_reg) {
            let patched_compat = raw_compat
                .replace("\"RetinaMode\"=\"N\"", "\"RetinaMode\"=\"y\"")
                .replace("\"RetinaMode\"=\"n\"", "\"RetinaMode\"=\"y\"")
                .replace(
                    "\"LogPixels\"=dword:00000060",
                    "\"LogPixels\"=dword:000000c0",
                );
            if patched_compat != raw_compat {
                let _ = fs::write(&compat_reg, patched_compat);
            }
        }
    }
}

/// Points the UI fonts that other writers map to Malgun Gothic at this host's
/// UI font, dropping any mapping of a font to itself.
pub(super) fn retarget_ui_font_lines(reg: &str, host_script: &str) -> String {
    if host_script == "ko" {
        return reg.to_string();
    }
    let ui = primary_ui_font_for_script(host_script);
    let mut out = reg.to_string();
    for name in [
        "MS Shell Dlg",
        "MS Shell Dlg 2",
        "Tahoma",
        "Segoe UI",
        "Microsoft Sans Serif",
        "MS Sans Serif",
        "Arial",
        "System",
    ] {
        let replacement = if name == ui {
            String::new()
        } else {
            format!("\"{name}\"=\"{ui}\"\n")
        };
        out = out.replace(&format!("\"{name}\"=\"Malgun Gothic\"\n"), &replacement);
    }
    if host_script == "neutral" {
        out = out.replace(
            "\"Fixedsys\"=\"GulimChe\"\n",
            "\"Fixedsys\"=\"Courier New\"\n",
        );
    }
    out
}

pub(super) fn retarget_prefix_ui_fonts(prefix_dir: &Path) {
    let host_script = detect_host_cjk_script();
    for hive in ["system.reg", "user.reg", "userdef.reg"] {
        let path = prefix_dir.join(hive);
        if let Ok(reg) = fs::read_to_string(&path) {
            let retargeted = retarget_ui_font_lines(&reg, host_script);
            if retargeted != reg {
                let _ = fs::write(&path, retargeted);
            }
        }
    }
}

/// Per-app font choice: `<instance>/font-override.txt` holds the path of a host font file.
pub const FONT_OVERRIDE_FILE_NAME: &str = "font-override.txt";
pub(super) const FONT_OVERRIDE_STAMP_NAME: &str = ".exevery-font-override";
pub(super) const FONT_OVERRIDE_EXTRA_PREFIX: &str = "exevery-override-";

/// The faces a chosen font stands in for: (file, English family, localized family, PostScript
/// name, fixed pitch, bold). Windows defaults for each script plus the Latin faces Wine falls
/// back to. Files with the extra prefix exist only while a font is chosen.
pub(super) const FONT_OVERRIDE_FACES: &[(&str, &str, &str, &str, bool, bool)] = &[
    (
        "gulimche.ttf",
        "GulimChe",
        "굴림체",
        "GulimChe",
        true,
        false,
    ),
    ("gulim.ttf", "Gulim", "굴림", "Gulim", false, false),
    (
        "dotumche.ttf",
        "DotumChe",
        "돋움체",
        "DotumChe",
        true,
        false,
    ),
    ("dotum.ttf", "Dotum", "돋움", "Dotum", false, false),
    ("batang.ttf", "Batang", "바탕", "Batang", false, false),
    (
        "malgun.ttf",
        "Malgun Gothic",
        "맑은 고딕",
        "MalgunGothic",
        false,
        false,
    ),
    (
        "malgunbd.ttf",
        "Malgun Gothic",
        "맑은 고딕",
        "MalgunGothicBold",
        false,
        true,
    ),
    (
        "msgothic.ttf",
        "MS Gothic",
        "MS Gothic",
        "MSGothic",
        true,
        false,
    ),
    (
        "mspgothic.ttf",
        "MS PGothic",
        "MS PGothic",
        "MSPGothic",
        false,
        false,
    ),
    (
        "msuigothic.ttf",
        "MS UI Gothic",
        "MS UI Gothic",
        "MSUIGothic",
        false,
        false,
    ),
    ("meiryo.ttf", "Meiryo", "Meiryo", "Meiryo", false, false),
    ("meiryob.ttf", "Meiryo", "Meiryo", "MeiryoBold", false, true),
    ("nsimsun.ttf", "NSimSun", "NSimSun", "NSimSun", true, false),
    ("simsun.ttf", "SimSun", "SimSun", "SimSun", false, false),
    ("simhei.ttf", "SimHei", "SimHei", "SimHei", false, false),
    (
        "msyh.ttf",
        "Microsoft YaHei",
        "Microsoft YaHei",
        "MicrosoftYaHei",
        false,
        false,
    ),
    (
        "msyhbd.ttf",
        "Microsoft YaHei",
        "Microsoft YaHei",
        "MicrosoftYaHeiBold",
        false,
        true,
    ),
    ("mingliu.ttf", "MingLiU", "MingLiU", "MingLiU", true, false),
    (
        "pmingliu.ttf",
        "PMingLiU",
        "PMingLiU",
        "PMingLiU",
        false,
        false,
    ),
    (
        "msjh.ttf",
        "Microsoft JhengHei",
        "Microsoft JhengHei",
        "MicrosoftJhengHei",
        false,
        false,
    ),
    (
        "msjhbd.ttf",
        "Microsoft JhengHei",
        "Microsoft JhengHei",
        "MicrosoftJhengHeiBold",
        false,
        true,
    ),
    ("tahoma.ttf", "Tahoma", "Tahoma", "Tahoma", false, false),
    (
        "tahomabd.ttf",
        "Tahoma",
        "Tahoma",
        "TahomaBold",
        false,
        true,
    ),
    (
        "segoeui.ttf",
        "Segoe UI",
        "Segoe UI",
        "SegoeUI",
        false,
        false,
    ),
    (
        "segoeuib.ttf",
        "Segoe UI",
        "Segoe UI",
        "SegoeUIBold",
        false,
        true,
    ),
    (
        "micross.ttf",
        "Microsoft Sans Serif",
        "Microsoft Sans Serif",
        "MicrosoftSansSerif",
        false,
        false,
    ),
    (
        "exevery-override-cour.ttf",
        "Courier New",
        "Courier New",
        "CourierNewPSMT",
        true,
        false,
    ),
    (
        "exevery-override-courbd.ttf",
        "Courier New",
        "Courier New",
        "CourierNewPS-BoldMT",
        true,
        true,
    ),
    (
        "exevery-override-arial.ttf",
        "Arial",
        "Arial",
        "ArialMT",
        false,
        false,
    ),
    (
        "exevery-override-arialbd.ttf",
        "Arial",
        "Arial",
        "Arial-BoldMT",
        false,
        true,
    ),
];

/// Wine's tmMaxCharWidth comes from the font's bounding box, and an overhanging mark there
/// widens the pitch of programs that advance by it.
pub(super) fn clamp_sfnt_head_xmin(font: &mut [u8]) {
    let Some(count) = font
        .get(4..6)
        .map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
    else {
        return;
    };
    for i in 0..count {
        let rec = 12 + i * 16;
        if font.get(rec..rec + 4) == Some(b"head") {
            let off = font
                .get(rec + 8..rec + 12)
                .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
                .unwrap_or(usize::MAX);
            if let Some(field) = off.checked_add(36).and_then(|o| font.get_mut(o..o + 2)) {
                if i16::from_be_bytes([field[0], field[1]]) < 0 {
                    field.copy_from_slice(&0i16.to_be_bytes());
                }
            }
            return;
        }
    }
}

pub(super) fn restore_default_fonts(fonts_dir: &Path, prefix_dir: &Path) {
    let cache_dir = infer_data_dir_from_prefix(prefix_dir).map(|d| d.join(CJK_FONTS_CACHE));
    for (file, ..) in FONT_OVERRIDE_FACES {
        let dst = fonts_dir.join(file);
        if file.starts_with(FONT_OVERRIDE_EXTRA_PREFIX) {
            let _ = fs::remove_file(&dst);
        } else if let Some(src) = cache_dir
            .as_ref()
            .map(|d| d.join(file))
            .filter(|p| p.is_file())
        {
            let _ = fs::remove_file(&dst);
            let _ = clone_or_copy_file(&src, &dst);
        }
    }
}

/// Applies the app's chosen font, or puts the defaults back once the choice is cleared.
/// A font that cannot be used leaves the current fonts in place and says so.
pub fn apply_user_font_override(prefix_dir: &Path) {
    let fonts_dir = prefix_dir.join("drive_c/windows/Fonts");
    let stamp_path = fonts_dir.join(FONT_OVERRIDE_STAMP_NAME);
    let chosen = prefix_dir
        .parent()
        .and_then(|inst| fs::read_to_string(inst.join(FONT_OVERRIDE_FILE_NAME)).ok())
        .map(|raw| raw.trim().to_string())
        .filter(|raw| !raw.is_empty());
    let Some(chosen) = chosen else {
        if stamp_path.is_file() {
            restore_default_fonts(&fonts_dir, prefix_dir);
            let _ = fs::remove_file(&stamp_path);
        }
        return;
    };
    let result = (|| -> Result<()> {
        let meta = fs::metadata(&chosen)?;
        let mtime = meta
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        // Provisioning can replace the faces, so the stamp also records what was written.
        let written = |dir: &Path| {
            fs::metadata(dir.join("gulimche.ttf"))
                .map(|m| m.len())
                .unwrap_or(0)
        };
        let identity = format!("{chosen}|{}|{mtime}", meta.len());
        if fs::read_to_string(&stamp_path)
            .ok()
            .is_some_and(|stamp| stamp == format!("{identity}|{}", written(&fonts_dir)))
        {
            return Ok(());
        }
        let source = fs::read(&chosen)?;
        fs::create_dir_all(&fonts_dir)?;
        for (file, en, localized, ps, fixed, bold) in FONT_OVERRIDE_FACES {
            let mut face = synthesize_sfnt_font(&source, 0, en, localized, ps, *fixed, *bold)?;
            clamp_sfnt_head_xmin(&mut face);
            fs::write(fonts_dir.join(file), face)?;
        }
        fs::write(&stamp_path, format!("{identity}|{}", written(&fonts_dir)))?;
        Ok(())
    })();
    if let Err(err) = result {
        eprintln!("EXEVERY_FONT_OVERRIDE_FAILED path={chosen} error={err}");
    }
}

pub fn apply_windows_locale_and_cjk_fonts_to_prefix(
    prefix_dir: &Path,
    config: &ContainerConfig,
    runtime_dir: Option<&Path>,
    extra_target_executables: &[String],
    compat_reg_path: &Path,
) -> &'static WindowsLocaleSpec {
    let spec = resolve_container_windows_locale(prefix_dir, config, extra_target_executables);

    if let Ok(mut compat_reg) = fs::read_to_string(compat_reg_path) {
        if !compat_reg
            .contains("[HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Control\\Nls\\CodePage]")
        {
            compat_reg.push_str(
                "[HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Control\\Nls\\CodePage]\r\n",
            );
            compat_reg.push_str(&format!("\"ACP\"=\"{}\"\r\n", spec.acp));
            compat_reg.push_str(&format!("\"OEMCP\"=\"{}\"\r\n", spec.oemcp));
            compat_reg.push_str(&format!("\"MACCP\"=\"{}\"\r\n\r\n", spec.maccp));
            compat_reg.push_str(
                "[HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Control\\Nls\\Language]\r\n",
            );
            compat_reg.push_str(&format!("\"InstallLanguage\"=\"{}\"\r\n", spec.lang_hex4));
            compat_reg.push_str(&format!("\"Default\"=\"{}\"\r\n\r\n", spec.lang_hex4));
            compat_reg.push_str("[HKEY_CURRENT_USER\\Control Panel\\International]\r\n");
            compat_reg.push_str(&format!("\"Locale\"=\"{}\"\r\n", spec.locale_dword8));
            compat_reg.push_str(&format!("\"LocaleName\"=\"{}\"\r\n", spec.locale_name));
            compat_reg.push_str(&format!("\"sCountry\"=\"{}\"\r\n", spec.s_country));
            compat_reg.push_str(&format!("\"sLanguage\"=\"{}\"\r\n\r\n", spec.s_language));
            let _ = fs::write(compat_reg_path, compat_reg);
        }
    }

    let system_reg = prefix_dir.join("system.reg");
    let nls_marker = format!(
        "# Exevery WindowsLocaleSpec {} Nls CodePage (ACP={})",
        spec.locale_name, spec.acp
    );
    let nls_body = format!(
        "\"ACP\"=\"{}\"\n\"OEMCP\"=\"{}\"\n\"MACCP\"=\"{}\"",
        spec.acp, spec.oemcp, spec.maccp
    );
    upsert_wine_reg_section(
        &system_reg,
        "[System\\\\CurrentControlSet\\\\Control\\\\Nls\\\\CodePage] 1700000000",
        &nls_marker,
        &nls_body,
    );

    let cjk_sys_body = build_cjk_font_substitutes_fonts_and_fontlink_body(detect_host_cjk_script());
    reconcile_cjk_font_registry(&system_reg, &cjk_sys_body);

    let user_reg = prefix_dir.join("user.reg");
    let intl_marker = format!(
        "# Exevery WindowsLocaleSpec {} Control Panel International (Locale={})",
        spec.locale_name, spec.locale_dword8
    );
    let intl_body = format!(
        "\"Locale\"=\"{}\"\n\"LocaleName\"=\"{}\"\n\"sCountry\"=\"{}\"\n\"sLanguage\"=\"{}\"",
        spec.locale_dword8, spec.locale_name, spec.s_country, spec.s_language
    );
    upsert_wine_reg_section(
        &user_reg,
        "[Control Panel\\\\International] 1700000000",
        &intl_marker,
        &intl_body,
    );

    let cleartype_marker = "# Exevery CJK ClearType FontSmoothing v4";
    let cleartype_body = concat!(
        "\"FontSmoothing\"=\"2\"\n",
        "\"FontSmoothingType\"=dword:00000002\n",
        "\"FontSmoothingGamma\"=dword:00000578\n",
        "\"FontSmoothingOrientation\"=dword:00000001\n\n",
        "[Software\\\\Wine\\\\Fonts] 1760000000\n",
        "\"DisableEmbeddedBitmaps\"=\"Y\"\n\n",
        "[Software\\\\Wine\\\\Fonts\\\\Replacements] 1760000000\n",
        "\"Arial\"=\"Malgun Gothic\"\n",
        "\"Fixedsys\"=\"GulimChe\"\n",
        "\"Microsoft Sans Serif\"=\"Malgun Gothic\"\n",
        "\"MS Sans Serif\"=\"Malgun Gothic\"\n",
        "\"MS Shell Dlg\"=\"Malgun Gothic\"\n",
        "\"MS Shell Dlg 2\"=\"Malgun Gothic\"\n",
        "\"Segoe UI\"=\"Malgun Gothic\"\n",
        "\"System\"=\"Malgun Gothic\"\n",
        "\"Tahoma\"=\"Malgun Gothic\""
    );
    upsert_wine_reg_section(
        &user_reg,
        "[Control Panel\\\\Desktop] 1700000000",
        cleartype_marker,
        cleartype_body,
    );
    ensure_cleartype_font_smoothing_in_prefix_regs(prefix_dir);

    provision_cjk_fonts(prefix_dir);
    let fonts_dir = prefix_dir.join("drive_c/windows/Fonts");
    let _ = fs::create_dir_all(&fonts_dir);
    let mut font_search_dirs = Vec::new();
    if let Some(rt) = runtime_dir {
        font_search_dirs.push(rt.join("wine/share/wine/fonts"));
    }
    if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
        if let Some(data_dir) = inst_dir.parent().and_then(Path::parent) {
            if let Some(ready_rt) = crate::runtime::resolve_ready_host_metal_runtime_dir(data_dir) {
                font_search_dirs.push(ready_rt.join("wine/share/wine/fonts"));
            }
        }
    }
    // Fonts come only from the runtime selected for the prefix.
    for fdir in font_search_dirs {
        if fdir.is_dir() {
            for fname in ["NanumGothic-Regular.ttf", "NanumGothic-Bold.ttf"] {
                let src = fdir.join(fname);
                let dst = fonts_dir.join(fname);
                if src.is_file() && !dst.is_file() {
                    let _ = fs::copy(&src, &dst);
                }
            }
            let reg_ttf = fdir.join("NanumGothic-Regular.ttf");
            let plain_ttf = fonts_dir.join("NanumGothic.ttf");
            if reg_ttf.is_file() && !plain_ttf.is_file() {
                let _ = fs::copy(&reg_ttf, &plain_ttf);
            }
        }
    }
    if let Some(script_path) = find_repo_cjk_font_fix_script(prefix_dir) {
        // The script takes seconds, so it runs again only when what it depends on
        // changed: the script itself, the Mac's language, the runtime, or a font
        // it installs gone from the prefix. The registry values it sets are also
        // kept by `ensure_cleartype_font_smoothing_in_prefix_regs` above and by
        // the runner on every launch.
        let stamp_path = prefix_dir.join(".exevery-cjk-font-fix.stamp");
        let stamp = cjk_font_fix_stamp(&script_path, runtime_dir);
        let fonts_in_place =
            cjk_font_files_for(detect_host_cjk_script()).all(|f| fonts_dir.join(f).is_file());
        let up_to_date = fonts_in_place
            && stamp.is_some()
            && fs::read_to_string(&stamp_path).ok().as_deref() == stamp.as_deref();
        let mut cmd = std::process::Command::new("/bin/sh");
        cmd.arg(&script_path)
            .env("WINEPREFIX", prefix_dir)
            .env("EXEVERY_PREFIX_DIR", prefix_dir)
            // GUI apps usually have no LANG, and the script must not assume a
            // language.
            .env("EXEVERY_HOST_LANG", detect_host_cjk_script());
        if !crate::runtime::host_install_locations_visible() {
            let isolated_root = infer_data_dir_from_prefix(prefix_dir).unwrap_or_else(|| {
                let fallback = prefix_dir.join(".korean-fonts-v6-cache");
                #[cfg(unix)]
                {
                    let cache_parent = fallback.join("cache");
                    let _ = fs::create_dir_all(&cache_parent);
                    let link = cache_parent.join("korean-fonts-v6");
                    if fs::symlink_metadata(&link).is_err() {
                        let _ = std::os::unix::fs::symlink("..", &link);
                    }
                }
                fallback
            });
            cmd.env("HOME", &isolated_root).env(
                "EXEVERY_INSTANCE_DIR",
                isolated_root.join("instances/hermetic"),
            );
        }
        match runtime_dir {
            Some(rt) => {
                cmd.env("EXEVERY_METAL_RUNTIME_DIR", rt);
            }
            None => {
                cmd.env_remove("EXEVERY_METAL_RUNTIME_DIR");
            }
        }
        if !up_to_date
            && cmd.output().is_ok_and(|o| o.status.success())
            && let Some(stamp) = stamp
        {
            let _ = fs::write(&stamp_path, stamp);
        }
    }

    retarget_prefix_ui_fonts(prefix_dir);
    // Last: cjk-font-fix.sh above copies the default faces back.
    apply_user_font_override(prefix_dir);
    spec
}

/// What `cjk-font-fix.sh`'s result depends on, as one line: the script's
/// bytes, the Mac's CJK language and the runtime directory.
fn cjk_font_fix_stamp(script: &Path, runtime_dir: Option<&Path>) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = fs::read(script).ok()?;
    let digest = Sha256::digest(&bytes);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    Some(format!(
        "v2 script={hex} host={} runtime={}\n",
        detect_host_cjk_script(),
        runtime_dir
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    ))
}
