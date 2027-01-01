use super::*;

pub(super) fn lookup_locale_spec_from_codepage(cp: &str) -> Option<&'static WindowsLocaleSpec> {
    match cp.trim() {
        "949" | "cp949" | "CP949" => lookup_windows_locale_spec("ko-KR"),
        "932" | "cp932" | "CP932" | "sjis" | "shift-jis" | "shift_jis" => {
            lookup_windows_locale_spec("ja-JP")
        }
        "936" | "cp936" | "CP936" | "gbk" => lookup_windows_locale_spec("zh-CN"),
        "950" | "cp950" | "CP950" | "big5" => lookup_windows_locale_spec("zh-TW"),
        "1252" | "cp1252" | "CP1252" => lookup_windows_locale_spec("en-US"),
        "1251" | "cp1251" | "CP1251" => lookup_windows_locale_spec("ru-RU"),
        "1250" | "cp1250" | "CP1250" => lookup_windows_locale_spec("pl-PL"),
        _ => None,
    }
}

pub fn locale_code_from_windows_langid(lang_id: u16) -> Option<&'static str> {
    match lang_id {
        0x0412 => return Some("ko-KR"),
        0x0411 => return Some("ja-JP"),
        0x0804 | 0x1004 => return Some("zh-CN"),
        0x0404 | 0x0c04 | 0x1404 => return Some("zh-TW"),
        0x0419 => return Some("ru-RU"),
        0x0415 => return Some("pl-PL"),
        0x0401 => return Some("ar-SA"),
        0x040d => return Some("he-IL"),
        0x0409 => return Some("en-US"),
        _ => {}
    }
    let primary = lang_id & 0x03ff;
    match primary {
        0x12 => Some("ko-KR"),
        0x11 => Some("ja-JP"),
        0x04 => Some("zh-CN"),
        0x19 => Some("ru-RU"),
        0x15 => Some("pl-PL"),
        0x05 => Some("cs-CZ"),
        0x0e => Some("hu-HU"),
        0x1b => Some("sk-SK"),
        0x18 => Some("ro-RO"),
        0x02 => Some("bg-BG"),
        0x01 => Some("ar-SA"),
        0x0d => Some("he-IL"),
        0x09 | 0x07 | 0x0c | 0x0a | 0x10 => Some("en-US"),
        _ => None,
    }
}

/// More than two languages besides English.
pub(super) fn lang_ids_are_multilingual(lang_ids: &[u16]) -> bool {
    lang_ids
        .iter()
        .map(|id| id & 0x03ff)
        .filter(|&primary| primary != 0 && primary != 0x09)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        > 2
}

pub fn infer_locale_from_lang_ids(lang_ids: &[u16]) -> Option<&'static str> {
    // Neutral (0x0000, 0x0400, 0x0800) and English LANGIDs say nothing about a
    // program's language.
    let mut distinct_non_english_locales: Vec<&'static str> = Vec::new();
    let mut distinct_non_english_primaries: Vec<u16> = Vec::new();

    for &lid in lang_ids {
        if matches!(lid, 0x0000 | 0x0400 | 0x0800) {
            continue;
        }
        let primary = lid & 0x03ff;
        if primary == 0x0000 || primary == 0x0009 {
            continue;
        }
        if !distinct_non_english_primaries.contains(&primary) {
            distinct_non_english_primaries.push(primary);
        }
        if let Some(code) = locale_code_from_windows_langid(lid) {
            if code != "en-US" {
                if let Some(spec) = WINDOWS_LOCALE_TABLE.iter().find(|s| s.locale_name == code) {
                    if !distinct_non_english_locales.contains(&spec.locale_name) {
                        distinct_non_english_locales.push(spec.locale_name);
                    }
                }
            }
        }
    }

    // A program with more than two languages is multilingual: the caller falls
    // back to the Mac's own locale.
    if (1..=2).contains(&distinct_non_english_locales.len())
        && distinct_non_english_primaries.len() <= 2
    {
        Some(distinct_non_english_locales[0])
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsLocaleSpec {
    pub locale_name: &'static str,
    pub acp: &'static str,
    pub oemcp: &'static str,
    pub maccp: &'static str,
    pub lang_hex4: &'static str,
    pub locale_dword8: &'static str,
    pub s_country: &'static str,
    pub s_language: &'static str,
    pub posix_lang: &'static str,
    pub is_cjk: bool,
}

pub const WINDOWS_LOCALE_TABLE: &[WindowsLocaleSpec] = &[
    WindowsLocaleSpec {
        locale_name: "en-US",
        acp: "1252",
        oemcp: "437",
        maccp: "10000",
        lang_hex4: "0409",
        locale_dword8: "00000409",
        s_country: "United States",
        s_language: "ENU",
        posix_lang: "en_US.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "ja-JP",
        acp: "932",
        oemcp: "932",
        maccp: "10001",
        lang_hex4: "0411",
        locale_dword8: "00000411",
        s_country: "日本",
        s_language: "JPN",
        posix_lang: "ja_JP.UTF-8",
        is_cjk: true,
    },
    WindowsLocaleSpec {
        locale_name: "zh-CN",
        acp: "936",
        oemcp: "936",
        maccp: "10008",
        lang_hex4: "0804",
        locale_dword8: "00000804",
        s_country: "中华人民共和国",
        s_language: "CHS",
        posix_lang: "zh_CN.UTF-8",
        is_cjk: true,
    },
    WindowsLocaleSpec {
        locale_name: "zh-TW",
        acp: "950",
        oemcp: "950",
        maccp: "10002",
        lang_hex4: "0404",
        locale_dword8: "00000404",
        s_country: "台灣",
        s_language: "CHT",
        posix_lang: "zh_TW.UTF-8",
        is_cjk: true,
    },
    WindowsLocaleSpec {
        locale_name: "ko-KR",
        acp: "949",
        oemcp: "949",
        maccp: "10003",
        lang_hex4: "0412",
        locale_dword8: "00000412",
        s_country: "대한민국",
        s_language: "KOR",
        posix_lang: "ko_KR.UTF-8",
        is_cjk: true,
    },
    WindowsLocaleSpec {
        locale_name: "ru-RU",
        acp: "1251",
        oemcp: "866",
        maccp: "10007",
        lang_hex4: "0419",
        locale_dword8: "00000419",
        s_country: "Россия",
        s_language: "RUS",
        posix_lang: "ru_RU.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "pl-PL",
        acp: "1250",
        oemcp: "852",
        maccp: "10029",
        lang_hex4: "0415",
        locale_dword8: "00000415",
        s_country: "Polska",
        s_language: "PLK",
        posix_lang: "pl_PL.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "ar-SA",
        acp: "1256",
        oemcp: "720",
        maccp: "10004",
        lang_hex4: "0401",
        locale_dword8: "00000401",
        s_country: "المملكة العربية السعودية",
        s_language: "ARA",
        posix_lang: "ar_SA.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "he-IL",
        acp: "1255",
        oemcp: "862",
        maccp: "10005",
        lang_hex4: "040D",
        locale_dword8: "0000040D",
        s_country: "ישראל",
        s_language: "HEB",
        posix_lang: "he_IL.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "es-ES",
        acp: "1252",
        oemcp: "850",
        maccp: "10000",
        lang_hex4: "0C0A",
        locale_dword8: "00000C0A",
        s_country: "España",
        s_language: "ESN",
        posix_lang: "es_ES.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "pt-BR",
        acp: "1252",
        oemcp: "850",
        maccp: "10000",
        lang_hex4: "0416",
        locale_dword8: "00000416",
        s_country: "Brasil",
        s_language: "PTB",
        posix_lang: "pt_BR.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "fr-FR",
        acp: "1252",
        oemcp: "850",
        maccp: "10000",
        lang_hex4: "040C",
        locale_dword8: "0000040C",
        s_country: "France",
        s_language: "FRA",
        posix_lang: "fr_FR.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "de-DE",
        acp: "1252",
        oemcp: "850",
        maccp: "10000",
        lang_hex4: "0407",
        locale_dword8: "00000407",
        s_country: "Deutschland",
        s_language: "DEU",
        posix_lang: "de_DE.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "it-IT",
        acp: "1252",
        oemcp: "850",
        maccp: "10000",
        lang_hex4: "0410",
        locale_dword8: "00000410",
        s_country: "Italia",
        s_language: "ITA",
        posix_lang: "it_IT.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "tr-TR",
        acp: "1254",
        oemcp: "857",
        maccp: "10081",
        lang_hex4: "041F",
        locale_dword8: "0000041F",
        s_country: "Türkiye",
        s_language: "TRK",
        posix_lang: "tr_TR.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "el-GR",
        acp: "1253",
        oemcp: "737",
        maccp: "10006",
        lang_hex4: "0408",
        locale_dword8: "00000408",
        s_country: "Ελλάδα",
        s_language: "ELL",
        posix_lang: "el_GR.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "uk-UA",
        acp: "1251",
        oemcp: "866",
        maccp: "10017",
        lang_hex4: "0422",
        locale_dword8: "00000422",
        s_country: "Україна",
        s_language: "UKR",
        posix_lang: "uk_UA.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "th-TH",
        acp: "874",
        oemcp: "874",
        maccp: "10021",
        lang_hex4: "041E",
        locale_dword8: "0000041E",
        s_country: "ไทย",
        s_language: "THA",
        posix_lang: "th_TH.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "vi-VN",
        acp: "1258",
        oemcp: "1258",
        maccp: "10000",
        lang_hex4: "042A",
        locale_dword8: "0000042A",
        s_country: "Việt Nam",
        s_language: "VIT",
        posix_lang: "vi_VN.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "en-GB",
        acp: "1252",
        oemcp: "850",
        maccp: "10000",
        lang_hex4: "0809",
        locale_dword8: "00000809",
        s_country: "United Kingdom",
        s_language: "ENG",
        posix_lang: "en_GB.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "es-MX",
        acp: "1252",
        oemcp: "850",
        maccp: "10000",
        lang_hex4: "080A",
        locale_dword8: "0000080A",
        s_country: "México",
        s_language: "ESM",
        posix_lang: "es_MX.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "pt-PT",
        acp: "1252",
        oemcp: "850",
        maccp: "10000",
        lang_hex4: "0816",
        locale_dword8: "00000816",
        s_country: "Portugal",
        s_language: "PTG",
        posix_lang: "pt_PT.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "cs-CZ",
        acp: "1250",
        oemcp: "852",
        maccp: "10029",
        lang_hex4: "0405",
        locale_dword8: "00000405",
        s_country: "Česko",
        s_language: "CSY",
        posix_lang: "cs_CZ.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "sk-SK",
        acp: "1250",
        oemcp: "852",
        maccp: "10029",
        lang_hex4: "041B",
        locale_dword8: "0000041B",
        s_country: "Slovensko",
        s_language: "SKY",
        posix_lang: "sk_SK.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "hu-HU",
        acp: "1250",
        oemcp: "852",
        maccp: "10029",
        lang_hex4: "040E",
        locale_dword8: "0000040E",
        s_country: "Magyarország",
        s_language: "HUN",
        posix_lang: "hu_HU.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "ro-RO",
        acp: "1250",
        oemcp: "852",
        maccp: "10010",
        lang_hex4: "0418",
        locale_dword8: "00000418",
        s_country: "România",
        s_language: "ROM",
        posix_lang: "ro_RO.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "bg-BG",
        acp: "1251",
        oemcp: "866",
        maccp: "10007",
        lang_hex4: "0402",
        locale_dword8: "00000402",
        s_country: "България",
        s_language: "BGR",
        posix_lang: "bg_BG.UTF-8",
        is_cjk: false,
    },
    WindowsLocaleSpec {
        locale_name: "hr-HR",
        acp: "1250",
        oemcp: "852",
        maccp: "10082",
        lang_hex4: "041A",
        locale_dword8: "0000041A",
        s_country: "Hrvatska",
        s_language: "HRV",
        posix_lang: "hr_HR.UTF-8",
        is_cjk: false,
    },
];

pub fn lookup_windows_locale_spec(raw: &str) -> Option<&'static WindowsLocaleSpec> {
    let clean = raw
        .trim()
        .split(['.', '@'])
        .next()
        .unwrap_or(raw.trim())
        .replace('_', "-")
        .to_ascii_lowercase();
    // macOS names a script, a region or both: zh-Hans_CN, zh_TW, es_419. A
    // regional variant without its own entry, such as fr-CA, uses its language's.
    let mut subtags = clean.split('-');
    let language = subtags.next().unwrap_or(&clean);
    let rest: Vec<&str> = subtags.collect();
    let has = |tags: &[&str]| rest.iter().any(|tag| tags.contains(tag));
    if let Some(name) = match language {
        "zh" if has(&["hant"]) => Some("zh-TW"),
        "zh" if has(&["hans"]) => Some("zh-CN"),
        "zh" if has(&["tw", "hk", "mo"]) => Some("zh-TW"),
        "zh" => Some("zh-CN"),
        "en" if has(&["gb", "ie", "au", "nz"]) => Some("en-GB"),
        "es" if rest.is_empty() || has(&["es"]) => Some("es-ES"),
        "es" => Some("es-MX"),
        "pt" if rest.is_empty() || has(&["br"]) => Some("pt-BR"),
        "pt" => Some("pt-PT"),
        "cs" => Some("cs-CZ"),
        "sk" => Some("sk-SK"),
        "hu" => Some("hu-HU"),
        "ro" => Some("ro-RO"),
        "bg" => Some("bg-BG"),
        "hr" => Some("hr-HR"),
        "fr" => Some("fr-FR"),
        "de" => Some("de-DE"),
        "it" => Some("it-IT"),
        "tr" => Some("tr-TR"),
        "el" => Some("el-GR"),
        "uk" => Some("uk-UA"),
        "th" => Some("th-TH"),
        "vi" => Some("vi-VN"),
        _ => None,
    } {
        return WINDOWS_LOCALE_TABLE.iter().find(|s| s.locale_name == name);
    }
    if language == "en" {
        return WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "en-US");
    }
    match clean.as_str() {
        "en" | "en-us" | "en-gb" | "c" | "posix" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "en-US"),
        "ja" | "ja-jp" | "jpn" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "ja-JP"),
        "chs" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "zh-CN"),
        "cht" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "zh-TW"),
        "ko" | "ko-kr" | "kor" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "ko-KR"),
        "ru" | "ru-ru" | "rus" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "ru-RU"),
        "pl" | "pl-pl" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "pl-PL"),
        "ar" | "ar-sa" | "ara" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "ar-SA"),
        "he" | "he-il" | "heb" | "iw" => WINDOWS_LOCALE_TABLE
            .iter()
            .find(|s| s.locale_name == "he-IL"),
        // A regional variant without its own entry uses its language's: ar-EG, ru-UA.
        _ if clean != language => lookup_windows_locale_spec(language),
        _ => None,
    }
}

pub fn detect_host_windows_locale() -> &'static WindowsLocaleSpec {
    for env_key in ["EXEVERY_HOST_LOCALE", "LC_ALL", "LANG"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() && !matches!(trimmed, "C" | "POSIX" | "UTF-8") {
                if let Some(spec) = lookup_windows_locale_spec(trimmed) {
                    return spec;
                }
            }
        }
    }
    if let Ok(out) = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
    {
        if out.status.success() {
            if let Ok(s) = String::from_utf8(out.stdout) {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    if let Some(spec) = lookup_windows_locale_spec(trimmed) {
                        return spec;
                    }
                }
            }
        }
    }
    lookup_windows_locale_spec("en-US").expect("en-US in WINDOWS_LOCALE_TABLE")
}

/// The Windows locale a container runs with, from the first of:
/// 1. `<instanceDir>/compatibility-recipe.json` (`locale` or `codepage`) and
///    `<instanceDir>/locale.txt`.
/// 2. An explicit override (`EXEVERY_LOCALE`, `LC_ALL` or `LANG` in
///    `custom_env`), or the profile's `locale`.
/// 3. The language of the target `.exe`: its resources (`VS_VERSION_INFO`
///    `LANGID`), or Korean or Japanese texts in one that is not multilingual.
/// 4. The Mac's locale (`detect_host_windows_locale()`), else `en-US`.
pub fn resolve_container_windows_locale(
    prefix_dir: &Path,
    config: &ContainerConfig,
    extra_target_executables: &[String],
) -> &'static WindowsLocaleSpec {
    if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
        if let Some(recipe) = read_compatibility_recipe(&inst_dir) {
            if let Some(ref loc) = recipe.locale {
                if let Some(spec) = lookup_windows_locale_spec(loc) {
                    return spec;
                }
            }
            if let Some(ref cp) = recipe.codepage {
                if let Some(spec) = lookup_locale_spec_from_codepage(cp) {
                    return spec;
                }
            }
        }
        let locale_txt = inst_dir.join("locale.txt");
        if let Ok(raw_loc) = fs::read_to_string(&locale_txt) {
            let trimmed = raw_loc.trim();
            if !trimmed.is_empty() {
                if let Some(spec) = lookup_windows_locale_spec(trimmed) {
                    return spec;
                }
            }
        }
    }

    for env_key in ["EXEVERY_LOCALE", "LC_ALL", "LANG"] {
        if let Some(val) = config.custom_env.get(env_key) {
            if let Some(spec) = lookup_windows_locale_spec(val) {
                return spec;
            }
        }
    }
    if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
        for cand_profile in [
            inst_dir.join("profile/profile.yaml"),
            inst_dir.join("profile.lock.yaml"),
        ] {
            if let Ok(text) = fs::read_to_string(&cand_profile) {
                if let Ok(val) = serde_yaml::from_str::<serde_yaml::Value>(&text) {
                    if let Some(loc_str) = val.get("locale").and_then(|l| {
                        l.as_str()
                            .or_else(|| l.get("language").and_then(|v| v.as_str()))
                    }) {
                        if let Some(spec) = lookup_windows_locale_spec(loc_str) {
                            return spec;
                        }
                    }
                }
            }
        }
    }
    // The executable's own language. Nothing else is guessed: a name or a path
    // says nothing about the language a program needs. The user can pick a
    // locale, which the recipe or `locale.txt` above carries.
    let mut resolved_target_exe: Option<PathBuf> = None;
    for target in extra_target_executables {
        let candidate_exe = map_win_path_in_prefix(prefix_dir, target).or_else(|| {
            let inst_dir = infer_instance_dir_from_prefix(prefix_dir)?;
            let clean = target
                .trim()
                .replace('\\', "/")
                .trim_start_matches("D:/")
                .trim_start_matches("d:/")
                .trim_start_matches('/')
                .to_string();
            let p = inst_dir.join("shared/primary-asset").join(&clean);
            if p.is_file() { Some(p) } else { None }
        });
        if let Some(host_exe) = candidate_exe {
            if host_exe.is_file() {
                resolved_target_exe = Some(host_exe);
                break;
            }
        }
    }
    if resolved_target_exe.is_none() {
        if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
            let primary_asset = inst_dir.join("shared/primary-asset");
            resolved_target_exe = fs::read_dir(&primary_asset).ok().and_then(|entries| {
                entries.flatten().map(|e| e.path()).find(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|ext| ext.to_str())
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                })
            });
        }
    }
    if let Some(ref host_exe) = resolved_target_exe {
        if let Ok(pe) = inspect_pe_executable(host_exe) {
            if let Some(ref loc) = pe.detected_locale {
                if let Some(spec) = lookup_windows_locale_spec(loc) {
                    return spec;
                }
            }
        }
    }

    detect_host_windows_locale()
}
