//! Launchers whose games a registry record describes, found by a rule rather
//! than by code: the `detect` of an entry in the launcher catalog
//! (bundled Luau), and any rule a user puts in
//! `<data-dir>/launcher-rules/*.json` (one rule or a list, the same shape).
//!
//! A rule only reads. It starts a game in one of two ways, both through the
//! launcher it names: the launcher itself, or a `scheme://` link the launcher
//! registered as its own. File-backed catalogs are selected by the Luau scanner.
use super::*;
use anyhow::ensure;

use crate::launcher_catalog::CATALOG;
const USER_RULES_DIR: &str = "launcher-rules";
const MAX_USER_FILES: usize = 64;
const MAX_USER_FILE_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Hive {
    System,
    User,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Code {
    /// The record's own key name.
    Key,
    /// The value after this argument in the uninstall entry of the same name,
    /// e.g. `-game:` in `NGM64.exe -mode:uninstall -game:106566`.
    UninstallArgument(String),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Launch {
    /// The launcher opens; the user starts the game there.
    OpenLauncher,
    /// A link with `{code}`, handed to the launcher that registered its scheme.
    Uri(String),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Rule {
    /// The launcher's program, a file name.
    launcher_exe: String,
    store: String,
    /// The registration id, ending in `{code}` or `{codeLower}`.
    id: String,
    hive: Hive,
    /// The key whose subkeys are the games, e.g. `Software\SGUP\apps`.
    key: String,
    /// The value holding the game's name; without one, the uninstall entry's
    /// `DisplayName`, else the key name.
    #[serde(default)]
    label: Option<String>,
    folder: String,
    exe: String,
    /// Some clients record a game under its uninstall key instead of the store.
    #[serde(default)]
    uninstall_client: Option<String>,
    /// `exe` is a file name in `folder`, possibly followed by arguments.
    #[serde(default)]
    exe_in_folder: bool,
    code: Code,
    launch: Launch,
    /// Keep the code as the game's store id.
    #[serde(default)]
    store_app_id: bool,
}

#[derive(Deserialize)]
struct CatalogEntry {
    #[serde(default)]
    detect: Option<Rule>,
}

impl Rule {
    pub(super) fn id_prefix(&self) -> &str {
        &self.id[..self.id.find('{').unwrap_or(self.id.len())]
    }

    pub(super) fn store(&self) -> &str {
        &self.store
    }

    pub(super) fn launcher_exe(&self) -> &str {
        &self.launcher_exe
    }

    pub(super) fn opens_by_link(&self) -> bool {
        matches!(self.launch, Launch::Uri(_))
    }

    pub(super) fn is_for(&self, program: &str) -> bool {
        file_name(program).eq_ignore_ascii_case(&self.launcher_exe)
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && !s.chars().any(|c| c.is_control() || c == '"')
}

fn valid_code(code: &str) -> bool {
    (1..=96).contains(&code.len())
        && code
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn validate(rule: &Rule, builtin: bool) -> Result<()> {
    let exe = &rule.launcher_exe;
    if let Some(client) = &rule.uninstall_client {
        ensure!(
            builtin
                && matches!(rule.launch, Launch::OpenLauncher)
                && plain(client, 64)
                && !client.contains(['/', '\\', ':'])
                && client.to_ascii_lowercase().ends_with(".exe"),
            "invalid uninstall client"
        );
    }
    ensure!(
        plain(exe, 64) && !exe.contains(['/', '\\']) && exe.to_ascii_lowercase().ends_with(".exe"),
        "launcherExe must be a program's file name"
    );
    ensure!(
        (1..=32).contains(&rule.store.len())
            && rule
                .store
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
        "store must be lowercase letters, digits and -"
    );
    let prefix = rule.id_prefix();
    let rest = &rule.id[prefix.len()..];
    ensure!(
        (rest == "{code}" || rest == "{codeLower}")
            && prefix.len() >= 2
            && prefix.ends_with('-')
            && prefix
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
        "id must be a lowercase prefix ending in - followed by {{code}} or {{codeLower}}"
    );
    if !builtin {
        ensure!(
            !super::launcher_library::call::<bool>("reserved_store", rule.store.as_str()),
            "store {} is built in",
            rule.store
        );
        ensure!(
            !super::launcher_library::call::<bool>("reserved_prefix", prefix),
            "id {} is built in",
            rule.id
        );
    }
    ensure!(plain(&rule.key, 256), "key is empty or too long");
    for value in [Some(&rule.folder), Some(&rule.exe), rule.label.as_ref()]
        .into_iter()
        .flatten()
    {
        ensure!(plain(value, 64), "value names must be short and plain");
    }
    if let Code::UninstallArgument(arg) = &rule.code {
        ensure!(
            plain(arg, 32) && arg.starts_with(['-', '/']) && !arg.contains(' '),
            "uninstallArgument must be one switch, like -game:"
        );
    }
    if let Launch::Uri(template) = &rule.launch {
        let (scheme, rest) = template.split_once("://").context("uri needs scheme://")?;
        ensure!(
            scheme.len() <= 32
                && scheme.starts_with(|c: char| c.is_ascii_lowercase())
                && scheme.bytes().all(|c| c.is_ascii_lowercase()
                    || c.is_ascii_digit()
                    || matches!(c, b'+' | b'.' | b'-'))
                && !matches!(
                    scheme,
                    "http" | "https" | "file" | "ftp" | "javascript" | "data"
                ),
            "uri must use the launcher's own scheme"
        );
        ensure!(
            template.len() <= 200
                && rest.matches("{code}").count() == 1
                && rest.replacen("{code}", "", 1).chars().all(|c| {
                    c.is_ascii_graphic() && !matches!(c, '{' | '}' | '"' | '\'' | '\\' | '`')
                }),
            "uri must hold {{code}} once and nothing else to fill in"
        );
    }
    Ok(())
}

fn builtin() -> Vec<Rule> {
    serde_json::from_value::<Vec<CatalogEntry>>(CATALOG.clone())
        .map(|entries| entries.into_iter().filter_map(|e| e.detect).collect())
        .unwrap_or_default()
}

fn user_rules(data_dir: &Path) -> Vec<Rule> {
    let Ok(entries) = fs::read_dir(data_dir.join(USER_RULES_DIR)) else {
        return vec![];
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    let mut rules = Vec::new();
    for path in files.into_iter().take(MAX_USER_FILES) {
        let parsed = fs::metadata(&path)
            .ok()
            .filter(|m| m.is_file() && m.len() <= MAX_USER_FILE_BYTES)
            .and_then(|_| fs::read_to_string(&path).ok())
            .map(|text| {
                serde_json::from_str::<Vec<Rule>>(&text)
                    .or_else(|_| serde_json::from_str::<Rule>(&text).map(|r| vec![r]))
            });
        match parsed {
            Some(Ok(found)) => {
                for rule in found {
                    match validate(&rule, false) {
                        Ok(()) => rules.push(rule),
                        Err(e) => eprintln!("launcher rule in {} ignored: {e}", path.display()),
                    }
                }
            }
            Some(Err(e)) => eprintln!("launcher rules in {} ignored: {e}", path.display()),
            None => eprintln!(
                "launcher rules in {} ignored: unreadable or over 64 KiB",
                path.display()
            ),
        }
    }
    rules
}

/// The built-in rules, then the user's. A user rule for a launcher a built-in
/// rule covers is left out.
pub(super) fn load(data_dir: Option<&Path>) -> Vec<Rule> {
    let mut rules: Vec<Rule> = builtin()
        .into_iter()
        .filter(|r| validate(r, true).is_ok())
        .collect();
    for rule in data_dir.map(user_rules).unwrap_or_default() {
        if !rules
            .iter()
            .any(|r| r.is_for(&rule.launcher_exe) || r.id_prefix() == rule.id_prefix())
        {
            rules.push(rule);
        }
    }
    rules
}

fn sections(hive: &str) -> impl Iterator<Item = (&str, &str)> {
    hive.trim_start_matches('[')
        .split("\n[")
        .filter_map(|s| s.split_once(']'))
}

fn value(values: &str, name: &str) -> Option<String> {
    values.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        if !k.trim().eq_ignore_ascii_case(&format!("\"{name}\"")) {
            return None;
        }
        super::fonts::cjk_wine_value_name(v)
            .filter(|v| !v.trim().is_empty() && !v.chars().any(char::is_control))
    })
}

fn child<'a>(key: &'a str, parent: &str) -> Option<&'a str> {
    let (p, name) = key.rsplit_once(r"\\")?;
    (p.eq_ignore_ascii_case(parent) && !name.is_empty() && name.len() <= 128).then_some(name)
}

/// `bin.exe other.exe --arg` → `bin.exe`. Arguments from a registry string are
/// never copied into a launch command.
fn first_program(command: &str) -> Option<&str> {
    let command = command.trim_start().trim_start_matches('"');
    let end = command.to_ascii_lowercase().find(".exe")? + 4;
    (end == command.len() || command[end..].starts_with([' ', '"'])).then(|| &command[..end])
}

fn uninstall_entries(system: &str) -> BTreeMap<String, &str> {
    let mut found = BTreeMap::new();
    for (key, values) in sections(system) {
        let name = child(
            key,
            r"Software\\Wow6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        )
        .or_else(|| {
            child(
                key,
                r"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
            )
        });
        if let Some(name) = name {
            found.insert(name.to_ascii_lowercase(), values);
        }
    }
    found
}

fn argument_after(command: &str, arg: &str) -> Option<String> {
    let lower = command.to_ascii_lowercase();
    let start = lower.find(&format!(" {}", arg.to_ascii_lowercase()))? + 1 + arg.len();
    let code: String = command[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .collect();
    valid_code(&code).then_some(code)
}

/// The games a rule finds. `client` is the environment's own launcher, which
/// a rule that opens the launcher needs.
pub(super) fn games(
    rule: &Rule,
    prefix: &Path,
    roots: &[(String, PathBuf)],
    client: Option<&ExecutableRegistration>,
) -> Vec<DiscoveredContainerGame> {
    let launcher = match &rule.launch {
        Launch::OpenLauncher => match client {
            Some(c) if rule.is_for(&c.path) && installed_file(roots, &c.path).is_some() => {
                c.path.clone()
            }
            _ => return vec![],
        },
        Launch::Uri(template) => {
            let scheme = template.split_once("://").map_or("", |(s, _)| s);
            match super::session::uri_handler_path(prefix, scheme) {
                Some(h) if rule.is_for(&h) && installed_file(roots, &h).is_some() => h,
                _ => return vec![],
            }
        }
    };
    let hive_file = match rule.hive {
        Hive::System => "system.reg",
        Hive::User => "user.reg",
    };
    let Ok(hive) = fs::read_to_string(prefix.join(hive_file)) else {
        return vec![];
    };
    let system;
    let uninstall = match rule.code {
        Code::UninstallArgument(_) => uninstall_entries(match rule.hive {
            Hive::System => &hive,
            Hive::User => {
                system = fs::read_to_string(prefix.join("system.reg")).unwrap_or_default();
                &system
            }
        }),
        Code::Key => BTreeMap::new(),
    };
    let parent = rule.key.replace('\\', r"\\");
    let mut found: Vec<DiscoveredContainerGame> = Vec::new();
    for (key, values) in sections(&hive) {
        let Some(name) = child(key, &parent) else {
            continue;
        };
        let entry = uninstall.get(&name.to_ascii_lowercase());
        let code = match &rule.code {
            Code::Key => Some(name.to_string()).filter(|c| valid_code(c)),
            Code::UninstallArgument(arg) => entry
                .and_then(|values| value(values, "UninstallString"))
                .and_then(|c| argument_after(&c, arg)),
        };
        let Some(code) = code else {
            continue;
        };
        let label = match &rule.label {
            Some(v) => value(values, v),
            None => entry
                .and_then(|values| value(values, "DisplayName"))
                .or_else(|| Some(name.to_string())),
        };
        let (Some(label), Some(folder), Some(exe)) =
            (label, value(values, &rule.folder), value(values, &rule.exe))
        else {
            continue;
        };
        let folder = folder.replace('\\', "/").trim_end_matches('/').to_string();
        let exe = exe.replace('\\', "/");
        let path = if rule.exe_in_folder {
            match first_program(&exe) {
                Some(program) => format!("{folder}/{program}"),
                None => continue,
            }
        } else {
            exe
        };
        // Launchers can register themselves or reserve an empty file before downloading.
        if rule.is_for(&path)
            || !installed_file(roots, &path)
                .and_then(|file| file.metadata().ok())
                .is_some_and(|meta| meta.len() > 0)
        {
            continue;
        }
        let id = rule
            .id
            .replace("{codeLower}", &code.to_ascii_lowercase())
            .replace("{code}", &code);
        if found.iter().any(|g| g.id == id) {
            continue;
        }
        let (path, launch_uri) = match &rule.launch {
            Launch::OpenLauncher => (launcher.clone(), None),
            Launch::Uri(template) => (path, Some(template.replace("{code}", &code))),
        };
        found.push(DiscoveredContainerGame {
            id,
            label,
            path,
            store: rule.store.clone(),
            store_app_id: rule.store_app_id.then(|| code.clone()),
            steam_build_id: None,
            epic_catalog_id: None,
            launch_uri,
            args: vec![],
            install_dir: Some(folder),
        });
    }
    if let Some(client) = &rule.uninstall_client {
        for (name, values) in uninstall {
            let (Some(folder), Some(command), Some(label)) = (
                value(values, "Path"),
                value(values, "UninstallString"),
                value(values, "DisplayName"),
            ) else {
                continue;
            };
            let folder = folder.replace('\\', "/").trim_end_matches('/').to_owned();
            let command = command.replace('\\', "/");
            let Some((program, code)) = command.rsplit_once(" -uninstall?") else {
                continue;
            };
            // The uninstall command is evidence only. Never run it or copy its arguments.
            if !valid_code(code)
                || !code.eq_ignore_ascii_case(&name)
                || !program
                    .trim_matches('"')
                    .eq_ignore_ascii_case(&format!("{folder}/{client}"))
                || !super::library_scan::registered_program(roots, &format!("{folder}/{client}"))
                || !super::library_scan::registered_program(roots, &format!("{folder}/{code}.exe"))
                || found.iter().any(|g| {
                    g.install_dir
                        .as_ref()
                        .is_some_and(|p| p.eq_ignore_ascii_case(&folder))
                })
            {
                continue;
            }
            let id = format!("{}{name}", rule.id_prefix());
            if found.iter().any(|g| g.id.eq_ignore_ascii_case(&id)) {
                continue;
            }
            found.push(DiscoveredContainerGame {
                id,
                label,
                path: launcher.clone(),
                store: rule.store.clone(),
                store_app_id: rule.store_app_id.then_some(code.to_owned()),
                steam_build_id: None,
                epic_catalog_id: None,
                launch_uri: None,
                args: vec![],
                install_dir: Some(folder),
            });
        }
    }
    found
}
