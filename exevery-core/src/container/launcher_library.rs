//! Trusted recipe modules have scoped readers. Community scans run separately.
use super::launcher_updates::Package;
use super::*;
use mlua::{FromLuaMulti, IntoLuaMulti, Lua, LuaSerdeExt, ObjectLike, Table};
use std::{cell::RefCell, rc::Rc};

struct Library {
    lua: Lua,
    package: Option<Package>,
    policy: HostPolicy,
    runner: serde_json::Value,
    view: serde_json::Value,
}

fn build(package: Option<Package>) -> Result<Library> {
    let lua = Lua::new();
    lua.sandbox(true)?;
    lua.set_memory_limit(16 * 1024 * 1024)?;
    let arguments =
        lua.create_function(|_, id: String| Ok(crate::launcher_catalog::profile_arguments(&id)))?;
    let library = lua.create_table()?;
    let modules = lua.create_table()?;
    let recipes = crate::launcher_catalog::RECIPES;
    let extra = package
        .as_ref()
        .filter(|p| !recipes.iter().any(|(id, _)| *id == p.id))
        .map(|p| (p.id.as_str(), p.policy.as_str()));
    for (id, default) in recipes.iter().copied().chain(extra) {
        let code = package
            .as_ref()
            .filter(|p| p.id == id)
            .map_or(default, |p| p.policy.as_str());
        let module = lua
            .load(code)
            .set_mode(mlua::chunk::ChunkMode::Text)
            .set_name(id)
            .call::<Table>((library.clone(), arguments.clone()))?;
        if !module.contains_key("view")? {
            module.set("view", lua.create_table()?)?;
        }
        modules.push(module)?;
    }
    let runner = lua.from_value(
        lua.load(include_str!("runner_policy.luau"))
            .call(modules.clone())?,
    )?;
    let view: serde_json::Value = lua.from_value(
        lua.load(include_str!(
            "../../../apps/web-ui/src/community/libraryRules.luau"
        ))
        .call(modules.clone())?,
    )?;
    let library = lua
        .load(include_str!("launcher_library.luau"))
        .call::<Table>((library, modules))?;
    let policy = lua.from_value(library.call_function("host_policy", ())?)?;
    lua.set_named_registry_value("library", library)?;
    Ok(Library {
        lua,
        package,
        policy,
        runner,
        view,
    })
}

thread_local! {
    static DEFAULT: Rc<Library> = Rc::new(build(None).expect("launcher defaults"));
    static ACTIVE: RefCell<Option<Rc<Library>>> = const { RefCell::new(None) };
}

fn current() -> Rc<Library> {
    ACTIVE
        .with_borrow(Clone::clone)
        .unwrap_or_else(|| DEFAULT.with(Rc::clone))
}

fn with_vm<T>(f: impl FnOnce(&Lua) -> T) -> T {
    f(&current().lua)
}

pub(super) fn policy<T>(f: impl FnOnce(&HostPolicy) -> T) -> T {
    f(&current().policy)
}

pub(super) fn bind_runner(cmd: &mut Command) {
    let active = current();
    cmd.env_remove("EXEVERY_LAUNCHER_RULES");
    if active.package.is_some() {
        cmd.env("EXEVERY_LAUNCHER_RULES", active.runner.to_string());
    }
}

pub(super) fn view() -> serde_json::Value {
    current().view.clone()
}

pub(super) fn runner_defaults() -> serde_json::Value {
    DEFAULT.with(|lib| lib.runner.clone())
}

pub(super) fn active_scan() -> Option<String> {
    current().package.as_ref().map(|p| p.scan.clone())
}

pub(super) fn verified_scan(source: &str) -> bool {
    current()
        .package
        .as_ref()
        .is_some_and(|p| p.scan.trim() == source.trim())
}

pub(crate) struct Scope(Option<Rc<Library>>);
impl Drop for Scope {
    fn drop(&mut self) {
        ACTIVE.replace(self.0.take());
    }
}

pub(crate) fn enter(dir: &Path, record: &InstanceRecord) -> Result<Scope> {
    let next = super::launcher_updates::active(dir, record)?
        .map(|p| build(Some(p)))
        .transpose()?
        .map(Rc::new);
    Ok(Scope(ACTIVE.replace(next)))
}

pub(super) fn check(package: Package) -> Result<()> {
    let lib = build(Some(package))?;
    let table: Table = lib.lua.named_registry_value("library")?;
    table.call_function::<Table>("shell_policy", ())?;
    Ok(())
}

pub(super) fn call<T: FromLuaMulti>(name: &str, args: impl IntoLuaMulti) -> T {
    with_vm(|lua| {
        let library: Table = lua.named_registry_value("library").expect("library");
        library
            .call_function(name, args)
            .expect("verified launcher rule")
    })
}

pub(super) fn decode<T: serde::de::DeserializeOwned>(name: &str, args: impl IntoLuaMulti) -> T {
    let value: mlua::Value = call(name, args);
    with_vm(|lua| lua.from_value(value).expect("verified launcher data"))
}

/// Only verified policy receives probes, scoped to this prefix and this call.
pub(super) fn resolve<T: FromLuaMulti>(prefix: &Path, name: &str, args: impl IntoLuaMulti) -> T {
    with_vm(|lua| {
        let roots = [("C:".to_string(), prefix.join("drive_c"))];
        lua.scope(|scope| {
            let probes = lua.create_table()?;
            probes.set(
                "file",
                scope.create_function(|_, path: String| {
                    Ok(super::scan::installed_file(&roots, &path).is_some())
                })?,
            )?;
            probes.set(
                "directory",
                scope.create_function(|_, path: String| {
                    Ok(super::scan::installed_path(&roots, &path).is_some_and(|p| p.is_dir()))
                })?,
            )?;
            probes.set(
                "user_handler",
                scope.create_function(|_, (scheme, path): (String, String)| {
                    Ok(super::scan::user_handler(prefix, &scheme, &path))
                })?,
            )?;
            probes.set(
                "remove_incomplete",
                scope.create_function(|_, path: String| {
                    if let Some(file) = super::scan::installed_file(&roots, &path)
                        && let Ok(base) = roots[0].1.canonicalize()
                        && let Ok(rel) = file.strip_prefix(&roots[0].1)
                        && file.canonicalize().ok() == Some(base.join(rel))
                    {
                        let _ = fs::remove_file(file);
                    }
                    Ok(())
                })?,
            )?;
            probes.set(
                "fields",
                lua.create_function(super::library_scan::protobuf)?,
            )?;
            probes.set(
                "bytes",
                scope.create_function(|lua, path: String| {
                    super::scan::installed_file(&roots, &path)
                        .and_then(|p| super::catalog_readers::read_bounded(&p, 8 << 20))
                        .map(|bytes| lua.create_string(bytes))
                        .transpose()
                })?,
            )?;
            probes.set(
                "user_value_present",
                scope.create_function(|_, (key, name): (String, String)| {
                    let Ok(hive) = fs::read_to_string(prefix.join("user.reg")) else {
                        return Ok(None);
                    };
                    let key = key.replace('\\', r"\\");
                    let field = format!("\"{name}\"");
                    let mut active = false;
                    for line in hive.lines().map(str::trim) {
                        if line.starts_with('[') {
                            active = line
                                .strip_prefix('[')
                                .and_then(|s| s.split_once(']'))
                                .is_some_and(|(k, _)| k.eq_ignore_ascii_case(&key));
                        } else if active
                            && line
                                .split_once('=')
                                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(&field))
                        {
                            return Ok(Some(true));
                        }
                    }
                    Ok(Some(false))
                })?,
            )?;
            let library: Table = lua.named_registry_value("library")?;
            let mut values = args.into_lua_multi(lua)?;
            values.push_front(mlua::Value::Table(probes));
            library.call_function(name, values)
        })
        .expect("verified launcher paths")
    })
}

pub(super) fn registry_games(
    prefix: &Path,
    roots: &[(String, PathBuf)],
    rule: &super::launcher_rules::Rule,
    client: Option<&str>,
) -> Vec<DiscoveredContainerGame> {
    type Query = (String, Vec<String>, BTreeMap<String, String>);
    with_vm(|lua| {
        lua.scope(|scope| {
            let read = lua.create_table()?;
            read.set(
                "rows",
                scope.create_function(|lua, (hive, parents, columns): Query| {
                    lua.to_value(&super::launcher_rules::rows(
                        prefix, &hive, parents, columns,
                    ))
                })?,
            )?;
            read.set(
                "owner",
                scope.create_function(|_, scheme: String| {
                    Ok(super::session::uri_handler_path(prefix, &scheme))
                })?,
            )?;
            read.set(
                "size",
                scope.create_function(|_, path: String| {
                    Ok(super::library_scan::public_file_size(roots, &path))
                })?,
            )?;
            let library: Table = lua.named_registry_value("library")?;
            let rows =
                library.call_function("registry_games", (read, lua.to_value(rule)?, client))?;
            lua.from_value(rows)
        })
    })
    .expect("bundled registry scan")
}

#[derive(Deserialize)]
pub(super) struct Registration {
    pub prefer_link: bool,
    pub legacy_prefix: Option<String>,
    pub current_prefix: Option<String>,
}

pub(super) fn registration(store: &str, registry: bool, link: bool) -> Registration {
    let result = call("registration", (store, registry, link));
    with_vm(|lua| lua.from_value(result).expect("registration policy"))
}

#[derive(Deserialize)]
pub(crate) struct Client {
    pub id: String,
    pub store: String,
    pub prefix: String,
    pub scheme: String,
    pub programs: Vec<String>,
    pub registration: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostPolicy {
    pub clients: Vec<Client>,
    pub windows: Vec<String>,
    pub dpi_unaware: Vec<String>,
    pub crash_reports: Vec<String>,
    pub account_folders: Vec<String>,
    pub log_folders: Vec<String>,
    pub reserved_schemes: Vec<String>,
}

pub(crate) static POLICY: std::sync::LazyLock<HostPolicy> =
    std::sync::LazyLock::new(|| build(None).expect("launcher defaults").policy);

fn program(path: &str) -> Option<String> {
    path.rsplit(['/', '\\']).next().map(str::to_ascii_lowercase)
}

#[derive(Default)]
pub(super) struct Inventory {
    pub install_link: Option<InstallLink>,
    pub prefix: Option<String>,
    pub games: Vec<DiscoveredContainerGame>,
    pub watch_files: Vec<String>,
    pub artwork: BTreeMap<String, BTreeMap<String, String>>,
    pub listed: Vec<(String, HashSet<String>)>,
    pub exclude: Option<regex::Regex>,
    pub icons: BTreeMap<String, String>,
}

pub(super) fn discover(
    prefix: &Path,
    roots: &[(String, PathBuf)],
    client: Option<&ExecutableRegistration>,
    registrations: &[ExecutableRegistration],
    rules: &[super::launcher_rules::Rule],
    source: Option<&str>,
    preset: Option<&str>,
    drives: bool,
) -> Result<Inventory> {
    use std::cell::RefCell;
    let name = client.and_then(|c| program(&c.path));
    let own = name.as_deref().and_then(super::library_scan::launcher_of);
    let mut found = Inventory::default();
    let scan = |source: &str, found: &mut Inventory| {
        super::library_scan::scan(prefix, roots, client, registrations, source, drives, found)
    };
    if let Some(source) = source {
        found.prefix = Some("library-".into());
        // Earlier catalog recipes saved a reference instead of embedding Luau.
        // Resolve only the exact reference for this client, never a script body.
        let source = own
            .and_then(|id| {
                let text = source.trim();
                (text.strip_prefix("-- exevery-official-scan: ") == Some(id)
                    || (text == "-- Games come from the launcher's registry record."
                        && name
                            .as_ref()
                            .is_some_and(|program| rules.iter().any(|r| r.is_for(program)))))
                .then(|| crate::launcher_catalog::library_script(id))
                .flatten()
            })
            .unwrap_or(source);
        scan(source, &mut found)?;
        let mut ids = HashSet::new();
        anyhow::ensure!(
            found
                .games
                .iter()
                .filter(|g| g.store == "library")
                .all(|g| ids.insert(g.id.clone())),
            "Duplicate library registration"
        );
    } else {
        // An environment installed without a saved script runs the one its
        // launcher's recipe carries, on C: unless the user allowed more. A store's entries count too:
        // its script also drops the stale ones.
        let mut programs: Vec<String> = name.clone().into_iter().collect();
        programs.extend(registrations.iter().filter_map(|r| program(&r.path)));
        for client in current()
            .policy
            .clients
            .iter()
            .filter(|c| c.registration.is_some())
        {
            if preset == Some(client.id.as_str())
                || registrations
                    .iter()
                    .any(|r| r.id.starts_with(&client.prefix))
            {
                programs.extend(client.programs.first().cloned());
            }
        }
        let mut done = HashSet::new();
        for launcher in programs
            .iter()
            .filter_map(|p| super::library_scan::launcher_of(p))
        {
            if !done.insert(launcher) {
                continue;
            }
            let active = current();
            if let Some(script) = active
                .package
                .as_ref()
                .filter(|p| p.id == launcher)
                .map(|p| p.scan.as_str())
                .or_else(|| crate::launcher_catalog::library_script(launcher))
            {
                scan(script, &mut found)?;
            }
        }
    }
    // A launcher known only by a registry record has no script to run.
    if source.is_none()
        && own.is_none()
        && found.games.is_empty()
        && let Some(name) = name.as_deref()
        && let Some(rule) = rules.iter().find(|r| r.is_for(name))
    {
        found
            .watch_files
            .extend(["user.reg".into(), "system.reg".into()]);
        found.prefix = Some(rule.id_prefix().into());
        let allowed: Vec<_> = roots
            .iter()
            .filter(|(d, _)| drives || d.eq_ignore_ascii_case("C:"))
            .cloned()
            .collect();
        found.games = super::launcher_rules::games(rule, prefix, &allowed, client);
    }
    let artwork_roots: Vec<_> = roots
        .iter()
        .filter(|(letter, _)| {
            letter.eq_ignore_ascii_case("C:")
                || (drives && super::library_scan::public_drive(roots, letter))
        })
        .cloned()
        .collect();
    let output = RefCell::new(found);
    with_vm(|lua| {
        lua.scope(|scope| {
            let read = lua.create_table()?;
            read.set(
                "list",
                scope.create_function(|_, p: String| {
                    output.borrow_mut().watch_files.push(p.clone());
                    let entries = super::scan::installed_path(&artwork_roots, &p)
                        .and_then(|d| fs::read_dir(d).ok());
                    Ok(entries
                        .into_iter()
                        .flatten()
                        .flatten()
                        .take(1024)
                        .filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()))
                        .map(|e| format!("{p}/{}", e.file_name().to_string_lossy()))
                        .collect::<Vec<_>>())
                })?,
            )?;
            let library: Table = lua.named_registry_value("library")?;
            // No borrow across calls into the recipe. An image lookup can also add watches.
            let games = {
                let scan = output.borrow();
                scan.games
                    .iter()
                    .filter(|game| game.install_dir.is_some() || scan.icons.contains_key(&game.id))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            for game in games {
                let icon = output.borrow().icons.get(&game.id).cloned();
                let mut images: BTreeMap<String, String> = library.call_function(
                    "artwork",
                    (
                        read.clone(),
                        &*game.store,
                        game.store_app_id,
                        game.install_dir,
                        icon,
                    ),
                )?;
                images
                    .retain(|_, path| super::scan::installed_file(&artwork_roots, path).is_some());
                if let Some(icon) = images.get("icon") {
                    output
                        .borrow_mut()
                        .icons
                        .insert(game.id.clone(), icon.clone());
                } else {
                    output.borrow_mut().icons.remove(&game.id);
                }
                if !images.is_empty() {
                    let mut result = output.borrow_mut();
                    result.watch_files.extend(images.values().cloned());
                    result.artwork.entry(game.id).or_default().extend(images);
                }
            }
            Ok::<(), mlua::Error>(())
        })
    })?;
    let mut result = output.into_inner();
    result.watch_files.sort();
    result.watch_files.dedup();
    let mut seen = HashSet::new();
    result.games.retain(|game| seen.insert(game.id.clone()));
    Ok(result)
}

#[derive(Deserialize)]
pub(super) struct Preset {
    pub id: String,
    pub label: String,
    pub path: String,
    #[serde(default)]
    pub args: Vec<String>,
}

pub(super) fn preset(id: &str, active_path: &str, launching: bool) -> Option<Preset> {
    let result: Option<Table> = call("preset", (id, active_path, launching));
    result.map(|row| {
        with_vm(|lua| {
            lua.from_value(mlua::Value::Table(row))
                .expect("verified launcher preset")
        })
    })
}
