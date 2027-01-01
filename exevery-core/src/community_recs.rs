//! Community recommendations from a pinned highball-db snapshot.
//!
//! highball-db (<https://github.com/gauthierpiarrette/highball-db>) keeps
//! per-game notes for running Windows games on Apple Silicon: a renderer,
//! launch arguments, known issues and where each claim came from. The snapshot
//! under `data/highball-db/` is made by `scripts/vendor-highball-db.py`; what a
//! field means on Exevery's runtime is decided here.
//!
//! The rules this module keeps:
//!
//! - It only *describes*. Nothing here writes a setting. The UI shows the
//!   recommendation and the user presses Apply, which goes through the same
//!   per-game override command as changing the setting by hand.
//! - A value is passed on only if it means the same thing on Exevery's runtime.
//!   D3DMetal is not shipped, so a D3DMetal recommendation is reported as
//!   unavailable rather than mapped to something else. Highball's own engine
//!   switches (`HB_*`) and CrossOver/D3DMetal variables are dropped.
//! - Never offer a launch argument that disables anti-cheat or present an
//!   upstream assessment of it as game advice.
//! - Provenance is passed through as written: "verified" means verified by
//!   highball-db's maintainer on their engine, not by Exevery.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::OnceLock;

use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};

use crate::registration::ExecutableRegistration;

const GAMES_JSON: &str = include_str!("../data/highball-db/games.json");
const ANTICHEAT_JSON: &str = include_str!("../data/highball-db/anticheat.json");

pub(crate) const SOURCE_NAME: &str = "highball-db";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SourceInfo {
    pub name: &'static str,
    pub url: String,
    pub commit: String,
    pub license: String,
    pub anticheat_source: String,
    pub anticheat_license: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct RendererRecommendation {
    /// The renderer as highball-db names it.
    pub upstream: String,
    /// Our `graphics_backend` value, when we ship that renderer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    pub available: bool,
    /// Why it cannot be applied, when it cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct DroppedValue {
    pub value: String,
    pub reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct EnvRecommendation {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct KnownIssue {
    pub symptom: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct GameRecommendation {
    pub id: String,
    pub title: String,
    /// highball-db's own status, verbatim.
    pub status: String,
    /// `maintainer_verified`, `upstream_report`, `community_report` or `blocked`.
    pub provenance_kind: &'static str,
    pub provenance: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_verified: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub renderer: Option<RendererRecommendation>,
    pub launch_args: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dropped_launch_args: Vec<DroppedValue>,
    /// Environment variables that mean the same on Exevery's runtime. Shown for
    /// information; Apply does not write them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<EnvRecommendation>,
    /// Wine DLL overrides (`name=mode`). Shown for information only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dll_overrides: Vec<String>,
    /// How many recipe settings were left out because they do not apply here.
    pub dropped_settings: usize,
    pub known_issues: Vec<KnownIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct AnticheatNotice {
    pub names: Vec<String>,
    /// `blocked` or `warning`, highball-db's macOS reading.
    pub verdict: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CommunityRecommendation {
    pub steam_appid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<GameRecommendation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anticheat: Option<AnticheatNotice>,
}

struct Snapshot {
    source: SourceInfo,
    games_by_appid: HashMap<u64, Value>,
    recipes_by_id: HashMap<String, Value>,
    anticheat_by_appid: HashMap<u64, Value>,
}

fn snapshot() -> &'static Snapshot {
    static SNAP: OnceLock<Snapshot> = OnceLock::new();
    SNAP.get_or_init(|| {
        let games: Value = serde_json::from_str(GAMES_JSON).expect("vendored games.json parses");
        let anticheat: Value =
            serde_json::from_str(ANTICHEAT_JSON).expect("vendored anticheat.json parses");
        let mut games_by_appid = HashMap::new();
        for g in games["games"].as_array().into_iter().flatten() {
            if let Some(id) = g.get("steam_appid").and_then(Value::as_u64) {
                // Several entries can share an appid (a demo filed under the
                // full game's id); the first by id wins, deterministically.
                games_by_appid.entry(id).or_insert_with(|| g.clone());
            }
        }
        let mut recipes_by_id = HashMap::new();
        for r in games["recipes"].as_array().into_iter().flatten() {
            if let Some(id) = r.get("id").and_then(Value::as_str) {
                recipes_by_id.insert(id.to_string(), r.clone());
            }
        }
        let mut anticheat_by_appid = HashMap::new();
        if let Some(map) = anticheat["games"].as_object() {
            for v in map.values() {
                if let Some(id) = v.get("steam_appid").and_then(Value::as_u64) {
                    anticheat_by_appid.entry(id).or_insert_with(|| v.clone());
                }
            }
        }
        Snapshot {
            source: SourceInfo {
                name: SOURCE_NAME,
                url: str_of(&games, "source").unwrap_or_default(),
                commit: str_of(&games, "commit").unwrap_or_default(),
                license: str_of(&games, "license").unwrap_or_default(),
                anticheat_source: str_of(&anticheat, "source").unwrap_or_default(),
                anticheat_license: str_of(&anticheat, "license").unwrap_or_default(),
            },
            games_by_appid,
            recipes_by_id,
            anticheat_by_appid,
        }
    })
}

pub(crate) fn source_info() -> &'static SourceInfo {
    &snapshot().source
}

fn str_of(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Maps highball-db's renderer name onto ours.
fn map_renderer(upstream: &str) -> RendererRecommendation {
    let lower = upstream.trim().to_ascii_lowercase();
    let (backend, reason) = match lower.as_str() {
        // highball-db's "dxmt" is DXMT for Direct3D 9-11 (`graphics_backend`).
        "dxmt" => (Some("dxmt"), None),
        "wined3d" => (Some("wined3d"), None),
        // D3DMetal is Apple's and not in the bundle. Neither is DXVK: an
        // override naming it would fall back to the automatic choice.
        "d3dmetal" | "gptk" | "dxvk" => (None, Some("not_bundled")),
        // vkd3d-proton is not in the bundle either: Direct3D 12 is DXMT's.
        _ => (None, Some("not_supported")),
    };
    RendererRecommendation {
        upstream: lower,
        backend: backend.map(str::to_string),
        available: backend.is_some(),
        unavailable_reason: reason,
    }
}

/// A launch argument that switches an anti-cheat off. These are never offered.
fn is_anticheat_toggle(arg: &str) -> bool {
    let a = arg.to_ascii_lowercase();
    [
        "battleye",
        "anticheat",
        "anti-cheat",
        "noeac",
        "no_eac",
        "easyanticheat",
    ]
    .iter()
    .any(|needle| a.contains(needle))
}

/// Environment variables that mean the same thing on Exevery's runtime.
/// Anything else is dropped: Highball's `HB_*`, CrossOver's `CX_*`, D3DMetal's
/// `D3DM_*` and vkd3d's variables.
fn env_allowed(name: &str, value: &str) -> bool {
    // `${memoryMB*0.375}` and friends are Highball template expressions.
    if value.contains("${") {
        return false;
    }
    let n = name.trim();
    n.starts_with("MVK_CONFIG_")
        || n.starts_with("DXVK_")
        || n.starts_with("DXMT_")
        || (n.starts_with("FEX_") && n != "FEX_ROOTFS")
        || n == "ROSETTA_ADVERTISE_AVX"
}

fn dll_override_valid(spec: &str) -> bool {
    let Some((names, mode)) = spec.split_once('=') else {
        return false;
    };
    !names.trim().is_empty()
        && names.split(',').all(|n| {
            !n.is_empty()
                && n.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
        })
        && mode.split(',').all(|m| {
            matches!(
                m.trim(),
                "" | "n" | "b" | "d" | "native" | "builtin" | "disabled"
            )
        })
}

fn parse_last_verified(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Object(o) => o
            .get("date")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        _ => None,
    }
}

// Upstream also puts compatibility verdicts in free text.
fn mentions_anticheat(text: &str) -> bool {
    static TERMS: OnceLock<regex::Regex> = OnceLock::new();
    TERMS.get_or_init(|| {
        regex::Regex::new(r"(?i)anti[-_ ]?cheat|battleye|gameguard|xigncode|punkbuster|\b(?:eac|vac|vanguard|javelin)\b").unwrap()
    }).is_match(text)
}

fn parse_known_issues(v: Option<&Value>) -> Vec<KnownIssue> {
    let clean = |o: &Value, k: &str| -> Option<String> {
        str_of(o, k).filter(|s| {
            let l = s.to_ascii_lowercase();
            l != "none known" && l != "not measured" && l != "unknown"
        })
    };
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|issue| {
            !["symptom", "cause", "fix"].iter().any(|key| {
                issue
                    .get(*key)
                    .and_then(Value::as_str)
                    .is_some_and(mentions_anticheat)
            })
        })
        .filter_map(|i| {
            Some(KnownIssue {
                symptom: str_of(i, "symptom")?,
                cause: clean(i, "cause"),
                fix: clean(i, "fix"),
            })
        })
        .collect()
}

fn provenance_kind(status: &str) -> &'static str {
    match status {
        "verified-local" => "maintainer_verified",
        "reported-upstream" => "upstream_report",
        s if s.starts_with("blocked") => "blocked",
        _ => "community_report",
    }
}

fn build_entry(game: &Value, recipe: Option<&Value>) -> GameRecommendation {
    let status = str_of(game, "status").unwrap_or_else(|| "community".to_string());
    let renderer = str_of(game, "renderer")
        .or_else(|| recipe.and_then(|r| str_of(r, "renderer")))
        .map(|r| map_renderer(&r));

    let mut launch_args = Vec::new();
    let mut dropped_launch_args = Vec::new();
    for a in game
        .get("launchArgs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let a = a.trim();
        if a.is_empty() {
            continue;
        }
        if is_anticheat_toggle(a) {
            dropped_launch_args.push(DroppedValue {
                value: a.to_string(),
                reason: "anticheat_toggle",
            });
        } else {
            launch_args.push(a.to_string());
        }
    }

    let mut env = Vec::new();
    let mut dll_overrides = Vec::new();
    let mut dropped_settings = 0usize;
    for step in recipe
        .and_then(|r| r.get("steps"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match step.get("type").and_then(Value::as_str).unwrap_or("") {
            "note" => {}
            // The recipe's renderer is already folded in above.
            "renderer" => {}
            "environment" => {
                let name = str_of(step, "name").unwrap_or_default();
                let value = step
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !name.is_empty() && env_allowed(&name, &value) {
                    env.push(EnvRecommendation { name, value });
                } else {
                    dropped_settings += 1;
                }
            }
            "dlloverride" => {
                let spec = str_of(step, "value").unwrap_or_default();
                let mut any = false;
                for part in spec.split(';') {
                    let part = part.trim();
                    if dll_override_valid(part) {
                        dll_overrides.push(part.to_string());
                        any = true;
                    }
                }
                if !any {
                    dropped_settings += 1;
                }
            }
            "registry" => {
                let key = str_of(step, "key").unwrap_or_default();
                let name = str_of(step, "name").unwrap_or_default();
                let data = step.get("data").and_then(Value::as_str).unwrap_or("");
                let spec = format!("{name}={data}");
                if key.to_ascii_lowercase().ends_with("\\dlloverrides") && dll_override_valid(&spec)
                {
                    dll_overrides.push(spec);
                } else {
                    dropped_settings += 1;
                }
            }
            // Files, copies, sync modes and DXVK config files are Highball
            // recipe actions with no per-game setting here.
            _ => dropped_settings += 1,
        }
    }
    dll_overrides.dedup();

    let mut known_issues = parse_known_issues(game.get("knownIssues"));
    if known_issues.is_empty() {
        known_issues = parse_known_issues(recipe.and_then(|r| r.get("knownIssues")));
    }

    GameRecommendation {
        id: str_of(game, "id").unwrap_or_default(),
        title: str_of(game, "title").unwrap_or_default(),
        provenance_kind: provenance_kind(&status),
        status,
        provenance: str_of(game, "provenance")
            .filter(|text| !mentions_anticheat(text))
            .unwrap_or_default(),
        last_verified: parse_last_verified(game.get("lastVerified"))
            .or_else(|| parse_last_verified(recipe.and_then(|r| r.get("lastVerified")))),
        notes: str_of(game, "notes").filter(|text| !mentions_anticheat(text)),
        renderer,
        launch_args,
        dropped_launch_args,
        env,
        dll_overrides,
        dropped_settings,
        known_issues,
    }
}

fn anticheat_from(v: &Value, names_key: &str) -> Option<AnticheatNotice> {
    let names: Vec<String> = v
        .get(names_key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    if names.is_empty() {
        return None;
    }
    Some(AnticheatNotice {
        names,
        verdict: str_of(v, "macVerdict").unwrap_or_else(|| "warning".to_string()),
        note: str_of(v, "note"),
    })
}

/// The recommendation for one Steam app id, if highball-db knows the game or
/// its anti-cheat.
pub(crate) fn recommendation_for_steam_appid(appid: &str) -> Option<CommunityRecommendation> {
    let id: u64 = appid.trim().parse().ok()?;
    let snap = snapshot();
    let game = snap.games_by_appid.get(&id);
    let entry = game.map(|g| {
        let recipe = str_of(g, "id").and_then(|gid| snap.recipes_by_id.get(&gid));
        build_entry(g, recipe)
    });
    let anticheat = game
        .and_then(|g| g.get("anticheat"))
        .and_then(|a| anticheat_from(a, "names"))
        .or_else(|| {
            snap.anticheat_by_appid
                .get(&id)
                .and_then(|a| anticheat_from(a, "anticheats"))
        });
    if entry.is_none() && anticheat.is_none() {
        return None;
    }
    Some(CommunityRecommendation {
        steam_appid: id.to_string(),
        entry,
        anticheat,
    })
}

pub(crate) fn steam_appid_of(reg: &ExecutableRegistration) -> Option<String> {
    crate::container::client_game_id(reg)
}

/// Recommendations for every Steam game registered in an instance, keyed by
/// registration id.
pub(crate) fn recommendations_for_registrations(
    regs: &[ExecutableRegistration],
) -> BTreeMap<String, CommunityRecommendation> {
    regs.iter()
        .filter_map(|r| {
            let appid = steam_appid_of(r)?;
            Some((r.id.clone(), recommendation_for_steam_appid(&appid)?))
        })
        .collect()
}

/// `container community-recommendations <instance> --data-dir <dir>`.
pub(crate) fn cmd_container_community_recommendations(
    data_dir: &Path,
    instance_id: &str,
) -> Result<()> {
    crate::instance::validate_instance_id_shape(instance_id)?;
    let inst_dir = crate::instance::instance_dir(data_dir, instance_id);
    let regs = crate::registration::read_registrations(&inst_dir)?
        .map(|s| s.registrations)
        .unwrap_or_default();
    let recs = recommendations_for_registrations(&regs);
    crate::instance::write_json(&json!({
        "ok": true,
        "instance_id": instance_id,
        "source": source_info(),
        "recommendations": recs,
    }))
}

/// `community lookup --steam-appid <id>`.
pub(crate) fn cmd_community_lookup(steam_appid: &str) -> Result<()> {
    crate::instance::write_json(&json!({
        "ok": true,
        "source": source_info(),
        "steam_appid": steam_appid.trim(),
        "recommendation": recommendation_for_steam_appid(steam_appid),
    }))
}
