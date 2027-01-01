//! Validate stored settings and restore only values still owned by a receipt.
use super::*;
pub fn target_id(instance: &str, created: &str, reg: &ExecutableRegistration) -> String {
    let route = reg.launch_override.as_ref();
    let store = route.and_then(|r| r.store_app_id.as_deref());
    let catalog = route.and_then(|r| r.epic_catalog_id.as_deref());
    let uri = route
        .and_then(|r| r.launch_uri.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut fields = json!([instance, created, reg.id, reg.path, store]);
    let (app, route): (Option<String>, Option<String>) = uri
        .map(|value| super::super::launcher_library::call("identity", value))
        .unwrap_or_default();
    if catalog.is_some() || (uri.is_some() && (app.is_none() || app.as_deref() != store)) {
        fields.as_array_mut().unwrap().push(json!([route, catalog]));
    }
    digest(&fields)
}

pub fn check_ini(
    dir: &Path,
    record: &InstanceRecord,
    store: &RegistrationStore,
    reg: &ExecutableRegistration,
    parts: &[Value],
) -> Result<Value> {
    let get = |scope: &str| parts.iter().find(|p| p["scope"] == scope);
    let fps = get("performance").and_then(|p| p.get("fps"));
    let full = get("launch")
        .and_then(|p| p["args"].as_array())
        .and_then(|flags| {
            flags
                .iter()
                .find_map(|f| match f.as_str()?.to_ascii_lowercase().as_str() {
                    "-windowed" => Some(false),
                    "-fullscreen" => Some(true),
                    _ => None,
                })
        });
    if fps.is_none() && full.is_none() {
        return Ok(Value::Null);
    }
    let Some(raw) = store.original.as_ref() else {
        return Ok(Value::Null);
    };
    let index = store
        .registrations
        .iter()
        .position(|r| r.id == reg.id)
        .context("Unknown game")?;
    let prior = &raw["registrations"][index][PROGRAM_HISTORY];
    let target = target_id(&record.instance_id, &record.created_at, reg);
    let slot = digest(&json!([
        record.instance_id,
        record.created_at,
        reg.id,
        reg.path
    ]));
    let history = Layers::read(prior, &target, "program", &slot, None)?;
    let mut checks = Vec::new();
    let mut ini = None;
    for (name, wanted, error) in [
        ("iniFps", fps.cloned(), "Frame rate conflict"),
        (
            "iniFullscreen",
            full.map(Value::Bool),
            "Window mode conflict",
        ),
    ] {
        let Some(wanted) = wanted else { continue };
        if get("program").is_some_and(|p| p.get(name).is_some()) {
            continue;
        }
        let Some(receipt) = history.ini(name) else {
            continue;
        };
        if ini.is_none() {
            let prefix = resolve_container_prefix_dir(dir, record)?;
            let exe = local_files::program(dir, &prefix, store, reg)
                .context("Private program folder required")?;
            ini = Some(settings_file::Snapshot::read(&exe).context("Settings file unavailable")?);
        }
        let value = ini
            .as_ref()
            .unwrap()
            .current(receipt, name)
            .context("Settings file unavailable")?;
        ensure!(value == wanted, "{error}");
        checks.push(value);
    }
    Ok(json!(checks))
}

pub fn restore_scope(
    _data: &Path,
    reg: &ExecutableRegistration,
    scope: &str,
    key: &str,
    target: &mut Value,
    stack: &mut Layers,
    remove: Option<&str>,
    undo: Option<&Value>,
    identity: &str,
) -> Result<Vec<Value>> {
    let launch = scope == "launch";
    let mut diff = vec![];
    if let Some(undo) = undo {
        let batch = stack.batch(remove);
        loop {
            let old = stack.take(remove, launch, key, target)?;
            let changes = restore(reg, undo, launch, key, target, &old, identity)?;
            let changes = changes.as_array().context("Invalid preview")?;
            stack.check_restore(changes, launch.then_some(&target["args"]))?;
            diff.extend_from_slice(changes);
            if !batch || !stack.batch(remove) {
                break;
            }
        }
    }
    Ok(diff)
}
pub(super) fn edit_scope(
    extension: Option<&dyn ProgramEdits>,
    identity: &str,
    data: &Path,
    reg: &ExecutableRegistration,
    scope: &str,
    key: &str,
    target: &mut Value,
    stack: &mut Layers,
    remove: Option<&str>,
    undo: Option<&Value>,
) -> Result<Vec<Value>> {
    if let Some(writer) = extension {
        return writer.edit_scope(data, reg, scope, key, target, stack, remove, undo);
    }
    ensure!(undo.is_some(), "Expected an undo request");
    restore_scope(data, reg, scope, key, target, stack, remove, undo, identity)
}
