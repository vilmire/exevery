//! A launcher's catalog declaration limits the registry values its Luau scan
//! can read. Local rules in `<data-dir>/launcher-rules/*.json` also support
//! launchers without a script.
use super::*;
use anyhow::ensure;

use crate::launcher_catalog::CATALOG;
const USER_RULES_DIR: &str = "launcher-rules";
const MAX_USER_FILES: usize = 64;
const MAX_USER_FILE_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Hive {
    System,
    User,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Code {
    /// The record's own key name.
    Key,
    /// The value after this argument in the uninstall entry of the same name,
    /// e.g. `-game:` in `NGM64.exe -mode:uninstall -game:106566`.
    UninstallArgument(String),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Launch {
    /// The launcher opens; the user starts the game there.
    OpenLauncher,
    /// A link with `{code}`, handed to the launcher that registered its scheme.
    Uri(String),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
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

fn validate(rule: &Rule, builtin: bool) -> Result<()> {
    let exe = &rule.launcher_exe;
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

/// Expose only the fields approved for the registered client. A recipe cannot
/// select another client's hive or supply its own registry path.
pub(super) fn catalog_rows(
    prefix: &Path,
    client: &str,
    store: &str,
) -> Vec<BTreeMap<String, String>> {
    let Some(rule) = builtin()
        .into_iter()
        .find(|r| r.store == store && r.is_for(client))
    else {
        return Vec::new();
    };
    let hive = match rule.hive {
        Hive::User => "user",
        Hive::System => "system",
    };
    let mut columns = BTreeMap::from([("folder".into(), rule.folder), ("exe".into(), rule.exe)]);
    if let Some(label) = rule.label {
        columns.insert("label".into(), label);
    }
    rows(prefix, hive, vec![rule.key], columns)
        .into_iter()
        .filter(|row| row.contains_key("folder") && row.contains_key("exe"))
        .collect()
}

/// Only the bundled rule interpreter can choose fields. Community scans use
/// catalog_rows, which checks the client and the declared store first.
pub(super) fn rows(
    prefix: &Path,
    hive: &str,
    parents: Vec<String>,
    columns: BTreeMap<String, String>,
) -> Vec<BTreeMap<String, String>> {
    let file = match hive {
        "user" => "user.reg",
        "system" => "system.reg",
        _ => return vec![],
    };
    let Ok(text) = fs::read_to_string(prefix.join(file)) else {
        return vec![];
    };
    let parents: Vec<_> = parents.iter().map(|p| p.replace('\\', r"\\")).collect();
    sections(&text)
        .filter_map(|(key, values)| {
            let name = parents.iter().find_map(|parent| child(key, parent))?;
            let mut row = BTreeMap::from([("name".to_string(), name.to_owned())]);
            for (field, key) in &columns {
                if let Some(v) = value(values, key) {
                    row.insert(field.clone(), v);
                }
            }
            Some(row)
        })
        .take(4096)
        .collect()
}

pub(super) fn games(
    rule: &Rule,
    prefix: &Path,
    roots: &[(String, PathBuf)],
    client: Option<&ExecutableRegistration>,
) -> Vec<DiscoveredContainerGame> {
    super::launcher_library::registry_games(prefix, roots, rule, client.map(|c| c.path.as_str()))
}
