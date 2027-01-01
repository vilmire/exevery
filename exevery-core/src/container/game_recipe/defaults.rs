// Launcher rules can propose only these two environment defaults. A change
// must never rewrite a registration, a per-program override or its history.
use super::*;

fn review_stamp(
    record: &InstanceRecord,
    store: &RegistrationStore,
    cfg: &ContainerConfig,
) -> String {
    let rows: Vec<_> = store
        .registrations
        .iter()
        .map(|reg| {
            let route = reg.launch_override.as_ref();
            json!([
                reg.id,
                reg.path,
                reg.label,
                route.and_then(|r| r.store_app_id.as_deref()),
                route.and_then(|r| r.launch_uri.as_deref()),
                route.and_then(|r| r.epic_catalog_id.as_deref()),
                route.and_then(|r| r.prefer_direct_exe),
                route.and_then(|r| r.install_dir.as_deref()),
                route.and_then(|r| r.graphics_backend)
            ])
        })
        .collect();
    let mut limits: Vec<_> = cfg.game_display_limits.iter().collect();
    limits.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    digest(&json!([
        record.instance_id,
        record.created_at,
        record.prefix_path_override,
        store.primary_registration_id,
        cfg.graphics_backend,
        cfg.display_resolution_limit,
        limits,
        rows
    ]))
}

pub(super) fn plan(data: &Path, instance: &str, id: &str, request: &Request) -> Result<Value> {
    let recipe = &request.recipe;
    let fields = recipe.as_object().context("Invalid defaults")?;
    ensure!(
        recipe["v"] == 1
            && fields.len() > 2
            && fields
                .keys()
                .all(|k| matches!(k.as_str(), "v" | "scope" | "renderer" | "resolution")),
        "Invalid defaults"
    );
    let dir = instance_dir(data, instance);
    let _action = crate::instance::InstanceActionLock::acquire(&dir, instance)?;
    let _lock = crate::json_file::lock(&crate::instance::registrations_path(&dir))?;
    let record = read_instance(&dir)?;
    ensure!(
        record.instance_id == instance && matches!(record.status.as_str(), "installed" | "stopped"),
        "Program is running"
    );
    let store = read_registrations(&dir)?.context("Missing registrations")?;
    let reg = store.primary_registration()?;
    ensure!(reg.id == id, "Wrong installation");
    let _idle = crate::instance::idle_session_guard(&dir)?;
    let prefix = resolve_container_prefix_dir(&dir, &record)?;
    let path = dir.join("instance.json");
    let bytes = fs::read(&path)?;
    let mut document: Value = serde_json::from_slice(&bytes)?;
    let overlay = launch_env::stats_overlay_conf_path(&prefix);
    let _overlay = launch_env::lock_overlay(&prefix)?;
    let mut cfg = record.container_config.clone();
    let text = if overlay.try_exists()? {
        let text = fs::read_to_string(&overlay)?;
        launch_env::take_overlay_choices(&prefix, &mut cfg, &text);
        Some(text)
    } else {
        None
    };
    let stamp = review_stamp(&record, &store, &cfg);
    let mut changes = Vec::new();
    let mut edits = Vec::new();
    for (field, key, before) in [
        ("renderer", "graphics_backend", json!(cfg.graphics_backend)),
        (
            "resolution",
            "display_resolution_limit",
            json!(cfg.display_resolution_limit),
        ),
    ] {
        let Some(value) = recipe.get(field) else {
            continue;
        };
        let after = proposed(data, reg, field, value, &before)?;
        if before == after {
            continue;
        }
        document["container_config"][key] = after.clone();
        changes.push(json!({"field":field,"before":before,"after":after}));
        if field == "resolution"
            && let Some(old) = &text
        {
            let mut next: String = old
                .split_inclusive('\n')
                .filter(|line| !line.starts_with("display_resolution_limit="))
                .collect();
            if !next.is_empty() && !next.ends_with('\n') {
                next.push('\n');
            }
            next.push_str(&format!(
                "display_resolution_limit={}\n",
                after.as_str().context("Invalid resolution")?
            ));
            edits.push((overlay.clone(), old.as_bytes().to_vec(), next.into_bytes()));
        }
    }
    let token = digest(&json!(["defaults", stamp, recipe, changes]));
    if let Some(confirm) = request.confirm.as_deref() {
        ensure!(
            confirm == token && !changes.is_empty(),
            "Review the changes again"
        );
        serde_json::from_value::<InstanceRecord>(document.clone())?;
        edits.push((path, bytes, serde_json::to_vec_pretty(&document)?));
        crate::json_file::publish_group(edits)?;
        return Ok(json!({"ok":true,"mode":"shell-http","message":"Saved","saved":true}));
    }
    Ok(
        json!({"ok":true,"mode":"shell-http","message":"Preview","changes":changes,"targetStamp":stamp,"token":token}),
    )
}
