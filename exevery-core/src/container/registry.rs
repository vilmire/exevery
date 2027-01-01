use super::*;

/// Cross-signed DigiCert Trusted Root G4 certificate DER (base64) from Recall (`portable_korea.h`),
/// signed by DigiCert Assured ID Root CA (serial 0E9B188EF9D02DE7EFDB50E20840185A).
pub(super) const DIGICERT_CROSS_SIGNED_G4_B64: &str = concat!(
    "MIIFjTCCBHWgAwIBAgIQDpsYjvnQLefv21DiCEAYWjANBgkqhkiG9w0BAQwFADBlMQswCQYDVQQG",
    "EwJVUzEVMBMGA1UEChMMRGlnaUNlcnQgSW5jMRkwFwYDVQQLExB3d3cuZGlnaWNlcnQuY29tMSQw",
    "IgYDVQQDExtEaWdpQ2VydCBBc3N1cmVkIElEIFJvb3QgQ0EwHhcNMjIwODAxMDAwMDAwWhcNMzEx",
    "MTA5MjM1OTU5WjBiMQswCQYDVQQGEwJVUzEVMBMGA1UEChMMRGlnaUNlcnQgSW5jMRkwFwYDVQQL",
    "ExB3d3cuZGlnaWNlcnQuY29tMSEwHwYDVQQDExhEaWdpQ2VydCBUcnVzdGVkIFJvb3QgRzQwggIi",
    "MA0GCSqGSIb3DQEBAQUAA4ICDwAwggIKAoICAQC/5pBzaN675F1KPDAiMGkz7MKnJS7JIT3yithZ",
    "wuEppz1Yq3aaza57G4QNxDAf8xukOBbrVsaXbR2rsnnyyhHS5F/WBTxSD1Ifxp4VpX6+n6lXFllV",
    "cq9ok3DCsrp1mWpzMpTREEQQLt+C8weE5nQ7bXHiLQwb7iDVySAdYyktzuxeTsiT+CFhmzTrBcZe",
    "7FsavOvJz82sNEBfsXpm7nfISKhmV1efVFiODCu3T6cw2Vbuyntd463JT17lNecxy9qTXtyOj4Da",
    "tpGYQJB5w3jHtrHEtWoYOAMQjdjUN6QuBX2I9YI+EJFwq1WCQTLX2wRzKm6RAXwhTNS8rhsDdV14",
    "Ztk6MUSaM0C/CNdaSaTC5qmgZ92kJ7yhTzm1EVgX9yRcRo9k98FpiHaYdj1ZXUJ2h4mXaXpI8OCi",
    "EhtmmnTK3kse5w5jrubU75KSOp493ADkRSWJtppEGSt+wJS00mFt6zPZxd9LBADMfRyVw4/3IbKy",
    "Ebe7f/LVjHAsQWCqsWMYRJUadmJ+9oCw++hkpjPRiQfhvbfmQ6QYuKZ3AeEPlAwhHbJUKSWJbOUO",
    "UlFHdL4mrLZBdd56rF+NP8m800ERElvlEFDrMcXKchYiCd98THU/Y+whX8QgUWtvsauGi0/C1kVf",
    "nSD8oR7FwI+isX4KJpn15GkvmB0t9dmpsh3lGwIDAQABo4IBOjCCATYwDwYDVR0TAQH/BAUwAwEB",
    "/zAdBgNVHQ4EFgQU7NfjgtJxXWRM3y5nP+e6mK4cD08wHwYDVR0jBBgwFoAUReuir/SSy4IxLVGL",
    "p6chnfNtyA8wDgYDVR0PAQH/BAQDAgGGMHkGCCsGAQUFBwEBBG0wazAkBggrBgEFBQcwAYYYaHR0",
    "cDovL29jc3AuZGlnaWNlcnQuY29tMEMGCCsGAQUFBzAChjdodHRwOi8vY2FjZXJ0cy5kaWdpY2Vy",
    "dC5jb20vRGlnaUNlcnRBc3N1cmVkSURSb290Q0EuY3J0MEUGA1UdHwQ+MDwwOqA4oDaGNGh0dHA6",
    "Ly9jcmwzLmRpZ2ljZXJ0LmNvbS9EaWdpQ2VydEFzc3VyZWRJRFJvb3RDQS5jcmwwEQYDVR0gBAow",
    "CDAGBgRVHSAAMA0GCSqGSIb3DQEBDAUAA4IBAQBwoL9DXFXnOF+go3QbPbYW1/e/Vwe9mqyhhyzs",
    "hV6pGrsi+IcaaVQi7aSId229GhT0E0p6Ly23OO/0/4C5+KH38nLeJLxSA8hO0Cre+i1Wz/n096ww",
    "epqLsl7Uz9FDRJtDIeuWcqFItJnLnU+nBgMTdydE1Od/6Fmo8L8vC6bp8jQ87PcDx4eo0kxAGTVG",
    "amlUsLihVo7spNU96LHc/RzY9HdaXFSMb++hUD38dglohJ9vytsgjTVgHAIDyyCwrFigDkBjxZgi",
    "wbJZ9VVrzyerbHbObyMt9H5xaiNrIv8SuFQtJ37YOtnwtoeW/VvRXKwYw02fc7cBqZ9Xql4o4rmU"
);

pub(super) const DIGICERT_CROSS_SIGNED_G4_SHA1: [u8; 20] = [
    0xA9, 0x9D, 0x5B, 0x79, 0xE9, 0xF1, 0xCD, 0xA5, 0x9C, 0xDA, 0xB6, 0x37, 0x31, 0x69, 0xD5, 0x35,
    0x3F, 0x58, 0x74, 0xC6,
];

pub(super) fn decode_base64_standard(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b.is_ascii_whitespace() || b == b'=' {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

pub(super) fn build_digicert_cross_signed_g4_wine_blob() -> Option<Vec<u8>> {
    let der = decode_base64_standard(DIGICERT_CROSS_SIGNED_G4_B64)?;
    let mut blob = Vec::with_capacity(12 + 20 + 12 + der.len());
    // Property 3 (CERT_SHA1_HASH_PROP_ID): { id = 3, flags = 1, size = 20 }
    blob.extend_from_slice(&3u32.to_le_bytes());
    blob.extend_from_slice(&1u32.to_le_bytes());
    blob.extend_from_slice(&(DIGICERT_CROSS_SIGNED_G4_SHA1.len() as u32).to_le_bytes());
    blob.extend_from_slice(&DIGICERT_CROSS_SIGNED_G4_SHA1);
    // Property 32 (CERT_CERT_PROP_ID): { id = 32, flags = 1, size = der.len() }
    blob.extend_from_slice(&32u32.to_le_bytes());
    blob.extend_from_slice(&1u32.to_le_bytes());
    blob.extend_from_slice(&(der.len() as u32).to_le_bytes());
    blob.extend_from_slice(&der);
    Some(blob)
}

pub(super) fn format_reg_hex_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(",")
}

pub(super) fn upsert_wine_registry_section_values(
    reg_text: &mut String,
    section_header: &str,
    kv_lines: &[String],
) {
    let header_token = format!("[{section_header}]");
    if let Some(start_idx) = reg_text.find(&header_token) {
        let after_header = &reg_text[start_idx..];
        let body_start_rel = after_header
            .find('\n')
            .map(|i| i + 1)
            .unwrap_or(after_header.len());
        let body_start = start_idx + body_start_rel;
        let rest = &reg_text[body_start..];
        let body_end_rel = rest.find("\n[").map(|i| i + 1).unwrap_or(rest.len());
        let body_end = body_start + body_end_rel;
        let existing_body = reg_text[body_start..body_end].to_string();
        let mut updated_lines: Vec<String> = existing_body.lines().map(|l| l.to_string()).collect();
        for kv in kv_lines {
            let key_prefix = kv.split('=').next().unwrap_or("").trim();
            if key_prefix.is_empty() {
                continue;
            }
            if let Some(pos) = updated_lines
                .iter()
                .position(|l| l.trim().starts_with(&format!("{key_prefix}=")))
            {
                updated_lines[pos] = kv.clone();
            } else {
                updated_lines.push(kv.clone());
            }
        }
        let mut new_body = updated_lines.join("\n");
        if !new_body.ends_with('\n') {
            new_body.push('\n');
        }
        reg_text.replace_range(body_start..body_end, &new_body);
    } else {
        if !reg_text.ends_with('\n') {
            reg_text.push('\n');
        }
        reg_text.push_str(&format!("\n{header_token} 1760000000\n"));
        for kv in kv_lines {
            reg_text.push_str(kv);
            reg_text.push('\n');
        }
    }
}

pub(crate) fn repair_private_known_folder_registry(prefix: &Path) -> Result<()> {
    let path = prefix.join("user.reg");
    let registry = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            "WINE REGISTRY Version 2\n".to_string()
        }
        Err(e) => return Err(e.into()),
    };
    let registry = private_known_folder_registry_text(&registry);
    fs::write(path, registry)?;
    let system = prefix.join("system.reg");
    let registry = match fs::read_to_string(&system) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "WINE REGISTRY Version 2\n".into(),
        Err(e) => return Err(e.into()),
    };
    fs::write(system, private_public_folder_registry_text(&registry))?;
    Ok(())
}

pub(crate) fn private_known_folder_registry_text(input: &str) -> String {
    private_folder_registry_text(input, &crate::known_folders::registry_values())
}
pub(crate) fn private_public_folder_registry_text(input: &str) -> String {
    private_folder_registry_text(input, &crate::known_folders::public_registry_values())
}
pub(super) fn private_folder_registry_text(input: &str, values: &[String]) -> String {
    let mut registry = input.to_owned();
    // Remove duplicate/case-variant values too: Wine must not retain a later
    // stale Personal assignment after an earlier one was repaired.
    let sections: Vec<String> = ["Shell Folders", "User Shell Folders"]
        .into_iter()
        .map(|leaf| {
            format!(r"[Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\{leaf}]")
                .to_ascii_lowercase()
        })
        .collect();
    let keys: Vec<String> = values
        .iter()
        .map(|v| v.split('=').next().unwrap().to_ascii_lowercase())
        .collect();
    let mut known_section = false;
    registry = registry
        .lines()
        .filter(|line| {
            let lower = line.trim().to_ascii_lowercase();
            if lower.starts_with('[') {
                known_section = sections.iter().any(|s| lower.starts_with(s));
            }
            !(known_section
                && lower
                    .split_once('=')
                    .is_some_and(|(key, _)| keys.iter().any(|k| key.trim() == k)))
        })
        .collect::<Vec<_>>()
        .join("\n");
    registry.push('\n');
    for leaf in ["Shell Folders", "User Shell Folders"] {
        let section = format!(r"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\{leaf}");
        upsert_wine_registry_section_values(&mut registry, &section, values);
    }
    registry
}

/// The "Mac OS X" lines of the community SDL_GameControllerDB, pinned to one
/// upstream commit (zlib; see THIRD_PARTY_NOTICES.md). Refreshed by
/// `scripts/refresh-sdl-gamecontrollerdb.sh`, never edited by hand.
pub(super) const SDL_GAMECONTROLLERDB_MACOS: &str =
    include_str!("../../resources/sdl-gamecontrollerdb/gamecontrollerdb-macos.txt");

/// winebus: SDL on, hidraw on, and SDL game controllers opened, so a pad Wine
/// does not know natively still reaches XInput games laid out as an Xbox pad.
///
/// winebus opens SDL game controllers only when `Map Controllers` is non-zero;
/// with 0 every pad is a bare joystick. The mappings reach SDL as a file
/// ([`SDL_GAMECONTROLLERCONFIG_FILE`]): a value under `winebus\Map` overruns
/// Wine's own mapping table and crashes winedevice, so that key is deleted.
///
/// On macOS a pad shows up on two buses, IOHID (hidraw) and SDL, and winebus
/// keeps one copy: hidraw for DualShock 4, DualSense and a fixed list of sim
/// hardware, SDL for every other pad. `EnableHidraw`, `DisableInput` and
/// `Split Controllers` would move that split and are never written.
///
/// PlayStation and Nintendo controllers are the exception the user chooses:
/// XInput games do not see a hidraw pad. winebus's per-vendor option, which it
/// asks before its built-in list on every bus, gives them to SDL like the rest.
pub(super) fn push_winebus_controller_reg(
    reg: &mut String,
    map_controllers: bool,
    identity: super::controller::ControllerIdentity,
) {
    let map_flag = if map_controllers { 1 } else { 0 };
    reg.push_str("[HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Services\\winebus]\r\n");
    reg.push_str("\"DisableHidraw\"=dword:00000000\r\n");
    reg.push_str("\"Enable SDL\"=dword:00000001\r\n");
    reg.push_str(&format!("\"Map Controllers\"=dword:{map_flag:08x}\r\n\r\n"));
    reg.push_str(
        "[-HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Services\\winebus\\Map]\r\n\r\n",
    );
    for vendor in CONTROLLER_IDENTITY_VENDORS {
        reg.push_str(&format!(
            "[HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Services\\winebus\\Devices\\{vendor}]\r\n"
        ));
        reg.push_str(match identity {
            super::controller::ControllerIdentity::Xbox => "\"Hidraw\"=dword:00000000\r\n\r\n",
            super::controller::ControllerIdentity::Native => "\"Hidraw\"=-\r\n\r\n",
        });
    }
}

/// Sony and Nintendo.
const CONTROLLER_IDENTITY_VENDORS: [&str; 2] = ["054c", "057e"];

/// SDL's hint naming a mapping file it loads when game controllers start.
pub(super) const SDL_GAMECONTROLLERCONFIG_FILE: &str = "SDL_GAMECONTROLLERCONFIG_FILE";

/// Write the pinned mappings to `<prefix>/.exevery-runtime-links/gamecontrollerdb.txt`
/// (only when they changed) and return its path, for [`SDL_GAMECONTROLLERCONFIG_FILE`].
pub(super) fn write_sdl_gamecontrollerdb(prefix_dir: &Path) -> Result<PathBuf> {
    let path = prefix_dir
        .join(".exevery-runtime-links")
        .join("gamecontrollerdb.txt");
    if fs::read_to_string(&path).ok().as_deref() != Some(SDL_GAMECONTROLLERDB_MACOS) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, SDL_GAMECONTROLLERDB_MACOS)?;
    }
    Ok(path)
}

/// What winebrowser runs for web and mail links: the Mac's `open`, started
/// with nothing of the caller's environment but PATH.
pub(super) const WINE_BROWSER_COMMAND: &str = "/usr/bin/env -i PATH=/usr/bin:/bin /usr/bin/open";

/// A Mac app's bundle id, with nothing a shell or winebrowser would read.
pub(super) fn is_bundle_id(id: &str) -> bool {
    id.len() <= 80
        && id.contains('.')
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// What winebrowser runs for web links when the user picked a browser: that
/// browser for http(s), and the Mac's default when it is no longer installed.
/// winebrowser also passes files here, which keep their own default app. The
/// link is an argument (`$0`), never part of the script.
fn wine_browser_command(browser: Option<&str>) -> String {
    match browser.filter(|id| is_bundle_id(id)) {
        None => WINE_BROWSER_COMMAND.to_string(),
        Some(id) => format!(
            "/usr/bin/env -i PATH=/usr/bin:/bin /bin/sh -c \"case $0 in http*) open -b {id} \\\"$0\\\" && exit;; esac; exec open \\\"$0\\\"\""
        ),
    }
}

// Epic's per-user launcher embeds WebView2, whose newer compositor loses the GPU
// process here until the browser exits. Wine's Windows 7 view selects a
// presentation path that works, for the helper alone. An explicit winecfg choice
// and prefixes without that launcher are left as they are.
fn needs_webview2_version_default(prefix: &Path) -> bool {
    if super::launcher_library::resolve::<Option<String>>(prefix, "user_client", ()).is_none() {
        return false;
    }
    let Ok(hive) = fs::read_to_string(prefix.join("user.reg")) else {
        return false;
    };
    let mut in_helper = false;
    for line in hive.lines().map(str::trim) {
        if line.starts_with('[') {
            in_helper = line.split_once(']').is_some_and(|(key, _)| {
                key.eq_ignore_ascii_case(r"[Software\\Wine\\AppDefaults\\msedgewebview2.exe")
            });
        } else if in_helper
            && line
                .split_once('=')
                .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("\"Version\""))
        {
            return false;
        }
    }
    true
}

/// Writes `<prefix>/.exevery-runtime-links/host-metal-compat.reg`:
/// 1. Mac Driver, Direct3D, launcher, crash dialog and controller settings.
/// 2. CJK fonts: `Wine\Fonts\Replacements` and `FontSubstitutes`.
/// 3. `PROXY_TYPE_DIRECT` connection settings, which avoid the DNS stall of
///    proxy auto-detection (after Recall's `portable_network.h`).
/// 4. The cross-signed DigiCert Trusted Root G4 certificate (after Recall's
///    `portable_korea.h`).
/// 5. The .NET install root.
/// 6. Windows' shell folders.
/// 7. `registryPatches` of the instance's `compatibility-recipe.json`.
pub(super) fn write_host_metal_compat_reg(
    prefix_dir: &Path,
    config: &ContainerConfig,
    target_executables: &[String],
) -> Result<PathBuf> {
    let runtime_links = prefix_dir.join(".exevery-runtime-links");
    fs::create_dir_all(&runtime_links)?;
    let reg_path = runtime_links.join("host-metal-compat.reg");

    let retina_val = "y";
    let log_pixels = format!(
        "\"LogPixels\"=dword:{:08x}\r\n\r\n",
        super::config::windows_dpi_for_display_limit(&config.display_resolution_limit)
    );
    let vram_mb = config.video_memory_size_mb.max(2048);

    let mut reg = String::from("Windows Registry Editor Version 5.00\r\n\r\n");

    // 1. Mac Driver & Direct3D & Steam CEF / Controller compatibility
    reg.push_str("[HKEY_CURRENT_USER\\Software\\Wine\\Mac Driver]\r\n");
    reg.push_str(&format!("\"RetinaMode\"=\"{retina_val}\"\r\n"));
    reg.push_str("\"UsePreciseScrolling\"=\"N\"\r\n");
    let option_alt = if config.mac_option_is_alt { "Y" } else { "N" };
    let command_ctrl = if config.mac_command_is_ctrl { "Y" } else { "N" };
    reg.push_str(&format!("\"LeftOptionIsAlt\"=\"{option_alt}\"\r\n"));
    reg.push_str(&format!("\"LeftCommandIsCtrl\"=\"{command_ctrl}\"\r\n"));
    reg.push_str(&format!("\"RightOptionIsAlt\"=\"{option_alt}\"\r\n"));
    reg.push_str(&format!("\"RightCommandIsCtrl\"=\"{command_ctrl}\"\r\n"));
    // Key by key, for a Wine that reads them; another keeps to the four above.
    let ([left_option, right_option, left_command, right_command], layer_keys) =
        super::key_map::modifier_registry(config.mac_modifier_keys());
    reg.push_str(&format!("\"LeftOptionKey\"=\"{left_option}\"\r\n"));
    reg.push_str(&format!("\"RightOptionKey\"=\"{right_option}\"\r\n"));
    reg.push_str(&format!("\"LeftCommandKey\"=\"{left_command}\"\r\n"));
    reg.push_str(&format!("\"RightCommandKey\"=\"{right_command}\"\r\n"));
    // Mac keys that act as others, whichever program is in front.
    let keys = crate::edition::key_registry(config, &layer_keys)?;
    reg.push_str(&keys.driver);
    reg.push_str("\"CaptureDisplaysForFullscreen\"=\"N\"\r\n\r\n");
    reg.push_str(&keys.programs);

    // A game's display mode change is emulated, not made: the program is told
    // the mode it asked for and draws into its window, which is scaled. A Mac
    // display offers only its own 32-bit modes, so a request for anything else,
    // such as 640x480 at 8 bits per pixel, would fail and the game would quit.
    // win32u reads the value under `X11 Driver` whatever the driver.
    reg.push_str("[HKEY_CURRENT_USER\\Software\\Wine\\X11 Driver]\r\n");
    reg.push_str("\"EmulateModeset\"=\"Y\"\r\n\r\n");

    // Links a program opens (winebrowser) start the Mac's browser through
    // `open` with an empty environment, so a browser it starts sees the user's
    // own HOME and keychain rather than the runner's, as Recall does
    // (`browser-links`). One plain entry: winebrowser splits REG_SZ values at
    // commas and reads at most 255 characters.
    reg.push_str("[HKEY_CURRENT_USER\\Software\\Wine\\WineBrowser]\r\n");
    reg.push_str(&format!(
        "\"Browsers\"=\"{}\"\r\n",
        wine_browser_command(config.link_browser.as_deref())
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
    ));
    reg.push_str(&format!("\"Mailers\"=\"{WINE_BROWSER_COMMAND}\"\r\n\r\n"));

    reg.push_str("[HKEY_LOCAL_MACHINE\\Software\\Wine\\Mac Driver]\r\n");
    reg.push_str(&format!("\"RetinaMode\"=\"{retina_val}\"\r\n\r\n"));

    reg.push_str("[HKEY_CURRENT_USER\\Software\\Wine\\Direct3D]\r\n");
    reg.push_str(&format!("\"VideoMemorySize\"=\"{vram_mb}\"\r\n"));
    reg.push_str("\"csmt\"=dword:00000003\r\n\r\n");

    // WPF composes through Direct3D 9, and what it presents that way never
    // reaches the window on the Metal renderers (a WPF launcher's embedded
    // web view stays empty, or the whole window stays white). Its software
    // rasteriser draws the same scene correctly.
    reg.push_str("[HKEY_CURRENT_USER\\Software\\Microsoft\\Avalon.Graphics]\r\n");
    reg.push_str("\"DisableHWAcceleration\"=dword:00000001\r\n\r\n");

    reg.push_str("[HKEY_CURRENT_USER\\Software\\Wine\\Drivers]\r\n");
    reg.push_str("\"Audio\"=\"coreaudio\"\r\n\r\n");

    reg.push_str(&super::launcher_library::call::<String>(
        "registry",
        needs_webview2_version_default(prefix_dir),
    ));

    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion\\AeDebug]\r\n",
    );
    reg.push_str("\"Auto\"=\"1\"\r\n");
    reg.push_str("\"Debugger\"=\"false\"\r\n\r\n");
    // A 32-bit process reads the 32-bit view. Without this a crashing 32-bit
    // subprocess (such as Battle.net's CEF helper) still opens winedbg's
    // "Program Error" and console windows.
    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\Software\\Wow6432Node\\Microsoft\\Windows NT\\CurrentVersion\\AeDebug]\r\n",
    );
    reg.push_str("\"Auto\"=\"1\"\r\n");
    reg.push_str("\"Debugger\"=\"false\"\r\n\r\n");

    push_winebus_controller_reg(&mut reg, config.map_controllers, config.controller_identity);

    // 2. CJK fonts: the font files by name, charset-qualified FontSubstitutes
    //    and ClearType smoothing. No HIGHDPIAWARE layer: a program is DPI-aware
    //    only if it says so (launch_env.rs).
    reg.push_str("[HKEY_CURRENT_USER\\Control Panel\\Desktop]\r\n");
    reg.push_str("\"FontSmoothing\"=\"2\"\r\n");
    reg.push_str("\"FontSmoothingType\"=dword:00000002\r\n");
    reg.push_str("\"FontSmoothingGamma\"=dword:00000578\r\n");
    reg.push_str("\"FontSmoothingOrientation\"=dword:00000001\r\n");
    reg.push_str(&log_pixels);

    reg.push_str("[HKEY_CURRENT_USER\\Software\\Fonts]\r\n");
    reg.push_str(&log_pixels);

    reg.push_str("[HKEY_CURRENT_USER\\Software\\Wine\\Fonts]\r\n");
    reg.push_str("\"DisableEmbeddedBitmaps\"=\"Y\"\r\n");
    reg.push_str("\"AntialiasFakeBoldOrItalic\"=\"Y\"\r\n");
    reg.push_str(&log_pixels);

    reg.push_str(
        "[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows NT\\CurrentVersion\\FontDPI]\r\n",
    );
    reg.push_str(&log_pixels);

    reg.push_str(
        "[HKEY_CURRENT_USER\\System\\CurrentControlSet\\Hardware Profiles\\Current\\Software\\Fonts]\r\n",
    );
    reg.push_str(&log_pixels);

    reg.push_str(
        "[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers]\r\n",
    );
    reg.push_str("@=-\r\n\r\n");

    reg.push_str("[HKEY_LOCAL_MACHINE\\Control Panel\\Desktop]\r\n");
    reg.push_str("\"FontSmoothing\"=\"2\"\r\n");
    reg.push_str("\"FontSmoothingType\"=dword:00000002\r\n");
    reg.push_str("\"FontSmoothingGamma\"=dword:00000578\r\n");
    reg.push_str("\"FontSmoothingOrientation\"=dword:00000001\r\n");
    reg.push_str(&log_pixels);

    reg.push_str("[HKEY_LOCAL_MACHINE\\Software\\Fonts]\r\n");
    reg.push_str(&log_pixels);

    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion\\FontDPI]\r\n",
    );
    reg.push_str(&log_pixels);

    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\System\\CurrentControlSet\\Hardware Profiles\\Current\\Software\\Fonts]\r\n",
    );
    reg.push_str(&log_pixels);

    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers]\r\n",
    );
    reg.push_str("@=-\r\n\r\n");

    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts]\r\n",
    );
    reg.push_str("\"Malgun Gothic (TrueType)\"=\"malgun.ttf\"\r\n");
    reg.push_str("\"Malgun Gothic Bold (TrueType)\"=\"malgunbd.ttf\"\r\n");
    reg.push_str("\"Malgun Gothic Semilight (TrueType)\"=\"malgunsl.ttf\"\r\n");
    reg.push_str("\"Yu Gothic Light (TrueType)\"=\"yugothl.ttf\"\r\n");
    reg.push_str("\"Microsoft YaHei Light (TrueType)\"=\"msyhl.ttf\"\r\n");
    reg.push_str("\"Microsoft JhengHei Light (TrueType)\"=\"msjhl.ttf\"\r\n");
    reg.push_str("\"Segoe UI Light (TrueType)\"=\"segoeuil.ttf\"\r\n");
    reg.push_str("\"Segoe UI Semilight (TrueType)\"=\"segoeuisl.ttf\"\r\n");
    reg.push_str("\"맑은 고딕 (TrueType)\"=\"malgun.ttf\"\r\n");
    reg.push_str("\"Gulim (TrueType)\"=\"gulim.ttf\"\r\n");
    reg.push_str("\"굴림 (TrueType)\"=\"gulim.ttf\"\r\n");
    reg.push_str("\"GulimChe (TrueType)\"=\"gulimche.ttf\"\r\n");
    reg.push_str("\"굴림체 (TrueType)\"=\"gulimche.ttf\"\r\n");
    reg.push_str("\"Dotum (TrueType)\"=\"dotum.ttf\"\r\n");
    reg.push_str("\"돋움 (TrueType)\"=\"dotum.ttf\"\r\n");
    reg.push_str("\"DotumChe (TrueType)\"=\"dotumche.ttf\"\r\n");
    reg.push_str("\"돋움체 (TrueType)\"=\"dotumche.ttf\"\r\n");
    reg.push_str("\"Batang (TrueType)\"=\"batang.ttf\"\r\n");
    reg.push_str("\"바탕 (TrueType)\"=\"batang.ttf\"\r\n");
    reg.push_str("\"BatangChe (TrueType)\"=\"batang.ttf\"\r\n");
    reg.push_str("\"바탕체 (TrueType)\"=\"batang.ttf\"\r\n");
    reg.push_str("\"Meiryo (TrueType)\"=\"meiryo.ttf\"\r\n");
    reg.push_str("\"Meiryo Bold (TrueType)\"=\"meiryob.ttf\"\r\n");
    reg.push_str("\"メイリオ (TrueType)\"=\"meiryo.ttf\"\r\n");
    reg.push_str("\"MS Gothic (TrueType)\"=\"msgothic.ttf\"\r\n");
    reg.push_str("\"ＭＳ ゴシック (TrueType)\"=\"msgothic.ttf\"\r\n");
    reg.push_str("\"MS PGothic (TrueType)\"=\"mspgothic.ttf\"\r\n");
    reg.push_str("\"ＭＳ Ｐゴシック (TrueType)\"=\"mspgothic.ttf\"\r\n");
    reg.push_str("\"MS UI Gothic (TrueType)\"=\"msuigothic.ttf\"\r\n");
    reg.push_str("\"Yu Gothic (TrueType)\"=\"yugothic.ttf\"\r\n");
    reg.push_str("\"Yu Gothic Bold (TrueType)\"=\"yugothb.ttf\"\r\n");
    reg.push_str("\"游ゴシック (TrueType)\"=\"yugothic.ttf\"\r\n");
    reg.push_str("\"Microsoft YaHei (TrueType)\"=\"msyh.ttf\"\r\n");
    reg.push_str("\"Microsoft YaHei Bold (TrueType)\"=\"msyhbd.ttf\"\r\n");
    reg.push_str("\"微软雅黑 (TrueType)\"=\"msyh.ttf\"\r\n");
    reg.push_str("\"SimSun (TrueType)\"=\"simsun.ttf\"\r\n");
    reg.push_str("\"宋体 (TrueType)\"=\"simsun.ttf\"\r\n");
    reg.push_str("\"NSimSun (TrueType)\"=\"nsimsun.ttf\"\r\n");
    reg.push_str("\"新宋体 (TrueType)\"=\"nsimsun.ttf\"\r\n");
    reg.push_str("\"SimHei (TrueType)\"=\"simhei.ttf\"\r\n");
    reg.push_str("\"黑体 (TrueType)\"=\"simhei.ttf\"\r\n");
    reg.push_str("\"Microsoft JhengHei (TrueType)\"=\"msjh.ttf\"\r\n");
    reg.push_str("\"Microsoft JhengHei Bold (TrueType)\"=\"msjhbd.ttf\"\r\n");
    reg.push_str("\"微軟正黑體 (TrueType)\"=\"msjh.ttf\"\r\n");
    reg.push_str("\"MingLiU (TrueType)\"=\"mingliu.ttf\"\r\n");
    reg.push_str("\"細明體 (TrueType)\"=\"mingliu.ttf\"\r\n");
    reg.push_str("\"PMingLiU (TrueType)\"=\"pmingliu.ttf\"\r\n");
    reg.push_str("\"新細明體 (TrueType)\"=\"pmingliu.ttf\"\r\n");
    reg.push_str("\"Tahoma (TrueType)\"=\"tahoma.ttf\"\r\n");
    reg.push_str("\"Tahoma Bold (TrueType)\"=\"tahomabd.ttf\"\r\n");
    reg.push_str("\"Microsoft Sans Serif (TrueType)\"=\"micross.ttf\"\r\n");
    reg.push_str("\"Segoe UI (TrueType)\"=\"segoeui.ttf\"\r\n");
    reg.push_str("\"Segoe UI Bold (TrueType)\"=\"segoeuib.ttf\"\r\n");
    reg.push_str("\"Apple SD Gothic Neo (TrueType)\"=\"AppleSDGothicNeo.ttc\"\r\n\r\n");

    reg.push_str("[HKEY_CURRENT_USER\\Software\\Wine\\Fonts]\r\n");
    reg.push_str("\"DisableEmbeddedBitmaps\"=\"Y\"\r\n\r\n");

    reg.push_str("[-HKEY_CURRENT_USER\\Software\\Wine\\Fonts\\Replacements]\r\n\r\n");
    reg.push_str("[HKEY_CURRENT_USER\\Software\\Wine\\Fonts\\Replacements]\r\n");
    reg.push_str("\"Arial\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Fixedsys\"=\"GulimChe\"\r\n");
    reg.push_str("\"Microsoft Sans Serif\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"MS Shell Dlg\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"MS Shell Dlg 2\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Segoe UI\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"System\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Tahoma\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Batang\"=\"Batang\"\r\n");
    reg.push_str("\"BatangChe\"=\"Batang\"\r\n");
    reg.push_str("\"바탕체\"=\"바탕\"\r\n");
    reg.push_str("\"Dotum\"=\"Dotum\"\r\n");
    reg.push_str("\"DotumChe\"=\"DotumChe\"\r\n");
    reg.push_str("\"Gulim\"=\"Gulim\"\r\n");
    reg.push_str("\"GulimChe\"=\"GulimChe\"\r\n");
    reg.push_str("\"Malgun Gothic\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Gungsuh\"=\"Batang\"\r\n");
    reg.push_str("\"궁서\"=\"바탕\"\r\n");
    reg.push_str("\"GungsuhChe\"=\"Batang\"\r\n");
    reg.push_str("\"궁서체\"=\"바탕\"\r\n");
    reg.push_str("\"Noto Sans CJK KR\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"MS Gothic\"=\"MS Gothic\"\r\n");
    reg.push_str("\"MS PGothic\"=\"MS PGothic\"\r\n");
    reg.push_str("\"MS UI Gothic\"=\"MS UI Gothic\"\r\n");
    reg.push_str("\"MS Mincho\"=\"MS PGothic\"\r\n");
    reg.push_str("\"MS PMincho\"=\"MS PGothic\"\r\n");
    reg.push_str("\"Meiryo\"=\"Meiryo\"\r\n");
    reg.push_str("\"Meiryo UI\"=\"Meiryo\"\r\n");
    reg.push_str("\"Yu Gothic\"=\"Yu Gothic\"\r\n");
    reg.push_str("\"Yu Gothic UI\"=\"Yu Gothic\"\r\n");
    reg.push_str("\"ＭＳ ゴシック\"=\"MS Gothic\"\r\n");
    reg.push_str("\"ＭＳ Ｐゴシック\"=\"MS PGothic\"\r\n");
    reg.push_str("\"ＭＳ 明朝\"=\"MS PGothic\"\r\n");
    reg.push_str("\"ＭＳ Ｐ明朝\"=\"MS PGothic\"\r\n");
    reg.push_str("\"メイリオ\"=\"Meiryo\"\r\n");
    reg.push_str("\"游ゴシック\"=\"Yu Gothic\"\r\n");
    reg.push_str("\"@MS Gothic\"=\"MS Gothic\"\r\n");
    reg.push_str("\"@MS PGothic\"=\"MS PGothic\"\r\n");
    reg.push_str("\"@MS UI Gothic\"=\"MS UI Gothic\"\r\n");
    reg.push_str("\"@MS Mincho\"=\"MS PGothic\"\r\n");
    reg.push_str("\"@MS PMincho\"=\"MS PGothic\"\r\n");
    reg.push_str("\"@Meiryo\"=\"Meiryo\"\r\n");
    reg.push_str("\"@Yu Gothic\"=\"Yu Gothic\"\r\n");
    reg.push_str("\"@ＭＳ ゴシック\"=\"MS Gothic\"\r\n");
    reg.push_str("\"@ＭＳ Ｐゴシック\"=\"MS PGothic\"\r\n");
    reg.push_str("\"@ＭＳ 明朝\"=\"MS PGothic\"\r\n");
    reg.push_str("\"@ＭＳ Ｐ明朝\"=\"MS PGothic\"\r\n");
    reg.push_str("\"@メイリオ\"=\"Meiryo\"\r\n");
    reg.push_str("\"@游ゴシック\"=\"Yu Gothic\"\r\n");
    reg.push_str("\"@Gulim\"=\"Gulim\"\r\n");
    reg.push_str("\"@GulimChe\"=\"GulimChe\"\r\n");
    reg.push_str("\"@Dotum\"=\"Dotum\"\r\n");
    reg.push_str("\"@DotumChe\"=\"DotumChe\"\r\n");
    reg.push_str("\"@Batang\"=\"Batang\"\r\n");
    reg.push_str("\"@Malgun Gothic\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"@굴림\"=\"굴림\"\r\n");
    reg.push_str("\"@굴림체\"=\"굴림체\"\r\n");
    reg.push_str("\"@돋움\"=\"돋움\"\r\n");
    reg.push_str("\"@돋움체\"=\"돋움체\"\r\n");
    reg.push_str("\"@바탕\"=\"바탕\"\r\n");
    reg.push_str("\"@바탕체\"=\"바탕\"\r\n");
    reg.push_str("\"@맑은 고딕\"=\"맑은 고딕\"\r\n");
    reg.push_str("\"Microsoft YaHei\"=\"Microsoft YaHei\"\r\n");
    reg.push_str("\"Microsoft YaHei UI\"=\"Microsoft YaHei\"\r\n");
    reg.push_str("\"微软雅黑\"=\"Microsoft YaHei\"\r\n");
    reg.push_str("\"SimSun\"=\"SimSun\"\r\n");
    reg.push_str("\"NSimSun\"=\"NSimSun\"\r\n");
    reg.push_str("\"SimHei\"=\"SimHei\"\r\n");
    reg.push_str("\"宋体\"=\"SimSun\"\r\n");
    reg.push_str("\"新宋体\"=\"NSimSun\"\r\n");
    reg.push_str("\"黑体\"=\"SimHei\"\r\n");
    reg.push_str("\"Microsoft JhengHei\"=\"Microsoft JhengHei\"\r\n");
    reg.push_str("\"Microsoft JhengHei UI\"=\"Microsoft JhengHei\"\r\n");
    reg.push_str("\"微軟正黑體\"=\"Microsoft JhengHei\"\r\n");
    reg.push_str("\"MingLiU\"=\"MingLiU\"\r\n");
    reg.push_str("\"PMingLiU\"=\"PMingLiU\"\r\n");
    reg.push_str("\"細明體\"=\"MingLiU\"\r\n");
    reg.push_str("\"新細明體\"=\"PMingLiU\"\r\n\r\n");

    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion\\FontSubstitutes]\r\n",
    );
    reg.push_str("\"MS Shell Dlg\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"MS Shell Dlg 2\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Tahoma\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Segoe UI\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Microsoft Sans Serif\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Arial\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"System\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"Fixedsys\"=\"GulimChe\"\r\n");
    reg.push_str("\"Gulim,129\"=\"Gulim\"\r\n");
    reg.push_str("\"GulimChe,129\"=\"GulimChe\"\r\n");
    reg.push_str("\"Dotum,129\"=\"Dotum\"\r\n");
    reg.push_str("\"DotumChe,129\"=\"DotumChe\"\r\n");
    reg.push_str("\"Batang,129\"=\"Batang\"\r\n");
    reg.push_str("\"Malgun Gothic,129\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"굴림,129\"=\"굴림\"\r\n");
    reg.push_str("\"굴림체,129\"=\"굴림체\"\r\n");
    reg.push_str("\"돋움,129\"=\"돋움\"\r\n");
    reg.push_str("\"돋움체,129\"=\"돋움체\"\r\n");
    reg.push_str("\"바탕,129\"=\"바탕\"\r\n");
    reg.push_str("\"맑은 고딕,129\"=\"맑은 고딕\"\r\n");
    reg.push_str("\"Gulim\"=\"Gulim\"\r\n");
    reg.push_str("\"굴림\"=\"굴림\"\r\n");
    reg.push_str("\"GulimChe\"=\"GulimChe\"\r\n");
    reg.push_str("\"굴림체\"=\"굴림체\"\r\n");
    reg.push_str("\"Dotum\"=\"Dotum\"\r\n");
    reg.push_str("\"돋움\"=\"돋움\"\r\n");
    reg.push_str("\"DotumChe\"=\"DotumChe\"\r\n");
    reg.push_str("\"돋움체\"=\"돋움체\"\r\n");
    reg.push_str("\"Batang\"=\"Batang\"\r\n");
    reg.push_str("\"바탕\"=\"바탕\"\r\n");
    reg.push_str("\"BatangChe\"=\"Batang\"\r\n");
    reg.push_str("\"바탕체\"=\"바탕\"\r\n");
    reg.push_str("\"Gungsuh\"=\"Batang\"\r\n");
    reg.push_str("\"궁서\"=\"바탕\"\r\n");
    reg.push_str("\"GungsuhChe\"=\"Batang\"\r\n");
    reg.push_str("\"궁서체\"=\"바탕\"\r\n");
    reg.push_str("\"Malgun Gothic\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"맑은 고딕\"=\"맑은 고딕\"\r\n");
    reg.push_str("\"MS Gothic\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"MS PGothic\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"MS UI Gothic\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"MS Mincho\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"MS PMincho\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"Meiryo\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"Meiryo UI\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"ＭＳ ゴシック\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"ＭＳ Ｐゴシック\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"ＭＳ 明朝\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"ＭＳ Ｐ明朝\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"メイリオ\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@MS Gothic\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@MS PGothic\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@MS UI Gothic\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@MS Mincho\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@MS PMincho\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@Meiryo\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@ＭＳ ゴシック\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@ＭＳ Ｐゴシック\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@ＭＳ 明朝\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@ＭＳ Ｐ明朝\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@メイリオ\"=\"Hiragino Sans\"\r\n");
    reg.push_str("\"@Gulim\"=\"Gulim\"\r\n");
    reg.push_str("\"@GulimChe\"=\"GulimChe\"\r\n");
    reg.push_str("\"@Dotum\"=\"Dotum\"\r\n");
    reg.push_str("\"@DotumChe\"=\"DotumChe\"\r\n");
    reg.push_str("\"@Batang\"=\"Batang\"\r\n");
    reg.push_str("\"@Malgun Gothic\"=\"Malgun Gothic\"\r\n");
    reg.push_str("\"@굴림\"=\"굴림\"\r\n");
    reg.push_str("\"@굴림체\"=\"굴림체\"\r\n");
    reg.push_str("\"@돋움\"=\"돋움\"\r\n");
    reg.push_str("\"@돋움체\"=\"돋움체\"\r\n");
    reg.push_str("\"@바탕\"=\"바탕\"\r\n");
    reg.push_str("\"@바탕체\"=\"바탕\"\r\n");
    reg.push_str("\"@맑은 고딕\"=\"맑은 고딕\"\r\n\r\n");

    // FontLink\SystemLink is written by `fonts::build_cjk_font_substitutes_fonts_and_fontlink_body`,
    // ordered for the user's language. This file is imported after it, so a
    // value here would replace it.

    // 3. WinHTTP WPAD Proxy Auto-Detection Bypass (PROXY_TYPE_DIRECT)
    if !config.proxy_auto_detect {
        reg.push_str("[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings]\r\n");
        reg.push_str("\"AutoDetect\"=dword:00000000\r\n\r\n");
        reg.push_str("[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings\\Connections]\r\n");
        reg.push_str("\"DefaultConnectionSettings\"=hex:46,00,00,00,01,00,00,00,01,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00,00\r\n\r\n");
    }

    // 4a. The cross-signed DigiCert Trusted Root G4 (issuer DigiCert Assured ID
    //     Root CA) as an intermediate, in every prefix. Windows gets it from
    //     Windows Update; without it Wine can only build a chain to the
    //     self-signed G4, and a program that checks its libraries against
    //     Assured ID stops at startup. It adds no trust anchor: Assured ID is
    //     already a trusted root.
    if let Some(blob) = build_digicert_cross_signed_g4_wine_blob() {
        reg.push_str("[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\SystemCertificates\\CA\\Certificates\\A99D5B79E9F1CDA59CDAB6373169D5353F5874C6]\r\n");
        reg.push_str(&format!(
            "\"Blob\"=hex:{}\r\n\r\n",
            format_reg_hex_bytes(&blob)
        ));
    }

    // 4b. The same certificate as a trusted root, opt-in. The setting's name is
    //     kept for stored configs.
    let cert_key = "HKEY_CURRENT_USER\\Software\\Microsoft\\SystemCertificates\\Root\\Certificates\\A99D5B79E9F1CDA59CDAB6373169D5353F5874C6";
    if config.korean_account_support {
        if let Some(blob) = build_digicert_cross_signed_g4_wine_blob() {
            reg.push_str(&format!("[{cert_key}]\r\n"));
            reg.push_str(&format!(
                "\"Blob\"=hex:{}\r\n\r\n",
                format_reg_hex_bytes(&blob)
            ));
        }
    } else {
        reg.push_str(&format!("[-{cert_key}]\r\n\r\n"));
    }

    // 5. The .NET install root, for every prefix. The runtime ships Wine Mono
    //    unpacked rather than as the MSI that writes this key; without it
    //    mscoree finds no runtime directory, and .NET apps and MSIs with
    //    managed custom actions fail. Microsoft's own 64-bit .NET, where it is
    //    installed, keeps its root in Framework64.
    let has_framework64 = prefix_dir
        .join("drive_c/windows/Microsoft.NET/Framework64/v4.0.30319/clr.dll")
        .is_file();
    let root64 = if has_framework64 {
        "Framework64"
    } else {
        "Framework"
    };
    for (view, root) in [("", root64), ("Wow6432Node\\", "Framework")] {
        reg.push_str(&format!(
            "[HKEY_LOCAL_MACHINE\\Software\\{view}Microsoft\\.NETFramework]\r\n"
        ));
        reg.push_str(&format!(
            "\"InstallRoot\"=\"C:\\\\windows\\\\Microsoft.NET\\\\{root}\\\\\"\r\n\r\n"
        ));
    }

    // Forget a disk image Wine once saw on D:, so mountmgr.sys does not point
    // `<prefix>/dosdevices/d:` at it again.
    reg.push_str("[HKEY_LOCAL_MACHINE\\System\\MountedDevices]\r\n");
    reg.push_str("\"\\\\DosDevices\\\\D:\"=-\r\n\r\n");

    // 6. Windows' shell folders. InstallShield fails with E_UNEXPECTED when the
    //    desktop folder is missing.
    reg.push_str(
        "[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders]\r\n",
    );
    reg.push_str("\"AppData\"=\"C:\\\\users\\\\user\\\\AppData\\\\Roaming\"\r\n");
    reg.push_str("\"Desktop\"=\"C:\\\\users\\\\user\\\\Desktop\"\r\n");
    reg.push_str("\"Favorites\"=\"C:\\\\users\\\\user\\\\Favorites\"\r\n");
    reg.push_str("\"Local AppData\"=\"C:\\\\users\\\\user\\\\AppData\\\\Local\"\r\n");
    reg.push_str("\"My Music\"=\"C:\\\\users\\\\user\\\\Music\"\r\n");
    reg.push_str("\"My Pictures\"=\"C:\\\\users\\\\user\\\\Pictures\"\r\n");
    reg.push_str("\"My Video\"=\"C:\\\\users\\\\user\\\\Videos\"\r\n");
    reg.push_str("\"Personal\"=\"C:\\\\users\\\\user\\\\Documents\"\r\n");
    reg.push_str("\"Programs\"=\"C:\\\\users\\\\user\\\\AppData\\\\Roaming\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\"\r\n");
    reg.push_str("\"Start Menu\"=\"C:\\\\users\\\\user\\\\AppData\\\\Roaming\\\\Microsoft\\\\Windows\\\\Start Menu\"\r\n");
    reg.push_str("\"Startup\"=\"C:\\\\users\\\\user\\\\AppData\\\\Roaming\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\\\\StartUp\"\r\n");
    reg.push_str("\"Templates\"=\"C:\\\\users\\\\user\\\\AppData\\\\Roaming\\\\Microsoft\\\\Windows\\\\Templates\"\r\n\r\n");

    reg.push_str(
        "[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders]\r\n",
    );
    reg.push_str("\"AppData\"=\"%USERPROFILE%\\\\AppData\\\\Roaming\"\r\n");
    reg.push_str("\"Desktop\"=\"%USERPROFILE%\\\\Desktop\"\r\n");
    reg.push_str("\"Favorites\"=\"%USERPROFILE%\\\\Favorites\"\r\n");
    reg.push_str("\"Local AppData\"=\"%USERPROFILE%\\\\AppData\\\\Local\"\r\n");
    reg.push_str("\"My Music\"=\"%USERPROFILE%\\\\Music\"\r\n");
    reg.push_str("\"My Pictures\"=\"%USERPROFILE%\\\\Pictures\"\r\n");
    reg.push_str("\"My Video\"=\"%USERPROFILE%\\\\Videos\"\r\n");
    reg.push_str("\"Personal\"=\"%USERPROFILE%\\\\Documents\"\r\n");
    reg.push_str("\"Programs\"=\"%USERPROFILE%\\\\AppData\\\\Roaming\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\"\r\n");
    reg.push_str("\"Start Menu\"=\"%USERPROFILE%\\\\AppData\\\\Roaming\\\\Microsoft\\\\Windows\\\\Start Menu\"\r\n");
    reg.push_str("\"Startup\"=\"%USERPROFILE%\\\\AppData\\\\Roaming\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\\\\StartUp\"\r\n");
    reg.push_str("\"Templates\"=\"%USERPROFILE%\\\\AppData\\\\Roaming\\\\Microsoft\\\\Windows\\\\Templates\"\r\n\r\n");

    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders]\r\n",
    );
    reg.push_str("\"Common AppData\"=\"C:\\\\ProgramData\"\r\n");
    reg.push_str("\"Common Desktop\"=\"C:\\\\users\\\\Public\\\\Desktop\"\r\n");
    reg.push_str("\"Common Documents\"=\"C:\\\\users\\\\Public\\\\Documents\"\r\n");
    reg.push_str("\"Common Programs\"=\"C:\\\\ProgramData\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\"\r\n");
    reg.push_str(
        "\"Common Start Menu\"=\"C:\\\\ProgramData\\\\Microsoft\\\\Windows\\\\Start Menu\"\r\n",
    );
    reg.push_str("\"Common Startup\"=\"C:\\\\ProgramData\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\\\\StartUp\"\r\n");
    reg.push_str(
        "\"Common Templates\"=\"C:\\\\ProgramData\\\\Microsoft\\\\Windows\\\\Templates\"\r\n\r\n",
    );

    reg.push_str(
        "[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders]\r\n",
    );
    reg.push_str("\"Common AppData\"=\"%ProgramData%\"\r\n");
    reg.push_str("\"Common Desktop\"=\"%PUBLIC%\\\\Desktop\"\r\n");
    reg.push_str("\"Common Documents\"=\"%PUBLIC%\\\\Documents\"\r\n");
    reg.push_str("\"Common Programs\"=\"%ProgramData%\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\"\r\n");
    reg.push_str(
        "\"Common Start Menu\"=\"%ProgramData%\\\\Microsoft\\\\Windows\\\\Start Menu\"\r\n",
    );
    reg.push_str("\"Common Startup\"=\"%ProgramData%\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\\\\StartUp\"\r\n");
    reg.push_str(
        "\"Common Templates\"=\"%ProgramData%\\\\Microsoft\\\\Windows\\\\Templates\"\r\n\r\n",
    );

    reg.push_str("[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows NT\\CurrentVersion]\r\n");
    reg.push_str("\"RegisteredOwner\"=\"user\"\r\n");
    reg.push_str("\"RegisteredOrganization\"=\"\"\r\n\r\n");

    reg.push_str("[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion]\r\n");
    reg.push_str("\"RegisteredOwner\"=\"user\"\r\n");
    reg.push_str("\"RegisteredOrganization\"=\"\"\r\n\r\n");

    // 7. Append any custom registryPatches from <instanceDir>/compatibility-recipe.json
    if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
        if let Some(recipe) = read_compatibility_recipe(&inst_dir) {
            for patch in &recipe.registry_patches {
                let trimmed = patch.trim();
                if !trimmed.is_empty() {
                    let body = trimmed
                        .strip_prefix("Windows Registry Editor Version 5.00")
                        .or_else(|| trimmed.strip_prefix("REGEDIT4"))
                        .unwrap_or(trimmed)
                        .trim();
                    if !body.is_empty() {
                        let normalized_crlf = body.replace("\r\n", "\n").replace('\n', "\r\n");
                        reg.push_str(&normalized_crlf);
                        reg.push_str("\r\n\r\n");
                    }
                }
            }
        }
    }

    if config.private_known_folders {
        crate::known_folders::validate(prefix_dir, true)?;
        reg.push_str(&crate::known_folders::registry_import());
    }

    fs::write(
        &reg_path,
        compat_reg_fonts_for_script(
            reg,
            compat_font_script(prefix_dir, config, target_executables),
        ),
    )?;
    Ok(reg_path)
}

/// Which script's fonts stand in for Windows UI fonts in this prefix. An app
/// whose own locale is Chinese, Japanese or Korean gets that script's fonts
/// (a Japanese game on a Korean Mac must not draw its text in Malgun Gothic);
/// any other app follows the Mac's language, so the user's own text — file
/// names, chat — still renders.
pub(super) fn compat_font_script(
    prefix_dir: &Path,
    config: &ContainerConfig,
    target_executables: &[String],
) -> &'static str {
    let app_locale = resolve_container_windows_locale(prefix_dir, config, target_executables);
    cjk_script_of_locale(app_locale.locale_name).unwrap_or_else(detect_host_cjk_script)
}

/// The registry text names Malgun Gothic as its UI font. Gives each host its own,
/// and leaves non-CJK hosts on fonts that have their scripts.
pub(super) fn compat_reg_fonts_for_script(reg: String, host_script: &str) -> String {
    if host_script == "ko" {
        return reg;
    }
    let ui = primary_ui_font_for_script(host_script);
    let mut reg = reg.replace("=\"Malgun Gothic\"\r\n", &format!("=\"{ui}\"\r\n"));
    if host_script == "neutral" {
        reg = reg.replace("\"Fixedsys\"=\"GulimChe\"", "\"Fixedsys\"=\"Courier New\"");
    }
    reg.replace(&format!("\"{ui}\"=\"{ui}\"\r\n"), "")
}
