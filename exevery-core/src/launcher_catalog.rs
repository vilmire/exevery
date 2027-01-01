//! Bundled launcher declarations are read locally, including for offline search.
//! The browser uses a static projection of these records for synchronous views.
use mlua::{Lua, LuaSerdeExt};
use serde_json::Value;
use std::sync::LazyLock;

include!(concat!(env!("OUT_DIR"), "/launchers.rs"));

pub(crate) fn is_profile(id: &str) -> bool {
    PROFILES.iter().any(|(slug, _)| *slug == id)
}

/// The script a launcher's recipe carries to list its games.
pub(crate) fn library_script(id: &str) -> Option<&'static str> {
    LIBRARIES
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, script)| *script)
}

pub(crate) fn profile_arguments(id: &str) -> Vec<String> {
    static ARGS: LazyLock<std::collections::BTreeMap<&str, Vec<String>>> = LazyLock::new(|| {
        PROFILES
            .iter()
            .map(|&(slug, source)| (slug, crate::install_recipe::Recipe::launch_args(source)))
            .collect()
    });
    ARGS.get(id).cloned().unwrap_or_default()
}

/// The small, shareable part of a launcher recipe. Never copy a download
/// address, an installer action or a registry rule into a community reference.
pub fn launcher_declarations(slug: &str) -> Option<String> {
    let (_, source) = SOURCES.iter().chain(PROFILES).find(|(id, _)| *id == slug)?;
    Some(
        source
            .lines()
            .take_while(|line| !line.starts_with("return {"))
            .filter(|line| {
                [
                    "client(",
                    "format(",
                    "entry(",
                    "language(",
                    "folder(",
                    "loopback(",
                ]
                .iter()
                .any(|prefix| line.starts_with(prefix))
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn catalog() -> mlua::Result<Value> {
    let lua = Lua::new();
    lua.sandbox(true)?;
    let env = lua.create_table()?;
    // Portable declarations are consumed by the installer worker.
    for name in ["client", "entry", "language", "folder", "loopback"] {
        env.set(name, lua.create_function(|_, _: String| Ok(()))?)?;
    }
    env.set_readonly(true);
    let mut entries = Vec::new();
    for &(id, source) in SOURCES {
        let row: Value = lua.from_value(
            lua.load(source)
                .set_name(id)
                .set_environment(env.clone())
                .eval()?,
        )?;
        if row["id"] != id {
            return Err(mlua::Error::runtime("launcher id mismatch"));
        }
        entries.push(row);
    }
    Ok(Value::Array(entries))
}

pub(crate) static CATALOG: LazyLock<Value> =
    LazyLock::new(|| catalog().expect("bundled Luau catalog"));

pub(crate) static PROFILE_SCHEMES: LazyLock<Vec<&str>> = LazyLock::new(|| {
    #[derive(serde::Deserialize)]
    struct Entry<'a> {
        #[serde(borrow)]
        schemes: Vec<&'a str>,
    }
    let settings: Vec<Entry> = serde_json::from_str(include_str!(
        "../../apps/web-ui/src/app/launcherSettings.json"
    ))
    .expect("bundled launcher links");
    settings.into_iter().flat_map(|e| e.schemes).collect()
});

pub(crate) static INSTALLER_POLICIES: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../apps/web-ui/src/community/installerPolicies.json"
    ))
    .expect("installer policies")
});

/// Offer the same user-facing installation language as an authored recipe.
/// Keep the original publisher URL out of ordinary community references.
pub fn official_launchers() -> Vec<Value> {
    SOURCES
        .iter()
        .chain(PROFILES)
        .filter_map(|&(id, text)| {
            let entry = CATALOG.as_array()?.iter().find(|e| e["id"] == id);
            let mut source = launcher_declarations(id)?;
            if PROFILES.iter().any(|(slug, _)| *slug == id) {
                source = text.trim().to_owned();
            } else if let Some(file) = entry.and_then(|e| e.get("installer")) {
                let page = entry?.get("downloadPage")?;
                source.push_str(&format!(
                    "\ninstall.download_page({}, {page})",
                    file["filename"]
                ));
            }
            let policy = &INSTALLER_POLICIES[id];
            if let Some(terms) = policy.get("terms") {
                source = format!("install.terms({terms})\n{source}");
            }
            let name = entry.and_then(|e| e["name"].as_str()).unwrap_or(id);
            Some(serde_json::json!({"id":id,"name":name,"source":source}))
        })
        .collect()
}
