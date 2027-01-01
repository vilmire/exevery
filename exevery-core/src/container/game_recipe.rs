//! Each scope keeps undo information in the document it edits. Launch
//! settings belong to a registration, display settings to a unique executable.
use super::*;
use anyhow::ensure;
use serde_json::Value;
use sha2::{Digest, Sha256};

mod storage;
use storage::edit_scope;
pub use storage::{check_ini, restore_scope, target_id};
mod components;
mod defaults;
mod history;
pub use components::{checksum, component_files, local_file, read_file};
use history::Layers;
pub use history::{Layers as History, flag_id, layout_paths};
pub use settings_file::field as ini_field;
mod local_files;
pub use components::plan as component_plan;
pub use local_files::publish as publish_files;
mod settings_file;
pub use settings_file::program_ini_filenames;

#[derive(Default)]
pub struct Plan {
    pub files: Vec<local_files::Edit>,
    pub changes: Vec<Value>,
    pub receipt: Value,
    // Equal explicit choices can be carried by another change in this package.
    retained: Value,
}

const PROGRAM_HISTORY: &str = "program_recipe_undo_v1";
const HISTORY: &str = "game_recipe_undo_v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    recipe: Value,
    confirm: Option<String>,
    #[serde(default)]
    #[serde(rename = "diagnose")]
    _diagnose: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claimed: Vec<String>,
    pub field: String,
    pub before: Value,
    pub after: Value,
}

pub fn digest(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string().as_bytes()))
}

// Match the registration displayed by the caller, including route changes
// that do not change the historical ownership of a setting.
pub fn target_stamp(record: &InstanceRecord, reg: &ExecutableRegistration) -> String {
    program_route_stamp(
        &record.instance_id,
        &record.created_at,
        &reg.id,
        &reg.path,
        &json!(reg.launch_override),
    )
}

pub fn program_route_stamp(
    instance: &str,
    created: &str,
    id: &str,
    path: &str,
    route: &Value,
) -> String {
    digest(&json!([
        instance,
        created,
        id,
        path,
        route["store_app_id"],
        route["launch_uri"],
        route["epic_catalog_id"],
        route["prefer_direct_exe"],
        route["install_dir"]
    ]))
}

pub fn program_in_folder(path: &str, dir: &str) -> bool {
    let normalize = |s: &str| s.replace('\\', "/").to_lowercase();
    normalize(path).starts_with(&format!("{}/", normalize(dir).trim_end_matches('/')))
}

pub fn flag_family(flag: &str) -> Option<u8> {
    match flag.to_ascii_lowercase().as_str() {
        "-dx11" | "-d3d11" | "-dx12" | "-d3d12" | "-vulkan" => Some(1),
        "-windowed" | "-fullscreen" => Some(2),
        "-novid" => Some(3),
        "-nosplash" => Some(4),
        "-borderless" => Some(5),
        _ => None,
    }
}

pub fn pinned_flags(reg: &ExecutableRegistration) -> Vec<String> {
    client_game_id(reg)
        .and_then(|id| crate::community_recs::recommendation_for_steam_appid(&id))
        .and_then(|r| r.entry)
        .map(|entry| entry.launch_args)
        .unwrap_or_default()
}

pub fn append_flags(reg: &ExecutableRegistration, value: &Value) -> Result<Vec<String>> {
    let via_client = uses_client(reg);
    let route = reg.launch_override.as_ref();
    ensure!(
        if via_client {
            client_game_id(reg).is_some()
        } else {
            !route.is_some_and(|o| o.launch_uri.is_some() && o.prefer_direct_exe != Some(true))
        },
        "Launcher controls the arguments"
    );
    let flags = value.as_array().context("Expected an argument list")?;
    if via_client && !flags.is_empty() && value == &json!(pinned_flags(reg)) {
        let mut args = reg.args.clone();
        let existing = super::launch::client_game_args(reg);
        let recommended = pinned_flags(reg);
        if existing
            .windows(recommended.len())
            .any(|w| w == recommended)
        {
            return Ok(args);
        }
        for flag in &recommended {
            ensure!(
                !existing.iter().any(|a| a.eq_ignore_ascii_case(flag)
                    || (flag_family(flag).is_some() && flag_family(a) == flag_family(flag))),
                "Conflicting game flags"
            );
        }
        args.extend(recommended);
        return Ok(args);
    }
    ensure!((1..=5).contains(&flags.len()), "Invalid flags");
    let mut args = reg.args.clone();
    for item in flags {
        let flag = item.as_str().context("Expected a flag")?;
        let group = flag_family(flag).context("Unsupported game flag")?;
        // A matching manual flag does not rule out a contradictory one.
        ensure!(
            args.iter()
                .all(|a| flag_family(a.trim()) != Some(group) || a.eq_ignore_ascii_case(flag)),
            "Conflicting game flags"
        );
        if !args.iter().any(|a| a.eq_ignore_ascii_case(flag)) {
            args.push(flag.to_string());
        }
    }
    Ok(args)
}

// Each field maps to a fixed path. Neither an imported recipe nor a saved
// undo record may supply a file name, registration ID or configuration path.
pub fn location<'a>(launch: bool, field: &str, key: &'a str) -> Result<(&'static str, &'a str)> {
    Ok(match (launch, field) {
        (true, "args") => ("", "args"),
        (true, "renderer") => ("launch_override", "graphics_backend"),
        (true, "memory") => ("launch_override", "graphics_memory"),
        (false, "controller") => ("game_controller_layouts", key),
        (false, "keys") => ("game_key_layouts", key),
        (false, "fps") => ("game_performance_profiles", key),
        (false, "resolution") => ("game_display_limits", key),
        (false, "scale") => ("game_render_scales", key),
        (false, "queue") => ("game_d3d11_frame_latencies", key),
        (false, "latency") => ("low_latency_fullscreen_games", key),
        (false, "scaling") => ("picture_scaling_games", key),
        // Stored receipts can outlive the edition that created them. These are
        // storage addresses only. New values still require the edition validator.
        (false, "previewKeyboard") => ("game_preview_keyboard", key),
        (false, "previewMouse") => ("game_preview_mouse", key),
        (false, "previewPad") => ("game_preview_pad", key),
        (false, "obsVideo") => ("game_obs_video", key),
        (false, "obsInputs") => ("game_obs_inputs", key),
        (false, "obsCaptions") => ("game_obs_captions", key),
        (false, "recordingHeight") => ("game_recording_heights", key),
        (false, "recordingFps") => ("game_recording_fps", key),
        (false, "recordingMbps") => ("game_recording_mbps", key),
        (false, "translationLanguages") => ("game_translation_languages", key),
        (false, "translationRegion") => ("game_translation_regions", key),
        (false, _) => (
            crate::edition::program_field(field)
                .context("Unsupported recipe field")?
                .0,
            key,
        ),
        _ => bail!("Unsupported recipe field"),
    })
}

pub fn proposed(
    data: &Path,
    reg: &ExecutableRegistration,
    field: &str,
    value: &Value,
    old: &Value,
) -> Result<Value> {
    let text = value.as_str().unwrap_or_default();
    match field {
        "args" => return Ok(json!(append_flags(reg, value)?)),
        "renderer" if matches!(text, "auto" | "dxmt" | "wined3d") => {
            if text != "auto" {
                crate::edition::enforce_capability_flag(
                    data,
                    crate::edition::CapabilityKey::GameModeRendererSelection,
                )?;
            }
        }
        "memory" if matches!(text, "less" | "auto" | "more") => (),
        "resolution" => {
            return Ok(json!(
                normalize_display_resolution_limit(text).context("Invalid resolution")?
            ));
        }
        "scale"
            if value
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .is_some_and(is_game_render_scale) =>
        {
            ()
        }
        "queue" if value == 1 => return Ok(Value::Null),
        "queue" if value == 2 => (),
        "latency" if value.is_boolean() => (),
        "scaling" if picture_scaling::CHOICES.contains(&text) => (),
        "fps" => {
            let cap: u32 = serde_json::from_value(value.clone())?;
            ensure!(frame_pace::is_choice(cap), "Invalid FPS");
            let mut profile = old.clone();
            if profile.is_null() {
                profile = json!(GamePerformanceProfile {
                    executable: scan::extract_exe_basename(&reg.path)
                        .context("Missing executable")?,
                    enabled: true,
                    ..Default::default()
                });
            }
            ensure!(profile["enabled"] == true, "Enable the game profile first");
            profile["fps"] = json!(cap);
            return Ok(profile);
        }
        _ if crate::edition::program_field(field).is_some_and(|(_, valid)| valid(value)) => (),
        _ => bail!("Invalid game recipe value"),
    }
    Ok(value.clone())
}

pub fn display(field: &str, value: &Value) -> Value {
    if field == "fps" {
        value["fps"].clone()
    } else {
        value.clone()
    }
}

pub fn update_removed_keys(target: &mut Value, key: &str, absent: bool) -> Result<()> {
    let removed = "game_key_layouts_removed";
    let mut names: Vec<String> = match target.get(removed) {
        Some(v) => serde_json::from_value(v.clone())?,
        None => vec![],
    };
    ensure!(
        names
            .iter()
            .filter(|name| name.to_lowercase() == key.to_lowercase())
            .count()
            <= 1
            && !names
                .iter()
                .any(|name| name != key && name.to_lowercase() == key.to_lowercase()),
        "Ambiguous key layout"
    );
    names.retain(|name| name != key);
    if absent {
        names.push(key.into());
    }
    if names.is_empty() {
        target.as_object_mut().unwrap().remove(removed);
    } else {
        target[removed] = json!(names);
    }

    Ok(())
}
fn restore(
    reg: &ExecutableRegistration,
    recipe: &Value,
    launch: bool,
    key: &str,
    target: &mut Value,
    history: &Value,
    identity: &str,
) -> Result<Value> {
    ensure!(
        recipe["undo"] == true && recipe.as_object().is_some_and(|o| o.len() == 3),
        "Invalid undo"
    );
    ensure!(history["target"] == identity, "No matching undo");
    let fields: Vec<Change> = serde_json::from_value(history["changes"].clone())?;
    ensure!(!fields.is_empty(), "Empty history");
    let mut diff = Vec::new();
    for change in fields {
        let field = change.field.as_str();
        let (map, name) = location(launch, field, key)?;
        let layout = matches!(field, "keys" | "controller");
        let inherited = match field {
            "keys" => json!({"key_map":target["key_map"]}),
            "controller" => target["controller_layout"].clone(),
            _ => Value::Null,
        };

        let parent = if map.is_empty() { name } else { map };
        // An absent map must stay absent when a receipt already matches the default.
        let row = if map.is_empty() {
            &*target
        } else {
            &target[map]
        };
        ensure!(row.is_null() || row.is_object(), "Invalid game settings");
        let old = row[name].clone();
        let next = if field == "args" {
            if digest(&old) != change.after {
                continue;
            }
            let Some(flags) = change.before["removed"].as_array() else {
                continue;
            };
            ensure!(
                flags
                    .iter()
                    .all(|f| f.as_str().and_then(flag_family).is_some())
                    || json!(flags) == json!(pinned_flags(reg)),
                "Invalid flags"
            );
            diff.push(json!({"field":field,"before":flags,"after":null}));
            change.before["kept"].clone()
        } else {
            if old != change.after {
                continue;
            }
            change.before
        };
        if old == next {
            continue;
        }
        if layout {
            let count = diff.len();
            let before = if old.is_null() { &inherited } else { &old };
            let after = if next.is_null() { &inherited } else { &next };
            for path in history::layout_paths(field, before, after) {
                let select = |value: &Value| path.iter().fold(value.clone(), |v, k| v[k].clone());
                diff.push(
                    json!({"field":path.last(),"before":select(before),"after":select(after)}),
                );
            }

            if count == diff.len() {
                diff.push(json!({"field":field,"before":true,"after":null}));
            }
        } else if field != "args" {
            diff.push(
                json!({"field":field,"before":display(field,&old),"after":display(field,&next)}),
            );
        }
        let row = if map.is_empty() {
            &mut *target
        } else {
            &mut target[map]
        };
        if next.is_null() {
            if let Some(obj) = row.as_object_mut() {
                obj.remove(name);
            }
        } else {
            row[name] = next.clone();
        }
        if field == "keys" {
            update_removed_keys(target, key, next.is_null())?;
        }
        if history["created"]
            .as_array()
            .is_some_and(|keys| keys.iter().any(|k| k == parent))
            && (target[parent].as_object().is_some_and(|v| v.is_empty())
                || (parent == "args" && target[parent].as_array().is_some_and(Vec::is_empty)))
        {
            target.as_object_mut().unwrap().remove(parent);
        }
    }
    Ok(Value::Array(diff))
}

// The in-game card owns its pending edits. Import the selected game's values
// under the same lock, leaving other games, favourites and future lines alone.
fn game_line(line: &str, key: &str) -> bool {
    let Some((tag, value)) = line.split_once('=') else {
        return false;
    };
    matches!(
        tag.trim(),
        "program_display_limit"
            | "program_graph_target"
            | "pref_latency"
            | "pref_picture"
            | "pref_scale"
            | "pref_queue"
            | "pref_fps"
            | "edit_latency"
            | "edit_picture"
            | "edit_scale"
            | "edit_queue"
            | "edit_fps"
            | "edit_reset"
    ) && value
        .trim()
        .split_once(':')
        .is_some_and(|(_, name)| name.eq_ignore_ascii_case(key))
}

fn merge_game(cfg: &mut Value, effective: &ContainerConfig, key: &str) -> Result<()> {
    let current = serde_json::to_value(effective)?;
    for field in ["fps", "resolution", "queue", "scale", "latency", "scaling"] {
        let (map, _) = location(false, field, key)?;
        let value = &current[map][key];
        if value.is_null() {
            if let Some(row) = cfg.get_mut(map).and_then(Value::as_object_mut) {
                row.remove(key);
            }
        } else if field == "fps" && cfg[map][key].is_object() {
            if serde_json::from_value::<GamePerformanceProfile>(cfg[map][key].clone())?
                != serde_json::from_value::<GamePerformanceProfile>(value.clone())?
            {
                cfg[map][key]
                    .as_object_mut()
                    .unwrap()
                    .extend(value.as_object().unwrap().clone());
            }
        } else {
            cfg[map][key] = value.clone();
        }
    }
    Ok(())
}

fn overlay_text(old: &str, cfg: &ContainerConfig, key: &str) -> String {
    let mut text: String = old
        .split_inclusive('\n')
        .filter(|line| !game_line(line, key))
        .collect();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in stats_overlay_conf_text(cfg)
        .lines()
        .filter(|line| game_line(line, key))
    {
        text.push_str(line);
        text.push('\n');
    }
    text
}

pub fn recipe_key(
    reg: &ExecutableRegistration,
    store: &RegistrationStore,
    cfg: &ContainerConfig,
) -> Option<String> {
    let exe = scan::extract_exe_basename(&reg.path)?;
    if !performance_exe(&exe) || (cfg.game_launcher && store.primary_registration_id == reg.id) {
        return None;
    }
    if let Some(dir) = reg
        .launch_override
        .as_ref()
        .and_then(|o| o.install_dir.as_deref())
    {
        if !program_in_folder(&reg.path, dir) {
            return None;
        }
    }
    Some(exe.to_ascii_lowercase())
}

pub fn unique_names(store: &RegistrationStore) -> BTreeSet<String> {
    let mut names = BTreeMap::new();
    for exe in store
        .registrations
        .iter()
        .filter_map(|r| scan::extract_exe_basename(&r.path))
    {
        names
            .entry(exe.to_lowercase())
            .and_modify(|old| *old = None)
            .or_insert(Some(exe.to_ascii_lowercase()));
    }
    names.into_values().flatten().collect()
}

fn targets(store: &RegistrationStore, cfg: &ContainerConfig) -> String {
    let unique = unique_names(store);
    let mut text = String::new();
    for reg in &store.registrations {
        let Some(key) = recipe_key(reg, store, cfg) else {
            continue;
        };
        if unique.contains(&key)
            && !cfg
                .game_performance_profiles
                .get(&key)
                .is_some_and(|p| !p.enabled)
            && !has_alias(cfg, &key)
        {
            text.push_str(&format!("pref_recipe_target={key}\n"));
        }
    }
    text
}

pub fn has_alias(cfg: &ContainerConfig, key: &str) -> bool {
    let legacy = key.to_lowercase();
    legacy != key
        && (cfg.game_performance_profiles.contains_key(&legacy)
            || cfg.game_render_scales.contains_key(&legacy)
            || cfg.game_display_limits.contains_key(&legacy)
            || cfg.game_d3d11_frame_latencies.contains_key(&legacy)
            || cfg.low_latency_fullscreen_games.contains_key(&legacy)
            || cfg.picture_scaling_games.contains_key(&legacy))
}

pub fn overlay_targets(prefix: &Path, config: &ContainerConfig) -> String {
    infer_instance_dir_from_prefix(prefix)
        .and_then(|dir| read_registrations(&dir).ok().flatten())
        .map(|store| targets(&store, config))
        .unwrap_or_default()
}

// A rescan can introduce a second program with the same executable name
// while a launcher is open. Revoke ambiguous targets under the card lock.
pub(crate) fn publish_registrations(
    dir: &Path,
    store: &RegistrationStore,
    next: &[u8],
) -> Result<()> {
    let path = crate::instance::registrations_path(dir);
    let single = || crate::json_file::PendingFile::prepare(&path, next)?.publish();
    let Some(original) = &store.original else {
        return single();
    };
    let old: RegistrationStore = serde_json::from_value(original.clone())?;
    let signature = |r: &ExecutableRegistration| {
        (
            r.id.clone(),
            r.path.clone(),
            r.launch_override
                .as_ref()
                .and_then(|o| o.install_dir.clone()),
        )
    };
    if store.primary_registration_id == old.primary_registration_id
        && store
            .registrations
            .iter()
            .map(signature)
            .eq(old.registrations.iter().map(signature))
    {
        return single();
    }
    let Ok(record) = read_instance(dir) else {
        return single();
    };
    let prefix = engine_prefix_dir(dir, &record);
    let file = launch_env::stats_overlay_conf_path(&prefix);
    if !file.is_file() {
        return single();
    }
    let _overlay = launch_env::lock_overlay(&prefix)?;
    let text = fs::read_to_string(&file)?;
    let mut cfg = record.container_config;
    launch_env::take_overlay_choices(&prefix, &mut cfg, &text);
    let header = "pref_recipe_target=";
    let before: String = text
        .split_inclusive('\n')
        .filter(|l| l.starts_with(header))
        .collect();
    let after = targets(store, &cfg);
    if before == after {
        return single();
    }
    let mut updated: String = text
        .split_inclusive('\n')
        .filter(|l| !l.starts_with(header))
        .collect();
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(&after);
    let bytes = fs::read(&path)?;
    ensure!(
        serde_json::from_slice::<Value>(&bytes)? == *original,
        "Registrations changed"
    );
    crate::json_file::publish_group(vec![
        (file, text.into_bytes(), updated.into_bytes()),
        (path, bytes, next.to_vec()),
    ])
}

fn ini_keys(item: &Value) -> Result<Vec<(String, String)>> {
    item["ini"]["edits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            Ok((
                e["section"]
                    .as_str()
                    .context("Missing settings section")?
                    .to_owned(),
                e["key"]
                    .as_str()
                    .context("Missing settings key")?
                    .to_owned(),
            ))
        })
        .collect()
}

/// Include earlier layers and inactive routes because undo may expose them.
pub fn program_ini_keys(registration: &Value) -> Result<Vec<(String, String)>> {
    let head = &registration[PROGRAM_HISTORY];
    let mut keys = vec![];
    for group in std::iter::once(head).chain(head["parked"].as_array().into_iter().flatten()) {
        for item in std::iter::once(group).chain(group["prior"].as_array().into_iter().flatten()) {
            keys.extend(ini_keys(item)?);
        }
    }
    Ok(keys)
}

fn program_plan(
    data: &Path,
    prefix: &Path,
    exe: &Path,
    recipe: &Value,
    prior: &Value,
    identity: &str,
    extension: Option<&dyn ProgramEdits>,
) -> Result<Plan> {
    let undo = recipe.get("undo").is_some();
    let fields = recipe.as_object().context("Invalid program settings")?;
    if undo {
        ensure!(
            fields.len() == 3 && recipe["undo"] == true && prior["target"] == identity,
            "No matching undo"
        );
    } else {
        ensure!(
            fields.len() > 2
                && fields.keys().all(|k| matches!(
                    k.as_str(),
                    "scope"
                        | "v"
                        | "component"
                        | "windowsVersion"
                        | "largeAddressAware"
                        | "iniVsync"
                        | "iniFullscreen"
                        | "iniFps"
                        | "iniHardwareAcceleration"
                )),
            "Unsupported program setting"
        );
    }
    let receipt = |key: &str| prior.get(key).filter(|r| undo && !r.is_null());
    let mut result = Plan::default();
    for (id, mut part) in [
        (
            "components",
            components::plan(data, prefix, exe, recipe, receipt("components"), extension)
                .context("Program defaults unavailable")?,
        ),
        (
            "ini",
            settings_file::plan(prefix, exe, recipe, receipt("ini"))
                .context("Settings file unavailable")?,
        ),
    ] {
        if !undo {
            if !part.receipt.is_null() {
                result.receipt[id] = part.receipt;
            } else if !part.retained.is_null() {
                result.receipt[id] = part.retained;
            }
        }
        if !part.files.is_empty() {
            result.files.append(&mut part.files);
            result.changes.append(&mut part.changes);
        }
    }
    if !undo && !result.receipt.is_null() {
        result.receipt["target"] = json!(identity);
    }
    Ok(result)
}

pub fn plan(data: &Path, instance: &str, id: &str, raw: &str) -> Result<Value> {
    ensure!(
        raw.len() <= 16384
            && matches!(
                Path::new(instance).components().next(),
                Some(std::path::Component::Normal(_))
            )
            && !instance.contains('/'),
        "Invalid game recipe request"
    );
    let envelope: Value = serde_json::from_str(raw)?;
    let r = &envelope["recipe"];
    if !matches!(r["scope"].as_str(), Some("history" | "defaults")) && r.get("undo").is_none() {
        return crate::edition::plan_program(data, instance, id, raw);
    }
    shared_request(data, instance, id, raw)
}

/// Installation defaults and stored settings are available in every edition.
fn shared_request(data: &Path, instance: &str, id: &str, raw: &str) -> Result<Value> {
    ensure!(raw.len() <= 4096, "Invalid settings request");
    let request: Request = serde_json::from_str(raw)?;
    if request.recipe["scope"] == "defaults" {
        return defaults::plan(data, instance, id, &request);
    } else {
        ensure!(
            request.recipe["scope"] == "history"
                || (request.recipe["undo"] == true
                    && request.recipe.as_object().is_some_and(|r| r.len() == 3)),
            "Unknown settings request"
        );
    }
    let recipe = &request.recipe;
    transact(
        data,
        instance,
        id,
        Changes {
            recipe,
            parts: std::slice::from_ref(recipe),
            confirm: request.confirm.as_deref(),
            replaces: None,
            context: &Value::Null,
        },
        None,
    )
}

/// An edition supplies its edits. Storage, revalidation and atomic publication
/// are shared with installation settings and undo.
pub trait ProgramEdits {
    fn begin(&mut self, target: &str, receipt: &str, stamp: u64) -> (Vec<String>, Option<String>);
    fn edit_scope(
        &self,
        data: &Path,
        reg: &ExecutableRegistration,
        scope: &str,
        key: &str,
        target: &mut Value,
        stack: &mut History,
        remove: Option<&str>,
        undo: Option<&Value>,
    ) -> Result<Vec<Value>>;
    fn programs(&self, plan: &Plan, stack: &mut History) -> Result<()>;
    fn component(
        &self,
        plan: &mut Plan,
        data: &Path,
        exe: &Path,
        pack: &str,
    ) -> Result<Option<Value>>;
    fn conflict(&self, dir: &Path, id: &str, target: &str, changes: &[Value]) -> Option<String>;
}

pub struct Changes<'a> {
    pub recipe: &'a Value,
    pub parts: &'a [Value],
    pub confirm: Option<&'a str>,
    pub replaces: Option<&'a str>,
    pub context: &'a Value,
}

pub fn apply_settings(
    data: &Path,
    instance: &str,
    id: &str,
    request: Changes<'_>,
    extension: &mut dyn ProgramEdits,
) -> Result<Value> {
    transact(data, instance, id, request, Some(extension))
}

fn transact(
    data: &Path,
    instance: &str,
    id: &str,
    request: Changes<'_>,
    mut extension: Option<&mut dyn ProgramEdits>,
) -> Result<Value> {
    let recipe = request.recipe;
    ensure!(recipe["v"] == 1, "Unsupported settings");
    let replace = request.replaces;
    let history_request = recipe["scope"] == "history";
    let removal = recipe["remove"].as_str();
    ensure!(
        history_request || (removal.is_none() && recipe.get("group").is_none()),
        "Invalid removal"
    );
    let undo_only = history_request || recipe.get("undo").is_some();
    ensure!(
        !undo_only || (replace.is_none() && extension.is_none()),
        "Invalid undo"
    );
    let group = recipe["group"].as_str();
    if history_request {
        ensure!(
            recipe["v"] == 1
                && group.is_none_or(
                    |g| removal.is_some() && matches!(g, "launch" | "performance" | "program")
                )
                && recipe.as_object().is_some_and(|r| r.len()
                    == 2 + usize::from(removal.is_some()) + usize::from(group.is_some())),
            "Invalid history request"
        );
    }
    let dir = instance_dir(data, instance);
    let _action = crate::instance::InstanceActionLock::acquire(&dir, instance)?;
    let registrations = crate::instance::registrations_path(&dir);
    let _lock = crate::json_file::lock(&registrations)?;
    let store = read_registrations(&dir)?.context("Missing registrations")?;
    let index = store
        .registrations
        .iter()
        .position(|r| r.id == id)
        .context("Unknown game")?;
    let reg = &store.registrations[index];
    let record = read_instance(&dir)?;
    ensure!(record.instance_id == instance, "Wrong environment");
    let key =
        recipe_key(reg, &store, &record.container_config).context("Not a program registration")?;
    let unique = unique_names(&store).contains(&key);
    let identity = target_id(instance, &record.created_at, reg);
    let document: Value = serde_json::from_slice(&fs::read(dir.join("instance.json"))?)?;
    let raw_store = store.original.as_ref().context("Missing registrations")?;
    let row = &raw_store["registrations"][index];
    let launch_slot = digest(&json!([instance, record.created_at, id]));
    let slot = digest(&json!([instance, record.created_at, id, reg.path]));
    let display_slot = digest(&json!([instance, record.created_at, id, key]));
    let mut launch_history = Layers::read(&row[HISTORY], &identity, "launch", &launch_slot, None)?;
    let mut program_history = Layers::read(
        &row[PROGRAM_HISTORY],
        &identity,
        "program",
        &slot,
        Some(&display_slot),
    )?;
    let mut display_history = Layers::read(
        &document[HISTORY][id],
        &identity,
        "performance",
        &display_slot,
        None,
    )?;
    let groups = [
        ("launch", &launch_history),
        ("performance", &display_history),
        ("program", &program_history),
    ];
    let selected;
    let parts = if history_request {
        let Some(removal) = removal else {
            ensure!(request.confirm.is_none(), "Unexpected confirmation");
            let mut cfg = document["container_config"].clone();
            if unique && let Ok(prefix) = resolve_container_prefix_dir(&dir, &record) {
                let file = launch_env::stats_overlay_conf_path(&prefix);
                if file.try_exists()? {
                    let _overlay = launch_env::lock_overlay(&prefix)?;
                    let mut effective = record.container_config.clone();
                    launch_env::take_overlay_choices(
                        &prefix,
                        &mut effective,
                        &fs::read_to_string(file)?,
                    );
                    merge_game(&mut cfg, &effective, &key)?;
                }
            }
            let ini = if unique
                && program_history.has_ini()
                && matches!(record.status.as_str(), "installed" | "stopped")
            {
                resolve_container_prefix_dir(&dir, &record)
                    .ok()
                    .and_then(|prefix| local_files::program(&dir, &prefix, &store, reg).ok())
                    .and_then(|exe| settings_file::Snapshot::read(&exe).ok())
            } else {
                None
            };
            return Ok(
                json!({"ok":true,"mode":"shell-http","message":"History","targetStamp":target_stamp(&record,reg),"current":history::overview(&launch_history,&display_history,reg,&cfg,&record.container_config,&key,unique && !has_alias(&record.container_config,&key)),"applied":Layers::list(&groups,row,&cfg,&key,unique,ini.as_ref())}),
            );
        };
        selected = groups
            .iter()
            .filter(|(scope, h)| group.is_none_or(|g| g == *scope) && h.contains(removal))
            .map(|(scope, _)| json!({"v":1,"scope":scope,"undo":true}))
            .collect::<Vec<_>>();
        ensure!(!selected.is_empty(), "No matching undo");
        selected.as_slice()
    } else {
        request.parts
    };
    let program = parts.iter().find(|p| p["scope"] == "program");
    if let Some(old) = replace {
        ensure!(
            program.is_none()
                && !launch_history.batch(Some(old))
                && !display_history.batch(Some(old))
                && !program_history.contains(old)
                && (launch_history.contains(old) || display_history.contains(old)),
            "No matching undo"
        );
    }
    ensure!(
        parts.iter().all(|p| matches!(
            p["scope"].as_str(),
            Some("launch" | "performance" | "program")
        )),
        "Invalid recipe scope"
    );
    let _session = program
        .map(|_| crate::instance::idle_session_guard(&dir).context("Program is running"))
        .transpose()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis() as u64;
    let receipt_id = digest(&json!([identity, recipe, request.confirm, stamp]));
    let (ids, batch) = match &mut extension {
        Some(handler) => handler.begin(&identity, &receipt_id, stamp),
        None => (vec![], None),
    };
    let mut files = Vec::new();
    let mut overlay_lock = None;
    let mut edits = Vec::new();
    let mut changes = Vec::new();
    let mut inputs = vec![json!([
        identity,
        recipe,
        raw_store,
        document,
        request.context,
        replace
    ])];
    if !undo_only {
        inputs.push(check_ini(&dir, &record, &store, reg, parts)?);
    }
    if let Some(p) = program {
        ensure!(unique, "Shared program executable");
        ensure!(
            matches!(record.status.as_str(), "installed" | "stopped"),
            "Program must be stopped and unambiguous"
        );
        let prefix = resolve_container_prefix_dir(&dir, &record)?;
        let exe = local_files::program(&dir, &prefix, &store, reg)
            .context("Private program folder required")?;
        let flags = parts
            .iter()
            .find(|p| p["scope"] == "launch")
            .and_then(|p| p["args"].as_array());
        if let Some(full) = p["iniFullscreen"].as_bool() {
            let opposite = if full { "-windowed" } else { "-fullscreen" };
            ensure!(
                !reg.args
                    .iter()
                    .map(|f| f.as_str())
                    .chain(flags.into_iter().flatten().filter_map(Value::as_str))
                    .any(|f| f.trim().eq_ignore_ascii_case(opposite)),
                "Window mode conflict"
            );
        }
        if let Some(fps) = p.get("iniFps") {
            // An in-game edit may be newer than the stored instance.
            let mut effective = record.container_config.clone();
            let file = launch_env::stats_overlay_conf_path(&prefix);
            if file.try_exists()? {
                overlay_lock = Some(launch_env::lock_overlay(&prefix)?);
                let text = fs::read_to_string(file)?;
                launch_env::take_overlay_choices(&prefix, &mut effective, &text);
                inputs.push(json!(digest(&json!(text))));
            }
            let limit = parts
                .iter()
                .find(|p| p["scope"] == "performance")
                .and_then(|p| p.get("fps"))
                .cloned()
                .or_else(|| {
                    effective
                        .game_performance_profiles
                        .get(&key)
                        .filter(|p| p.enabled)
                        .and_then(|p| p.fps)
                        .map(Value::from)
                });
            ensure!(
                limit.as_ref().is_none_or(|cap| cap == fps),
                "Frame rate conflict"
            );
        }
        let bytes = fs::read(&registrations)?;
        let mut rows: Value = serde_json::from_slice(&bytes)?;
        ensure!(&rows == raw_store, "Review the changes again");
        let row = &mut rows["registrations"][index];
        let undo = p.get("undo").is_some();
        let prior = if undo {
            program_history.take_program(removal)?
        } else {
            Value::Null
        };
        let plan = program_plan(
            data,
            &prefix,
            &exe,
            p,
            &prior,
            &identity,
            extension.as_deref(),
        )?;
        if undo {
            program_history.check_restore(&plan.changes, None)?;
        } else {
            if plan.receipt.get("ini").is_some() {
                crate::edition::check_program_ini(
                    data,
                    instance,
                    id,
                    &reg.path,
                    &ini_keys(&plan.receipt)?,
                )?;
            }
            program_history.check_changes(&plan.changes)?;
        }
        if plan
            .files
            .iter()
            .any(|(path, _, _)| path == &prefix.join("user.reg"))
        {
            local_files::unique_program(&prefix, &exe)?;
        }
        let hash =
            |bytes: &Option<Vec<u8>>| bytes.as_ref().map(|b| format!("{:x}", Sha256::digest(b)));
        for (path, before, after) in &plan.files {
            inputs.push(json!([path, hash(before), hash(after)]));
        }
        inputs.push(json!([plan.receipt, plan.changes, record.container_config]));
        if !plan.changes.is_empty()
            || removal.is_some()
            || (!undo && (!plan.receipt.is_null() || p.get("component").is_some()))
        {
            if !undo {
                if let Some(handler) = &extension {
                    handler.programs(&plan, &mut program_history)?;
                } else if !plan.receipt.is_null() {
                    let summary = p
                        .as_object()
                        .unwrap()
                        .iter()
                        .filter(|(k, _)| !matches!(k.as_str(), "scope" | "v"))
                        .map(|(key, value)| json!({"field":key,"after":value}))
                        .collect::<Vec<_>>();
                    program_history.push(
                        plan.receipt.clone(),
                        &receipt_id,
                        stamp,
                        &summary,
                        None,
                    )?;
                }
            }
            let remaining = program_history.finish();
            if remaining.is_null() {
                row.as_object_mut().unwrap().remove(PROGRAM_HISTORY);
            } else {
                row[PROGRAM_HISTORY] = remaining;
            }
            changes.extend(plan.changes);
            files = plan.files;
            edits.push((
                registrations.clone(),
                bytes,
                serde_json::to_vec_pretty(&rows)?,
            ));
        }
    }
    for scope in ["launch", "performance"] {
        let launch = scope == "launch";
        let stack = if launch {
            &mut launch_history
        } else {
            &mut display_history
        };
        let switch = replace.filter(|r| stack.contains(r));
        let undo_recipe = json!({"v":1,"scope":scope,"undo":true});
        let Some(recipe) = parts
            .iter()
            .find(|p| p["scope"] == scope)
            .or_else(|| switch.map(|_| &undo_recipe))
        else {
            continue;
        };
        let undo = if switch.is_some() {
            Some(&undo_recipe)
        } else if recipe.get("undo").is_some() {
            Some(recipe)
        } else {
            None
        };
        let selected = removal.or(switch);
        ensure!(unique || launch, "Shared program executable");
        if !unique && !undo_only {
            ensure!(
                recipe.get("renderer").is_none() && recipe.get("memory").is_none(),
                "Shared renderer or memory setting"
            );
        }
        let path = if launch {
            registrations.clone()
        } else {
            dir.join("instance.json")
        };
        let bytes = fs::read(&path)?;
        let original: Value = serde_json::from_slice(&bytes)?;
        ensure!(
            &original == if launch { raw_store } else { &document },
            "Review the changes again"
        );
        let mut doc = original.clone();
        let mut overlay = None;

        let diff = if launch {
            if let Some((_, _, next)) = edits.iter().find(|(p, _, _)| p == &registrations) {
                doc = serde_json::from_slice(next)?;
            }
            let row = &mut doc["registrations"][index];
            let diff = edit_scope(
                extension.as_deref(),
                &identity,
                data,
                reg,
                scope,
                &key,
                row,
                stack,
                selected,
                undo,
            )?;
            ensure!(
                unique || diff.iter().all(|d| d["field"] == "args"),
                "Shared renderer or memory setting"
            );
            let history = std::mem::take(stack).finish();
            if history.is_null() {
                row.as_object_mut().unwrap().remove(HISTORY);
            } else {
                row[HISTORY] = history;
            }
            serde_json::from_value::<RegistrationStore>(doc.clone())?.validate()?;
            diff
        } else {
            let cfg = &mut doc["container_config"];
            ensure!(cfg.is_object(), "Missing settings");
            ensure!(
                !has_alias(&record.container_config, &key),
                "Ambiguous program name"
            );
            let prefix = resolve_container_prefix_dir(&dir, &record)?;
            let file = launch_env::stats_overlay_conf_path(&prefix);
            let display_settings = (undo.is_some() && stack.touches_display(selected))
                || ["fps", "scale", "resolution", "queue", "latency", "scaling"]
                    .iter()
                    .any(|k| recipe.get(k).is_some());
            if display_settings && file.try_exists()? {
                if overlay_lock.is_none() {
                    overlay_lock = Some(launch_env::lock_overlay(&prefix)?);
                }
                let text = fs::read_to_string(&file)?;
                let mut effective = record.container_config.clone();
                launch_env::take_overlay_choices(&prefix, &mut effective, &text);
                merge_game(cfg, &effective, &key)?;
                overlay = Some((file, text));
            }
            if display_settings
                && recipe.get("undo").is_none()
                && cfg["game_performance_profiles"][&key]["enabled"] == false
            {
                bail!("Enable the game profile first");
            }
            if recipe.get("controller").is_some() {
                ensure!(
                    controller::mac_driver_program_name(&key) == key
                        && store
                            .registrations
                            .iter()
                            .filter_map(|r| key_map::game_layout_key(&r.path))
                            .filter(|name| controller::mac_driver_program_name(name) == key)
                            .count()
                            == 1,
                    "Ambiguous controller target"
                );
            }
            ensure!(
                original[HISTORY].is_null() || original[HISTORY].is_object(),
                "Invalid history"
            );
            let diff = edit_scope(
                extension.as_deref(),
                &identity,
                data,
                reg,
                scope,
                &key,
                cfg,
                stack,
                selected,
                undo,
            )?;
            let history = std::mem::take(stack).finish();
            if history.is_null() {
                if let Some(h) = doc[HISTORY].as_object_mut() {
                    h.remove(id);
                    if h.is_empty() {
                        doc.as_object_mut().unwrap().remove(HISTORY);
                    }
                }
            } else {
                doc[HISTORY][id] = history;
            }
            serde_json::from_value::<InstanceRecord>(doc.clone())?;
            diff
        };
        inputs.push(json!([original, overlay.as_ref().map(|(_, t)| t)]));
        let part_changes = diff.as_slice();
        if part_changes.is_empty() {
            if removal.is_none() && undo_only {
                continue;
            }
            if !launch {
                doc["container_config"] = original["container_config"].clone();
                overlay = None;
            }
        }
        changes.extend_from_slice(part_changes);
        if let Some((file, text)) = overlay {
            let cfg: ContainerConfig = serde_json::from_value(doc["container_config"].clone())?;
            let next = overlay_text(&text, &cfg, &key);
            if next != text {
                edits.push((file, text.into_bytes(), next.into_bytes()));
            }
        }
        if launch {
            edits.retain(|(p, _, _)| p != &registrations);
        }
        edits.push((path, bytes, serde_json::to_vec_pretty(&doc)?));
    }
    let conflict = extension
        .as_ref()
        .and_then(|writer| writer.conflict(&dir, id, &identity, &changes));
    if let Some(stamp) = &conflict {
        inputs.push(json!(["next-launch", stamp]));
    }
    let token = digest(&Value::Array(inputs));
    if let Some(confirm) = request.confirm {
        ensure!(
            (!changes.is_empty() || removal.is_some()) && confirm == token,
            "Review the changes again"
        );
        local_files::publish(files, || crate::json_file::publish_group(edits))?;
        drop(overlay_lock);
        return Ok(
            json!({"ok":true,"mode":"shell-http","message":"Saved","saved":true,"receiptId":receipt_id,"receiptIds":ids,"batchId":batch}),
        );
    }
    let mut result = json!({"ok":true,"mode":"shell-http","message":"Preview","targetStamp":target_stamp(&record,reg),"changes":changes,"token":token});
    if extension.is_some() {
        result["pendingConflict"] = json!(conflict.is_some());
    }
    Ok(result)
}

pub(crate) fn cmd_game_recipe(data: &Path, instance: &str, id: &str, raw: &str) -> Result<()> {
    match plan(data, instance, id, raw) {
        Ok(result) => write_json(&result),
        Err(error)
            if raw.len() <= 16384
                && serde_json::from_str::<Value>(raw).is_ok_and(|r| {
                    r["diagnose"] == true
                        && r["confirm"].is_null()
                        && error.to_string() != "Unknown settings request"
                }) =>
        {
            write_json(
                &json!({"ok":true,"mode":"shell-http","message":"Review","issue":issue(&error)}),
            )
        }
        Err(error) => Err(error),
    }
}

pub fn issue(error: &anyhow::Error) -> &'static str {
    for cause in error.chain().collect::<Vec<_>>().into_iter().rev() {
        return match cause.to_string().as_str() {
            "Program is running"
            | "instance is busy"
            | "Program must be stopped and unambiguous" => "busy",
            "Shared recipe setting" => "other_target",
            "Private program folder required"
            | "Programs share this folder"
            | "Shared program executable"
            | "Shared renderer or memory setting"
            | "Ambiguous program name"
            | "Ambiguous controller target" => "shared",
            "Local component unavailable" => "cache",
            "Settings file unavailable" => "ini",
            "Program defaults unavailable" => "defaults",
            "Window mode conflict"
            | "Frame rate conflict"
            | "Conflicting game flags"
            | "Conflicting settings" => "conflict",
            "Launcher controls the arguments" => "launcher",
            "Enable the game profile first" => "profile",
            "No matching undo" => "missing",
            "Too many applied recipes" => "limit",
            _ => continue,
        };
    }
    "review"
}
