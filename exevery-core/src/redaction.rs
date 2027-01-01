//! The one redaction implementation for anything Exevery writes into a
//! diagnostics bundle, a support report or a live log view.
//!
//! Two layers run in a fixed order:
//!
//! 1. Exevery's own rules: macOS `/Users/<name>` paths, Wine
//!    `drive_c/users/*/Documents|Desktop` file names, license keys, Paddle
//!    `pdl_` tokens, `Authorization: Bearer`, presigned `X-Amz-*` parameters
//!    and JSON / `key=value` secrets. The app also relies on their placeholders
//!    (`/Users/<redacted>/`, `<REDACTED>`).
//! 2. Rules ported from Recall's `LogCleaner.swift` (Apache-2.0, Copyright 2026
//!    Joshua Asher Nelson, <https://github.com/AsherJN/recall>; see
//!    THIRD_PARTY_NOTICES.md section 6). They cover what Battle.net, game and
//!    Wine logs hold: the Mac's user name and computer name, a person's name in
//!    a device name ("Tom's AirPods Pro"), Battle.net account numbers and
//!    sign-in codes, Windows user SIDs, IPv6 and Bluetooth addresses, plus
//!    e-mail addresses, BattleTags and JWT-like tickets. They use Recall's
//!    typed placeholders (`[user]`, `[name]`, `[computer]`, `[email]`,
//!    `[ip-address]`, `[hardware-address]`, `[windows-user-id]`,
//!    `[account-id]`, `[battletag]`, `[removed]`), so a reader still knows what
//!    kind of thing was there.
//!
//! Recall's patterns use look-around, which the `regex` crate does not have;
//! here those conditions are checked by hand around each match. Public IPv4
//! addresses stay, as in Recall: game and CDN servers are what a connection
//! problem is about. Unlike Recall, this also removes LAN / link-local / CGNAT
//! addresses and any IPv4 written next to a key that says it is the player's
//! own (`client_ip`, `geoip`, ...), and matches host names on word boundaries,
//! so a three-letter computer name cannot take parts of ordinary words.
//!
//! Everything removed is counted per category so a bundle can say what it took
//! out (`index.json`, `Summary.txt`).

use regex::{Captures, Regex};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// What a redaction removed, as `index.json` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RedactionCategory {
    MacUserName,
    PersonName,
    ComputerName,
    AccountId,
    SignInCode,
    WindowsUserId,
    IpAddress,
    HardwareAddress,
    Email,
    BattleTag,
    Secret,
    PersonalFile,
}

impl RedactionCategory {
    pub const ALL: [RedactionCategory; 12] = [
        RedactionCategory::MacUserName,
        RedactionCategory::PersonName,
        RedactionCategory::ComputerName,
        RedactionCategory::AccountId,
        RedactionCategory::SignInCode,
        RedactionCategory::WindowsUserId,
        RedactionCategory::IpAddress,
        RedactionCategory::HardwareAddress,
        RedactionCategory::Email,
        RedactionCategory::BattleTag,
        RedactionCategory::Secret,
        RedactionCategory::PersonalFile,
    ];

    pub fn id(self) -> &'static str {
        match self {
            RedactionCategory::MacUserName => "mac_user_name",
            RedactionCategory::PersonName => "person_name",
            RedactionCategory::ComputerName => "computer_name",
            RedactionCategory::AccountId => "account_id",
            RedactionCategory::SignInCode => "sign_in_code",
            RedactionCategory::WindowsUserId => "windows_user_id",
            RedactionCategory::IpAddress => "ip_address",
            RedactionCategory::HardwareAddress => "hardware_address",
            RedactionCategory::Email => "email",
            RedactionCategory::BattleTag => "battletag",
            RedactionCategory::Secret => "secret",
            RedactionCategory::PersonalFile => "personal_file",
        }
    }

    /// How Summary.txt names it.
    pub fn title(self) -> &'static str {
        match self {
            RedactionCategory::MacUserName => "your Mac's user name",
            RedactionCategory::PersonName => "people's names",
            RedactionCategory::ComputerName => "your Mac's name",
            RedactionCategory::AccountId => "launcher account numbers",
            RedactionCategory::SignInCode => "sign-in codes and tickets",
            RedactionCategory::WindowsUserId => "Windows user IDs",
            RedactionCategory::IpAddress => "your own network addresses",
            RedactionCategory::HardwareAddress => "hardware addresses",
            RedactionCategory::Email => "email addresses",
            RedactionCategory::BattleTag => "BattleTags",
            RedactionCategory::Secret => "license keys, tokens and passwords",
            RedactionCategory::PersonalFile => "names of your personal files",
        }
    }
}

/// How many of each category were removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RedactionCounts(BTreeMap<RedactionCategory, usize>);

impl RedactionCounts {
    pub fn add(&mut self, category: RedactionCategory, n: usize) {
        if n > 0 {
            *self.0.entry(category).or_insert(0) += n;
        }
    }

    pub fn total(&self) -> usize {
        self.0.values().sum()
    }

    pub fn merge(&mut self, other: &RedactionCounts) {
        for (k, v) in &other.0 {
            self.add(*k, *v);
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (RedactionCategory, usize)> + '_ {
        self.0.iter().map(|(k, v)| (*k, *v))
    }

    /// `{"email": 2, ...}` keyed by [`RedactionCategory::id`].
    pub fn to_json(&self) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        for (k, v) in &self.0 {
            map.insert(k.id().to_string(), serde_json::json!(v));
        }
        serde_json::Value::Object(map)
    }
}

/// Whose details to look for.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub struct RedactionIdentity {
    pub user: String,
    pub full_name: String,
    pub hosts: Vec<String>,
    /// Launcher account numbers known to belong to this player (Battle.net's
    /// `Account/<id>` folders), removed wherever they appear.
    pub account_ids: Vec<String>,
}

/// Words that may be a user, computer or person name but are far more often
/// ordinary words in logs; they are never removed on their own. Recall's list
/// plus the launchers and components Exevery's logs name.
const COMMON_WORDS: &[&str] = &[
    "user",
    "users",
    "admin",
    "administrator",
    "guest",
    "test",
    "apple",
    "home",
    "player",
    "crossover",
    "library",
    "root",
    "runner",
    "steam",
    "steamuser",
    "wine",
    "metal",
    "battle",
    "battlenet",
    "epic",
    "game",
    "games",
    "exevery",
    "exevery",
    "shared",
    "public",
    "default",
    "system",
    "windows",
    "local",
    "localhost",
    "mac",
    "macbook",
    "macbook-pro",
    "macbook-air",
    "imac",
    "mac-mini",
    "mac-studio",
    "support",
    "logs",
    "staff",
    "nobody",
];

fn is_common_word(word: &str) -> bool {
    let lower = word.to_lowercase();
    COMMON_WORDS.contains(&lower.as_str())
}

impl RedactionIdentity {
    /// This Mac's user name, full name and computer names (cached by callers).
    pub fn this_host() -> Self {
        let mut identity = RedactionIdentity::default();
        #[cfg(unix)]
        unsafe {
            let pw = libc::getpwuid(libc::getuid());
            if !pw.is_null() {
                let name = (*pw).pw_name;
                if !name.is_null() {
                    identity.user = std::ffi::CStr::from_ptr(name)
                        .to_string_lossy()
                        .into_owned();
                }
                let gecos = (*pw).pw_gecos;
                if !gecos.is_null() {
                    let full = std::ffi::CStr::from_ptr(gecos)
                        .to_string_lossy()
                        .into_owned();
                    identity.full_name = full.split(',').next().unwrap_or("").trim().to_string();
                }
            }
        }
        if identity.user.is_empty() {
            identity.user = std::env::var("USER").unwrap_or_default();
        }
        let mut hosts: Vec<String> = Vec::new();
        #[cfg(unix)]
        {
            let mut buf = [0u8; 256];
            let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
            if rc == 0 {
                let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
                let name = String::from_utf8_lossy(&buf[..end]).into_owned();
                if let Some(short) = name.split('.').next() {
                    hosts.push(short.to_string());
                }
                hosts.push(name);
            }
        }
        #[cfg(target_os = "macos")]
        for key in ["ComputerName", "LocalHostName"] {
            if let Ok(out) = std::process::Command::new("/usr/sbin/scutil")
                .args(["--get", key])
                .output()
            {
                if out.status.success() {
                    hosts.push(String::from_utf8_lossy(&out.stdout).trim().to_string());
                }
            }
        }
        hosts.retain(|h| !h.is_empty());
        hosts.sort();
        hosts.dedup();
        identity.hosts = hosts;
        identity
    }
}

/// A compiled set of rules for one identity.
pub struct Redactor {
    computer_names: Vec<Regex>,
    user_name: Option<Regex>,
    name_parts: Vec<Regex>,
    account_ids: Vec<Regex>,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn char_before(text: &str, at: usize) -> Option<char> {
    text[..at].chars().next_back()
}

fn char_after(text: &str, at: usize) -> Option<char> {
    text[at..].chars().next()
}

/// Replaces every match of `re` for which `f` returns a replacement, counting
/// the replacements into `category`. When `f` turns a match down (Recall's
/// look-behind / look-ahead conditions), the search resumes one character
/// after where that match began, so a shorter match inside it is still found —
/// as a real look-behind would.
fn replace_counted(
    text: &str,
    re: &Regex,
    category: RedactionCategory,
    counts: &mut RedactionCounts,
    mut f: impl FnMut(&Captures, &str) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut pos = 0;
    let mut n = 0;
    while pos <= text.len() {
        let Some(caps) = re.captures_at(text, pos) else {
            break;
        };
        let m = caps.get(0).expect("group 0");
        let step = text[m.start()..].chars().next().map_or(1, char::len_utf8);
        match f(&caps, text) {
            Some(rep) if m.end() > m.start() => {
                out.push_str(&text[last..m.start()]);
                out.push_str(&rep);
                last = m.end();
                pos = m.end();
                n += 1;
            }
            _ => pos = m.start() + step,
        }
    }
    if n == 0 {
        return text.to_string();
    }
    out.push_str(&text[last..]);
    counts.add(category, n);
    out
}

fn group<'t>(caps: &Captures<'t>, i: usize) -> &'t str {
    caps.get(i).map(|m| m.as_str()).unwrap_or("")
}

struct StaticRules {
    json_sign_in: Regex,
    kv_sign_in: Regex,
    bearer: Regex,
    jwt: Regex,
    ticket: Regex,
    email: Regex,
    windows_user_path: Regex,
    possessive_name: Regex,
    han_possessive: Regex,
    hangul_possessive: Regex,
    kana_possessive: Regex,
    labelled_account_id: Regex,
    battlenet_entity_id: Regex,
    account_folder: Regex,
    sid: Regex,
    hardware_address: Regex,
    ipv6: Regex,
    ipv4: Regex,
    battletag: Regex,
}

fn static_rules() -> &'static StaticRules {
    static RULES: OnceLock<StaticRules> = OnceLock::new();
    RULES.get_or_init(|| {
        let re = |p: &str| Regex::new(p).unwrap_or_else(|e| panic!("bad redaction pattern {p}: {e}"));
        StaticRules {
            json_sign_in: re(
                r#"(?i)("(?:authorization|session|token|access_token|refresh_token|id_token|auth_token|session_key|ticket|password|secret|cookie|handoff_code|code_verifier)"\s*:\s*")([^"]*)(")"#,
            ),
            kv_sign_in: re(
                r#"(?i)\b((?:access_|refresh_|id_|auth_)?token|ticket|password|secret|authorization|session_?key|handoff(?:_code)?|code_verifier)(=)([^\s&"',;]{6,})"#,
            ),
            bearer: re(r"(?i)\b(Bearer\x20+)[A-Za-z0-9._~+/-]+=*"),
            jwt: re(r"eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}(?:\.[A-Za-z0-9_-]+)?"),
            ticket: re(r"\b[A-Z]{2}-[0-9a-f]{32}-[0-9]{6,}\b"),
            email: re(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}"),
            windows_user_path: re(
                r#"(?i)(\\{1,2}users\\{1,2}|drive_c/users/)([^\\/"'\s<>:*?|,;)\]}\[]+)"#,
            ),
            possessive_name: re(
                r"(\p{Lu}[\p{Ll}\p{M}.-]*(?:[\x20\x{00A0}]\p{Lu}[\p{Ll}\p{M}.-]*){0,2})(['’]s)",
            ),
            han_possessive: re(r"\p{Han}{1,6}(的)"),
            hangul_possessive: re(r"\p{Hangul}{1,6}(의)"),
            kana_possessive: re(r"[\p{Han}\p{Katakana}\p{Hiragana}]{1,8}(の)"),
            labelled_account_id: re(r"(?i)(account[\x20_]?id[\x20:=]+)([0-9]{5,})"),
            battlenet_entity_id: re(r"\b[0-9]:[0-9]{1,10}:[0-9a-f]{6,16}\b"),
            account_folder: re(r"(?i)(\b(?:Account|BrowserCaches)[\\/]{1,2})([0-9]{5,})"),
            sid: re(r"S-1-5-21(?:-[0-9]+){3,4}"),
            hardware_address: re(r"(?i)(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}"),
            ipv6: re(
                r"(?i)(?:(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}|(?:[0-9a-f]{1,4}:){0,6}[0-9a-f]{0,4}::(?:[0-9a-f]{1,4}:){0,6}[0-9a-f]{0,4})(?:%[0-9a-z]+)?",
            ),
            ipv4: re(r"\b([0-9]{1,3})\.([0-9]{1,3})\.([0-9]{1,3})\.([0-9]{1,3})\b"),
            battletag: re(r"\p{L}[\p{L}\p{N}]{2,11}#[0-9]{4,6}"),
        }
    })
}

/// Device names Apple gives, after which a possessive in Chinese, Korean or
/// Japanese is a person's name ("小明的 AirPods").
const APPLE_DEVICES: &[&str] = &[
    "AirPods", "iPhone", "iPad", "MacBook", "iMac", "Mac", "Beats", "HomePod", "Apple",
];

/// Companies' own names stay ("Example Game's Video settings").
const COMPANIES: &[&str] = &[
    "Apple",
    "Blizzard",
    "Overwatch",
    "Battle.net",
    "Recall",
    "Wine",
    "Microsoft",
    "NVIDIA",
    "Windows",
    "Mac",
    "Logitech",
    "Razer",
    "Sony",
    "Xbox",
    "Steam",
    "Valve",
    "Epic",
    "Exevery",
    "Exevery",
    "Ubisoft",
    "Nexon",
    "Riot",
    "Google",
    "Intel",
    "Metal",
];

/// Keys after which an IPv4 address is the player's own.
const OWN_ADDRESS_KEYS: &[&str] = &[
    "client_ip",
    "clientip",
    "client ip",
    "public_ip",
    "publicip",
    "public ip",
    "external_ip",
    "externalip",
    "wan_ip",
    "my_ip",
    "your ip",
    "remote_addr",
    "x-forwarded-for",
    "x-real-ip",
    "geoip",
];

fn is_private_ipv4(o: [u8; 4]) -> bool {
    matches!(o, [10, ..] | [192, 168, ..] | [169, 254, ..])
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        || (o[0] == 100 && (64..=127).contains(&o[1]))
}

impl Redactor {
    pub fn new(identity: &RedactionIdentity) -> Self {
        let mut hosts: Vec<&String> = identity
            .hosts
            .iter()
            .filter(|h| h.chars().count() >= 4 && !is_common_word(h))
            .collect();
        hosts.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        hosts.dedup();
        let computer_names = hosts
            .iter()
            .filter_map(|h| Regex::new(&format!("(?i){}", regex::escape(h))).ok())
            .collect();
        let user = identity.user.trim();
        let user_name = (user.chars().count() >= 4 && !is_common_word(user))
            .then(|| Regex::new(&regex::escape(user)).ok())
            .flatten();
        let mut parts: Vec<&str> = identity
            .full_name
            .split([' ', ','])
            .map(str::trim)
            .filter(|p| p.chars().count() >= 3 && !is_common_word(p))
            .collect();
        parts.sort();
        parts.dedup();
        let name_parts = parts
            .iter()
            .filter_map(|p| Regex::new(&regex::escape(p)).ok())
            .collect();
        let mut ids: Vec<&str> = identity
            .account_ids
            .iter()
            .map(|s| s.trim())
            .filter(|s| s.len() >= 5 && s.chars().all(|c| c.is_ascii_digit()))
            .collect();
        ids.sort();
        ids.dedup();
        let account_ids = ids
            .iter()
            .filter_map(|id| Regex::new(&regex::escape(id)).ok())
            .collect();
        Redactor {
            computer_names,
            user_name,
            name_parts,
            account_ids,
        }
    }

    /// The text with everything personal or secret replaced, counted into `counts`.
    pub fn clean(&self, input: &str, counts: &mut RedactionCounts) -> String {
        let mut text = pattern_rules(input, counts);
        text = self.recall_rules(&text, counts);
        text
    }

    fn recall_rules(&self, input: &str, counts: &mut RedactionCounts) -> String {
        use RedactionCategory as C;
        let r = static_rules();
        let already = |v: &str| v.starts_with("<REDACTED>") || v.starts_with("[removed]");
        // Sign-in codes first, so nothing else changes them halfway.
        let mut t = replace_counted(input, &r.json_sign_in, C::SignInCode, counts, |c, _| {
            let v = group(c, 2);
            (!v.is_empty() && !already(v))
                .then(|| format!("{}[removed]{}", group(c, 1), group(c, 3)))
        });
        t = replace_counted(&t, &r.kv_sign_in, C::SignInCode, counts, |c, _| {
            (!already(group(c, 3))).then(|| format!("{}{}[removed]", group(c, 1), group(c, 2)))
        });
        t = replace_counted(&t, &r.bearer, C::SignInCode, counts, |c, _| {
            Some(format!("{}[removed]", group(c, 1)))
        });
        t = replace_counted(&t, &r.jwt, C::SignInCode, counts, |_, _| {
            Some("[removed]".into())
        });
        t = replace_counted(&t, &r.ticket, C::SignInCode, counts, |_, _| {
            Some("[removed]".into())
        });
        // Whole email addresses before the names they may hold.
        if t.contains('@') {
            t = replace_counted(&t, &r.email, C::Email, counts, |_, _| {
                Some("[email]".into())
            });
        }
        // The Mac's names: its computer name before people's names, since it usually holds one.
        for re in &self.computer_names {
            t = replace_counted(&t, re, C::ComputerName, counts, |c, s| {
                let m = c.get(0)?;
                let bounded = !char_before(s, m.start()).is_some_and(is_word_char)
                    && !char_after(s, m.end()).is_some_and(is_word_char);
                bounded.then(|| "[computer]".into())
            });
        }
        // `Z:\Users\<name>\`, `C:\users\<name>\` and `drive_c/users/<name>/`:
        // in the host-metal runtime Wine's user is the Mac's user.
        t = replace_counted(&t, &r.windows_user_path, C::MacUserName, counts, |c, _| {
            let name = group(c, 2);
            let lower = name.to_ascii_lowercase();
            (lower != "public" && lower != "default" && lower != "all users")
                .then(|| format!("{}<redacted>", group(c, 1)))
        });
        // Elsewhere only a name that isn't an everyday word.
        if let Some(re) = &self.user_name {
            t = replace_counted(&t, re, C::MacUserName, counts, |c, s| {
                let m = c.get(0)?;
                let ok_before = !char_before(s, m.start())
                    .is_some_and(|ch| is_word_char(ch) || ch == '.' || ch == '-');
                let ok_after =
                    !char_after(s, m.end()).is_some_and(|ch| is_word_char(ch) || ch == '-');
                (ok_before && ok_after).then(|| "[user]".into())
            });
        }
        // "Tom Smith's AirPods Pro": whoever's name a device carries, before the
        // account's own name (which may be part of it). Companies' own names stay.
        if t.contains("s ") || t.contains("s\u{00A0}") {
            t = replace_counted(&t, &r.possessive_name, C::PersonName, counts, |c, s| {
                let m = c.get(0)?;
                if char_before(s, m.start()).is_some_and(|ch| is_word_char(ch) || ch == '[') {
                    return None;
                }
                let rest = &s[m.end()..];
                let after_space = rest.trim_start_matches([' ', '\u{00A0}']);
                if after_space.len() == rest.len() {
                    return None;
                }
                let mut chars = after_space.chars();
                let next_ok = match chars.next() {
                    Some(ch) if ch.is_uppercase() => true,
                    Some('i') => chars.next().is_some_and(|ch| ch.is_ascii_uppercase()),
                    _ => false,
                };
                let name = group(c, 1);
                (next_ok && !COMPANIES.contains(&name)).then(|| format!("[name]{}", group(c, 2)))
            });
        }
        for re in &self.name_parts {
            t = replace_counted(&t, re, C::PersonName, counts, |c, s| {
                let m = c.get(0)?;
                let bounded = !char_before(s, m.start())
                    .is_some_and(|ch| is_word_char(ch) || ch == '-')
                    && !char_after(s, m.end()).is_some_and(|ch| is_word_char(ch) || ch == '-');
                bounded.then(|| "[name]".into())
            });
        }
        for (re, marker) in [
            (&r.han_possessive, '的'),
            (&r.hangul_possessive, '의'),
            (&r.kana_possessive, 'の'),
        ] {
            if !t.contains(marker) {
                continue;
            }
            t = replace_counted(&t, re, C::PersonName, counts, |c, s| {
                let m = c.get(0)?;
                let rest = &s[m.end()..];
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                APPLE_DEVICES
                    .iter()
                    .any(|d| rest.starts_with(d))
                    .then(|| format!("[name]{}", group(c, 1)))
            });
        }
        // Launcher account numbers: as crash reports label them, as Battle.net's
        // client names an account (1:0:3a9882ed), in Battle.net's folders, and
        // wherever a known one appears.
        t = replace_counted(&t, &r.labelled_account_id, C::AccountId, counts, |c, _| {
            Some(format!("{}[account-id]", group(c, 1)))
        });
        // Battle.net's account (`1:0:3a9882ed`) and game-account (`2:300417070:1bf0169`) ids.
        t = replace_counted(&t, &r.battlenet_entity_id, C::AccountId, counts, |_, _| {
            Some("[account-id]".into())
        });
        t = replace_counted(&t, &r.account_folder, C::AccountId, counts, |c, _| {
            Some(format!("{}[account-id]", group(c, 1)))
        });
        for re in &self.account_ids {
            t = replace_counted(&t, re, C::AccountId, counts, |c, s| {
                let m = c.get(0)?;
                let bounded = !char_before(s, m.start()).is_some_and(|ch| ch.is_ascii_digit())
                    && !char_after(s, m.end()).is_some_and(|ch| ch.is_ascii_digit());
                bounded.then(|| "[account-id]".into())
            });
        }
        if t.contains("S-1-5-21") {
            t = replace_counted(&t, &r.sid, C::WindowsUserId, counts, |_, _| {
                Some("[windows-user-id]".into())
            });
        }
        t = replace_counted(
            &t,
            &r.hardware_address,
            C::HardwareAddress,
            counts,
            |c, s| {
                let m = c.get(0)?;
                let hexish = |ch: char| ch.is_ascii_hexdigit() || ch == ':';
                (!char_before(s, m.start()).is_some_and(hexish)
                    && !char_after(s, m.end()).is_some_and(hexish))
                .then(|| "[hardware-address]".into())
            },
        );
        // IPv6 written out in full or shortened with ::. Loopback stays, and
        // C++'s a::b isn't one (three groups and a digit at least).
        if t.contains(':') {
            t = replace_counted(&t, &r.ipv6, C::IpAddress, counts, |c, s| {
                let m = c.get(0)?;
                let edge = |ch: char| ch.is_ascii_alphanumeric() || ch == ':';
                if char_before(s, m.start()).is_some_and(edge)
                    || char_after(s, m.end()).is_some_and(edge)
                {
                    return None;
                }
                let address = m.as_str();
                let groups = address.split(':').filter(|g| !g.is_empty()).count();
                let keep = address == "::"
                    || address == "::1"
                    || groups < 3
                    || !address.chars().any(|ch| ch.is_ascii_digit());
                (!keep).then(|| "[ip-address]".into())
            });
        }
        // IPv4: servers stay; the player's LAN address and any address a log
        // labels as the player's own go.
        t = replace_counted(&t, &r.ipv4, C::IpAddress, counts, |c, s| {
            let m = c.get(0)?;
            if char_before(s, m.start()).is_some_and(|ch| ch == '.' || ch.is_ascii_digit()) {
                return None;
            }
            let rest = &s[m.end()..];
            if rest.starts_with('.') && rest[1..].starts_with(|ch: char| ch.is_ascii_digit()) {
                return None;
            }
            let mut octets = [0u8; 4];
            for (i, slot) in octets.iter_mut().enumerate() {
                *slot = group(c, i + 1).parse::<u8>().ok()?;
            }
            let line_start = s[..m.start()].rfind('\n').map(|p| p + 1).unwrap_or(0);
            let before = s[line_start..m.start()].to_ascii_lowercase();
            if OWN_ADDRESS_KEYS.iter().any(|k| before.contains(k)) {
                return Some("[ip-address]".into());
            }
            // `"required_os_version": "10.0.0.0"` is a version, and a `.0`
            // network address names no machine.
            let version_like =
                before.contains("version") || before.ends_with('v') || octets[3] == 0;
            (is_private_ipv4(octets) && !version_like).then(|| "[ip-address]".into())
        });
        if t.contains('#') {
            t = replace_counted(&t, &r.battletag, C::BattleTag, counts, |c, s| {
                let m = c.get(0)?;
                let before_ok = match char_before(s, m.start()) {
                    None => true,
                    Some(ch) => ch.is_whitespace() || "\"'=(:,[".contains(ch),
                };
                let after_ok = match char_after(s, m.end()) {
                    None => true,
                    Some(ch) => ch.is_whitespace() || "\"'),].;:".contains(ch),
                };
                (before_ok && after_ok).then(|| "[battletag]".into())
            });
        }
        t
    }
}

/// The redactor for this Mac, compiled once.
pub fn this_host_redactor() -> &'static Redactor {
    static REDACTOR: OnceLock<Redactor> = OnceLock::new();
    REDACTOR.get_or_init(|| Redactor::new(&RedactionIdentity::this_host()))
}

/// Preserve argument boundaries for comparisons. An unrecognized value can be
/// a short-lived credential even when none of the log patterns match it.
fn argument_summary(redactor: &Redactor, args: &[serde_json::Value]) -> serde_json::Value {
    use serde_json::json;
    if args.len() > 256 || args.iter().any(|a| !a.is_string()) {
        return json!({"error":"invalid_arguments"});
    }
    let mut positional = false;
    let mut result = Vec::new();
    for arg in args {
        let raw = arg.as_str().unwrap();
        let (key, value) = raw
            .split_once('=')
            .map_or((raw, None), |(k, v)| (k, Some(v)));
        let name = key.trim_start_matches('-');
        let mut counts = RedactionCounts::default();
        let option = !positional
            && key.starts_with('-')
            && key.len() <= 48
            && name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            && redactor.clean(key, &mut counts) == key;
        if !positional && raw == "--" {
            positional = true;
            result.push(json!({"kind":"separator"}));
        } else if option {
            let mut row = json!({"kind":"option","name":key});
            row["state"] = match value {
                None => json!("flag"),
                Some("") => json!("empty"),
                Some(v)
                    if matches!(
                        (name, v),
                        (
                            "log-level",
                            "off" | "error" | "warn" | "info" | "debug" | "trace"
                        ) | ("window-mode", "windowed" | "fullscreen" | "borderless")
                    ) && redactor.clean(raw, &mut counts) == raw =>
                {
                    row["value"] = json!(v);
                    json!("value")
                }
                _ => json!("redacted"),
            };
            result.push(row);
        } else {
            result.push(
                json!({"kind":"positional","state":if raw.is_empty() {"empty"} else {"redacted"}}),
            );
        }
    }
    json!({"arguments":result})
}

/// `exevery-core redact`: the shell's way to use these rules instead of a copy.
///
/// One request per stdin line, `{"text": "..."}`, answered by one stdout line,
/// `{"text": "...", "counts": {...}}`, flushed at once, so the shell can keep a
/// single process open and send it every string it redacts — a process per
/// string would cost two `scutil` runs each. A line that is not a request is
/// answered with `{"error": "..."}` so the two sides never fall out of step.
/// Ends at end of input.
pub fn cmd_redact_stdio(identity: Option<RedactionIdentity>) -> anyhow::Result<()> {
    use std::io::{BufRead, Write};
    let owned;
    let redactor = match identity {
        Some(identity) => {
            owned = Redactor::new(&identity);
            &owned
        }
        None => this_host_redactor(),
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<serde_json::Value>(&line) {
            Ok(serde_json::Value::Object(map)) if map.contains_key("arguments") => {
                match map["arguments"].as_array() {
                    Some(args) => argument_summary(redactor, args),
                    None => serde_json::json!({"error":"invalid_arguments"}),
                }
            }
            Ok(serde_json::Value::Object(map)) => match map.get("text") {
                Some(serde_json::Value::String(text)) => {
                    let mut counts = RedactionCounts::default();
                    let cleaned = redactor.clean(text, &mut counts);
                    serde_json::json!({ "text": cleaned, "counts": counts.to_json() })
                }
                _ => serde_json::json!({ "error": "request needs a string \"text\"" }),
            },
            Ok(_) => serde_json::json!({ "error": "request must be a JSON object" }),
            Err(e) => serde_json::json!({ "error": format!("malformed request: {e}") }),
        };
        serde_json::to_writer(&mut out, &reply)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}

fn count_occurrences(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

/// Exevery's own rules, each step counted by how many placeholders it added.
fn pattern_rules(input: &str, counts: &mut RedactionCounts) -> String {
    use RedactionCategory as C;
    let mut step = |text: String, f: fn(&str) -> String, marker: &str, category: C| {
        let before = count_occurrences(&text, marker);
        let out = f(&text);
        let after = count_occurrences(&out, marker);
        counts.add(category, after.saturating_sub(before));
        out
    };
    let mut t = step(
        input.to_string(),
        redact_macos_users_paths,
        "/Users/<redacted>",
        C::MacUserName,
    );
    t = step(
        t,
        redact_drive_c_personal_paths,
        "drive_c/users/<redacted>/",
        C::PersonalFile,
    );
    t = step(t, redact_redeem_codes, "<REDACTED>", C::Secret);
    t = step(t, redact_prefixed_tokens, "<REDACTED>", C::Secret);
    t = step(t, redact_app_auth_callback, "<REDACTED>", C::Secret);
    t = step(
        t,
        redact_bearer_and_presigned_params,
        "<REDACTED>",
        C::Secret,
    );
    step(t, redact_secret_key_values, "<REDACTED>", C::Secret)
}

/// Collapses runs of three or more lines that differ only in Wine's
/// `<time>:<pid>:<tid>:` prefix into the first line plus
/// `[exevery:repeated count=N last="<prefix>"]`. Returns the text and how many
/// lines were folded away. (Recall's `LogBundle.collapse`.)
pub fn collapse_repeated_lines(text: &str) -> (String, usize) {
    static PREFIX: OnceLock<Regex> = OnceLock::new();
    let prefix_re =
        PREFIX.get_or_init(|| Regex::new(r"^(?:[0-9]+\.[0-9]{3}:)?(?:[0-9a-f]{4}:){1,2}").unwrap());
    let split = |line: &str| -> (usize, usize) {
        let head = prefix_re.find(line).map(|m| m.end()).unwrap_or(0);
        (head, line.len())
    };
    let mut out: Vec<String> = Vec::new();
    let mut removed = 0usize;
    let mut body: Option<String> = None;
    let mut count = 0usize;
    let mut last_line = String::new();
    let mut last_prefix = String::new();
    let flush = |out: &mut Vec<String>,
                 count: &mut usize,
                 removed: &mut usize,
                 last_line: &str,
                 last_prefix: &str| {
        if *count >= 2 {
            out.push(format!(
                "[exevery:repeated count={} last=\"{}\"]",
                *count, last_prefix
            ));
            *removed += *count;
        } else if *count == 1 {
            out.push(last_line.to_string());
        }
        *count = 0;
    };
    for line in text.split('\n') {
        let (head, _) = split(line);
        let this_body = &line[head..];
        if let Some(b) = &body {
            if !b.is_empty() && b == this_body {
                count += 1;
                last_line = line.to_string();
                last_prefix = line[..head].to_string();
                continue;
            }
        }
        flush(&mut out, &mut count, &mut removed, &last_line, &last_prefix);
        out.push(line.to_string());
        body = Some(this_body.to_string());
    }
    flush(&mut out, &mut count, &mut removed, &last_line, &last_prefix);
    (out.join("\n"), removed)
}

fn is_token_boundary(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '"' | '\'' | ',' | ';' | ')' | ']' | '}' | '>' | '&' | '\\' | '/'
        )
}

fn redact_macos_users_paths(input: &str) -> String {
    let needle = "/Users/";
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(needle) {
        out.push_str(&rest[..pos]);
        out.push_str(needle);
        let after = &rest[pos + needle.len()..];
        if after.starts_with("<redacted>") {
            out.push_str("<redacted>");
            rest = &after["<redacted>".len()..];
            continue;
        }
        let end = after
            .find(|c: char| is_token_boundary(c))
            .unwrap_or(after.len());
        let user_seg = &after[..end];
        if !user_seg.is_empty() {
            out.push_str("<redacted>");
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn redact_drive_c_personal_paths(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        let rem = &input[i..];
        let lower_prefix = rem.get(..14).map(|s| s.to_ascii_lowercase());
        if lower_prefix.as_deref() == Some("drive_c/users/") {
            let after_users = &rem[14..];
            if let Some(slash_pos) = after_users.find('/') {
                let after_user = &after_users[slash_pos + 1..];
                let after_user_lower = after_user.to_ascii_lowercase();
                let matched_folder = if after_user_lower.starts_with("documents") {
                    Some(("Documents", "documents".len()))
                } else if after_user_lower.starts_with("desktop") {
                    Some(("Desktop", "desktop".len()))
                } else {
                    None
                };
                if let Some((canonical_folder, folder_len)) = matched_folder {
                    let tail = &after_user[folder_len..];
                    if tail.is_empty()
                        || tail.starts_with('/')
                        || is_token_boundary(tail.chars().next().unwrap())
                    {
                        let stop = tail
                            .find(|c: char| {
                                c.is_whitespace()
                                    || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}')
                            })
                            .unwrap_or(tail.len());
                        out.push_str("drive_c/users/<redacted>/");
                        out.push_str(canonical_folder);
                        if stop > 0 {
                            out.push_str("/<redacted>");
                        }
                        i += 14 + slash_pos + 1 + folder_len + stop;
                        continue;
                    }
                }
            }
        }
        let ch = rem.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Redeem codes as people type them: `EXEV` then four groups of four, in any
/// case, joined by hyphens, spaces or nothing.
fn redact_redeem_codes(input: &str) -> String {
    static CODE: OnceLock<Regex> = OnceLock::new();
    let re = CODE.get_or_init(|| {
        Regex::new(r"(?i)\bexev[-\x20]?[0-9a-z]{4}(?:[-\x20]?[0-9a-z]{4}){3}\b").unwrap()
    });
    re.replace_all(input, "EXEV-<REDACTED>").into_owned()
}

/// The app sign-in callback (`exevery-auth://callback?code=…&state=…`) carries
/// a one-time code; its whole query goes.
fn redact_app_auth_callback(input: &str) -> String {
    static CALLBACK: OnceLock<Regex> = OnceLock::new();
    let re = CALLBACK
        .get_or_init(|| Regex::new(r#"(?i)(exevery-auth://callback\?)[^\s"'<>]+"#).unwrap());
    re.replace_all(input, "${1}<REDACTED>").into_owned()
}

fn redact_prefixed_tokens(input: &str) -> String {
    let mut current = input.to_string();
    for (prefix, replacement) in [
        ("EXEVERY-", "EXEVERY-<REDACTED>"),
        ("EXEV-", "EXEV-<REDACTED>"),
        ("pdl_", "pdl_<REDACTED>"),
    ] {
        let mut next = String::with_capacity(current.len());
        let mut rest = current.as_str();
        while let Some(pos) = rest.find(prefix) {
            next.push_str(&rest[..pos]);
            let after = &rest[pos + prefix.len()..];
            if after.starts_with("<REDACTED>") {
                next.push_str(prefix);
                next.push_str("<REDACTED>");
                rest = &after["<REDACTED>".len()..];
                continue;
            }
            let token_len = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .unwrap_or(after.len());
            if token_len > 0 {
                next.push_str(replacement);
                rest = &after[token_len..];
            } else {
                next.push_str(prefix);
                rest = after;
            }
        }
        next.push_str(rest);
        current = next;
    }
    current
}

fn redact_bearer_and_presigned_params(input: &str) -> String {
    let mut current = redact_case_insensitive_bearer(input);
    for (param, redacted_val) in [
        ("X-Amz-Signature=", "X-Amz-Signature=<REDACTED>"),
        ("X-Amz-Credential=", "X-Amz-Credential=<REDACTED>"),
        ("X-Amz-Security-Token=", "X-Amz-Security-Token=<REDACTED>"),
    ] {
        current = redact_query_param_case_insensitive(&current, param, redacted_val);
    }
    current
}

fn redact_case_insensitive_bearer(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let needle = "authorization:";
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(rel) = lower[cursor..].find(needle) {
        let start = cursor + rel;
        out.push_str(&input[cursor..start]);
        let after_colon = start + needle.len();
        // Any whitespace, newlines included: `Authorization:\n  Bearer x` is
        // how folded headers log.
        let ws_len: usize = input[after_colon..]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(|c| c.len_utf8())
            .sum();
        let bearer_start = after_colon + ws_len;
        if lower[bearer_start..].starts_with("bearer") {
            let after_bearer = bearer_start + "bearer".len();
            let ws2_len: usize = input[after_bearer..]
                .chars()
                .take_while(|c| c.is_whitespace())
                .map(|c| c.len_utf8())
                .sum();
            if ws2_len > 0 {
                let tok_start = after_bearer + ws2_len;
                let tok_len = input[tok_start..]
                    .find(|c: char| {
                        c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}')
                    })
                    .unwrap_or(input.len() - tok_start);
                out.push_str("Authorization: Bearer <REDACTED>");
                cursor = tok_start + tok_len;
                continue;
            }
        }
        out.push_str(&input[start..after_colon]);
        cursor = after_colon;
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_query_param_case_insensitive(input: &str, param: &str, replacement: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let needle = param.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(rel) = lower[cursor..].find(&needle) {
        let start = cursor + rel;
        out.push_str(&input[cursor..start]);
        let val_start = start + param.len();
        let val_len = input[val_start..]
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ',' | ';' | ')' | ']' | '}')
            })
            .unwrap_or(input.len() - val_start);
        out.push_str(replacement);
        cursor = val_start + val_len;
    }
    out.push_str(&input[cursor..]);
    out
}

fn is_sensitive_key_name(key: &str) -> bool {
    let lower = key.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.starts_with('-')
        && matches!(
            lower.trim_start_matches('-'),
            "sid" | "sessionid" | "userid" | "mainuserid" | "subuserid" | "presenceid"
        )
    {
        return true;
    }
    matches!(
        lower.as_str(),
        "license_key"
            | "signature_hex"
            | "payload_base64"
            | "api_key"
            | "apikey"
            | "secret"
            | "token"
            | "password"
            | "entitlement.signed.json"
    ) || lower.contains("license_key")
        || lower.contains("signature_hex")
        || lower.contains("payload_base64")
        || lower.contains("api_key")
        || lower.contains("secret")
        || lower.contains("token")
        || lower.contains("password")
        || lower.contains("entitlement.signed.json")
}

fn redact_secret_key_values(input: &str) -> String {
    let step_json = redact_json_string_secrets(input);
    redact_inline_kv_secrets(&step_json)
}

fn redact_json_string_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut idx = 0;
    while idx < chars.len() {
        let (byte_pos, ch) = chars[idx];
        if ch == '"' {
            // Try to parse a JSON string token `"key"`
            let mut end_idx = idx + 1;
            let mut escaped = false;
            while end_idx < chars.len() {
                let c = chars[end_idx].1;
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    break;
                }
                end_idx += 1;
            }
            if end_idx < chars.len() {
                let key_str = &input[byte_pos + 1..chars[end_idx].0];
                // Check if followed by optional whitespace + ':' + optional whitespace + '"'
                let mut look = end_idx + 1;
                while look < chars.len() && chars[look].1.is_whitespace() {
                    look += 1;
                }
                if look < chars.len() && chars[look].1 == ':' {
                    look += 1;
                    while look < chars.len() && chars[look].1.is_whitespace() {
                        look += 1;
                    }
                    if look < chars.len() && chars[look].1 == '"' && is_sensitive_key_name(key_str)
                    {
                        // Find closing quote of value string
                        let val_open_byte = chars[look].0;
                        let mut val_end = look + 1;
                        let mut val_esc = false;
                        while val_end < chars.len() {
                            let vc = chars[val_end].1;
                            if val_esc {
                                val_esc = false;
                            } else if vc == '\\' {
                                val_esc = true;
                            } else if vc == '"' {
                                break;
                            }
                            val_end += 1;
                        }
                        if val_end < chars.len() {
                            out.push_str(&input[byte_pos..=val_open_byte]);
                            out.push_str("<REDACTED>\"");
                            idx = val_end + 1;
                            continue;
                        }
                    }
                }
            }
        }
        out.push(ch);
        idx += 1;
    }
    out
}

fn redact_inline_kv_secrets(input: &str) -> String {
    let mut out_lines = Vec::new();
    for line in input.split('\n') {
        out_lines.push(redact_line_kv_secrets(line));
    }
    out_lines.join("\n")
}

fn redact_line_kv_secrets(line: &str) -> String {
    // JSON property lines are not skipped: a secret can also be inside a value,
    // as in `"message": "login password=hunter2"`.
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    while !rest.is_empty() {
        // Find next '=' or ':'
        let Some(sep_pos) = rest.find(|c: char| c == '=' || c == ':') else {
            result.push_str(rest);
            break;
        };
        let sep_char = rest[sep_pos..].chars().next().unwrap();
        // Extract the identifier right before `sep_pos`, past any blanks, so
        // `password = hunter2` counts as well as `password=hunter2`.
        let before = rest[..sep_pos].trim_end_matches([' ', '\t']);
        // The boundary character can be wider than one byte (`설치 완료: ...`).
        let key_start = before
            .char_indices()
            .rev()
            .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == '.'))
            .map(|(p, c)| p + c.len_utf8())
            .unwrap_or(0);
        let key_candidate = &before[key_start..];
        let after_sep = &rest[sep_pos + sep_char.len_utf8()..];
        // Avoid matching URL schemes like http:// or https:// or file://
        if sep_char == ':' && after_sep.starts_with("//") {
            result.push_str(&rest[..sep_pos + 3]);
            rest = &after_sep[2..];
            continue;
        }
        if is_sensitive_key_name(key_candidate) {
            result.push_str(&rest[..sep_pos + sep_char.len_utf8()]);
            let ws_len: usize = after_sep
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .map(|c| c.len_utf8())
                .sum();
            result.push_str(&after_sep[..ws_len]);
            let val_rest = &after_sep[ws_len..];
            // Launchers commonly log switches as -key:"value". Consume the
            // whole value, even if a log line ends halfway through a quote.
            if let Some(quote @ ('"' | '\'')) = val_rest.chars().next() {
                let mut escaped = false;
                let end = val_rest[1..].find(|ch| {
                    let closes = ch == quote && !escaped;
                    escaped = ch == '\\' && !escaped;
                    closes
                });
                result.push(quote);
                if end != Some(0) {
                    result.push_str("<REDACTED>");
                }
                let Some(end) = end else { break };
                result.push(quote);
                rest = &val_rest[end + 2..];
                continue;
            }
            if val_rest.starts_with("<REDACTED>") {
                result.push_str("<REDACTED>");
                rest = &val_rest["<REDACTED>".len()..];
                continue;
            }
            let val_len = val_rest
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '&' | ')' | ']' | '}')
                })
                .unwrap_or(val_rest.len());
            if val_len > 0 {
                result.push_str("<REDACTED>");
            }
            rest = &val_rest[val_len..];
            continue;
        }
        result.push_str(&rest[..sep_pos + sep_char.len_utf8()]);
        rest = after_sep;
    }
    result
}
