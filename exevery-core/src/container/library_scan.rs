//! Per-installation scans run in a fresh, read-only VM. Only the host commits
//! results, after the whole scan succeeds. Paths in the contract are guest paths.
use super::catalog_readers as formats;
use super::launcher_library::Inventory;
use super::*;
use mlua::{Lua, LuaSerdeExt, Table, VmState, chunk::ChunkMode};
use std::{
    cell::{Cell, RefCell},
    io::Read,
    time::{Duration, Instant},
};

/// The launcher whose names a script records its games under.
struct Store {
    name: String,
    prefix: String,
    /// The link scheme a launcher the app knows answers to.
    scheme: Option<String>,
    bundled: bool,
}

/// What a script asks for in the comment lines it starts with. Every recipe,
/// the app's or a user's, is read the same way.
///
/// `-- games: gog` records games as that launcher's.
/// `-- appdata: Local/Vendor/App` reads that folder below each user's AppData.
#[derive(Default)]
struct Declared {
    store: Option<Store>,
    appdata: Vec<String>,
}

/// Folders that hold sign-ins of browsers and of Windows itself.
fn open_appdata(folder: &str) -> bool {
    let parts: Vec<&str> = folder.split('/').collect();
    let is = |at: usize, name: &str| parts.get(at).is_some_and(|p| p.eq_ignore_ascii_case(name));
    if !(is(0, "Local") || is(0, "Roaming"))
        || parts.len() < 2
        || !folder.is_ascii()
        || parts
            .iter()
            .any(|p| matches!(*p, "" | "." | "..") || p.contains([':', '\\']))
    {
        return false;
    }
    if is(1, "Microsoft") {
        return is(2, "Windows") && is(3, "Start Menu");
    }
    ![
        "Google",
        "Mozilla",
        "BraveSoftware",
        "Opera Software",
        "Vivaldi",
        "Packages",
        "Temp",
    ]
    .iter()
    .any(|name| is(1, name))
}

fn declared(source: &str) -> mlua::Result<Declared> {
    let mut out = Declared::default();
    // Plain spaces only, so the install screen reads the same lines.
    let blank = |c: char| c == ' ' || c == '\t' || c == '\r';
    for line in source.lines().map(|l| l.trim_matches(blank)) {
        let Some(comment) = line.strip_prefix("--") else {
            if line.is_empty() {
                continue;
            }
            break;
        };
        let comment = comment.trim_matches(blank);
        if let Some(name) = comment.strip_prefix("games:") {
            let name = name.trim();
            let known = super::launcher_library::policy(|p| {
                p.clients
                    .iter()
                    .find(|c| c.store == name)
                    .map(|c| (c.id.clone(), c.prefix.clone(), c.scheme.clone()))
            });
            let named = (2..=24).contains(&name.len())
                && name != "library"
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            if !named || out.store.is_some() {
                return Err(mlua::Error::runtime("Invalid library declaration"));
            }
            out.store = Some(Store {
                name: name.into(),
                prefix: known
                    .as_ref()
                    .map_or_else(|| format!("{name}-"), |k| k.1.clone()),
                scheme: known.as_ref().map(|k| k.2.clone()),
                bundled: super::launcher_library::verified_scan(source)
                    || known
                        .and_then(|c| crate::launcher_catalog::library_script(&c.0))
                        .is_some_and(|script| script.trim() == source.trim()),
            });
        } else if let Some(folder) = comment.strip_prefix("appdata:") {
            let folder = folder.trim().trim_end_matches('/');
            if !open_appdata(folder) || out.appdata.len() >= 8 {
                return Err(mlua::Error::runtime("Invalid library declaration"));
            }
            out.appdata.push(folder.into());
        }
    }
    Ok(out)
}

pub(super) fn launcher_of(program: &str) -> Option<&'static str> {
    super::launcher_library::POLICY
        .clients
        .iter()
        .find(|c| c.programs.iter().any(|p| p == program))
        .map(|c| c.id.as_str())
        .or_else(|| {
            crate::launcher_catalog::CATALOG
                .as_array()?
                .iter()
                .find_map(|row| {
                    let exe = row.get("detect")?.get("launcherExe")?.as_str()?;
                    let id = row.get("id")?.as_str()?;
                    (exe.eq_ignore_ascii_case(program)
                        && crate::launcher_catalog::library_script(id).is_some())
                    .then_some(id)
                })
        })
}

#[derive(Deserialize)]
struct Scan {
    instance_id: String,
    created_at: String,
    source: String,
    /// Present when the recipe asks to read connected drives: whether the user
    /// allowed it.
    #[serde(default)]
    drives: Option<bool>,
}

pub(super) struct Saved {
    pub source: String,
    pub drives: bool,
    /// None when the recipe never asked for other drives.
    pub drive_access: Option<bool>,
}

pub(super) fn load(dir: &Path, record: &InstanceRecord) -> Result<Option<Saved>> {
    let file = dir.join("library-scan.json");
    let meta = match file.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        m => m?,
    };
    anyhow::ensure!(
        meta.is_file() && meta.len() <= 64 * 1024,
        "Invalid library scan"
    );
    let scan: Scan = serde_json::from_reader(fs::File::open(file)?.take(65537))?;
    anyhow::ensure!(
        scan.instance_id == record.instance_id
            && scan.created_at == record.created_at
            && !scan.source.trim().is_empty()
            && scan.source.len() <= 16384,
        "Invalid library binding"
    );
    Ok(Some(Saved {
        drives: scan.drives == Some(true),
        drive_access: scan.drives,
        source: scan.source,
    }))
}

/// Changes the user's answer. A recipe that never asked cannot be given
/// access. An environment without a saved script keeps its launcher's own.
pub(super) fn set_drive_access(
    dir: &Path,
    record: &InstanceRecord,
    program: Option<&str>,
    allowed: bool,
) -> Result<()> {
    let file = dir.join("library-scan.json");
    let scan = match load(dir, record)? {
        Some(saved) => {
            anyhow::ensure!(
                saved.drive_access.is_some(),
                "This environment's recipe does not read other drives"
            );
            let mut scan: serde_json::Value =
                serde_json::from_reader(fs::File::open(&file)?.take(65537))?;
            scan["drives"] = allowed.into();
            scan
        }
        None => {
            let preset = record.container_config.store_preset.as_deref();
            let source = program
                .and_then(launcher_of)
                .or(preset)
                .and_then(crate::launcher_catalog::library_script)
                .context("This environment's recipe does not read other drives")?;
            serde_json::json!({"instance_id":record.instance_id,"created_at":record.created_at,
                               "source":source,"drives":allowed})
        }
    };
    let next = dir.join("library-scan.json.tmp");
    fs::write(&next, serde_json::to_vec(&scan)?)?;
    fs::rename(next, file)?;
    Ok(())
}

// Decode length-delimited fields. Recipes supply all message and field numbers.
fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut out = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*i)?;
        *i += 1;
        out |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(out);
        }
    }
    None
}
/// (field number, payload) for each length-delimited field; others skipped.
fn fields(b: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let key = varint(b, &mut i)?;
        match key & 7 {
            0 => {
                varint(b, &mut i)?;
            }
            1 => i = i.checked_add(8)?,
            2 => {
                let len = usize::try_from(varint(b, &mut i)?).ok()?;
                let end = i.checked_add(len)?;
                if out.len() >= 65536 {
                    return None;
                }
                out.push((key >> 3, b.get(i..end)?));
                i = end;
            }
            5 => i = i.checked_add(4)?,
            _ => return None,
        }
    }
    (i == b.len()).then_some(out)
}
pub(super) fn protobuf(lua: &Lua, (bytes, number): (mlua::LuaString, u64)) -> mlua::Result<Table> {
    let data = bytes.as_bytes();
    if data.len() > 8 * 1024 * 1024 {
        return Err(invalid());
    }
    let table = lua.create_table()?;
    for (n, v) in fields(&data).unwrap_or_default() {
        if n == number {
            table.raw_push(lua.create_string(v)?)?;
        }
    }
    Ok(table)
}

fn public_root(roots: &[(String, PathBuf)], first: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let denied = ["users", "windows"];
    if !first.is_ascii() || denied.iter().any(|name| first.eq_ignore_ascii_case(name)) {
        return false;
    }
    let Some((_, drive)) = roots.iter().find(|(d, _)| d.eq_ignore_ascii_case("C:")) else {
        return false;
    };
    // Watch missing directories, but never follow an alias into a private tree.
    let candidate = match drive.join(first).symlink_metadata() {
        Ok(meta) if !meta.is_symlink() => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
        _ => return false,
    };
    denied.iter().all(|name| match drive.join(name).metadata() {
        Ok(meta) => (meta.dev(), meta.ino()) != (candidate.dev(), candidate.ino()),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    })
}

/// Which paths a script may read. Z: is the whole Mac and is never one of them.
#[derive(Clone, Copy)]
struct Reach<'a> {
    /// The connected drives the user allowed, besides C:.
    drives: bool,
    /// The folders below a user's AppData the script declares.
    data: &'a [String],
}

fn well_formed(path: &str) -> bool {
    let Some((drive, rel)) = path.split_once(":/") else {
        return false;
    };
    drive.len() == 1
        && drive.as_bytes()[0].is_ascii_alphabetic()
        && path.len() <= 1024
        && !path.chars().any(char::is_control)
        && rel
            .split('/')
            .all(|s| !matches!(s, "" | "." | "..") && !s.contains([':', '\\']))
}

/// Below C:/users only the names of the users and the folders the script
/// declares. Nothing else of a user's is read.
fn user_data(parts: &[&str], data: &[String]) -> bool {
    if parts.len() == 1 {
        return true;
    }
    if parts.len() < 4 || !parts[2].eq_ignore_ascii_case("AppData") {
        return false;
    }
    data.iter().any(|folder| {
        let mut below = parts[3..].iter();
        folder
            .split('/')
            .all(|name| below.next().is_some_and(|p| p.eq_ignore_ascii_case(name)))
    })
}

fn guest(roots: &[(String, PathBuf)], path: &str, reach: Reach) -> bool {
    if !well_formed(path) {
        return false;
    }
    let (drive, rel) = path.split_once(":/").unwrap();
    let parts: Vec<&str> = rel.split('/').collect();
    if drive.eq_ignore_ascii_case("c") {
        if parts[0].eq_ignore_ascii_case("users") {
            user_data(&parts, reach.data)
        } else {
            public_root(roots, parts[0])
        }
    } else {
        !drive.eq_ignore_ascii_case("z")
            && reach.drives
            && public_drive(roots, &path[..2])
            && !rel.split('/').any(private_name)
    }
}

/// Folders of a Windows environment or a Mac that hold someone's own files.
/// Compared in upper case, as the file system folds names.
fn private_name(name: &str) -> bool {
    let name = name.to_uppercase();
    ["USERS", "WINDOWS", "DRIVE_C"].contains(&name.as_str())
}

fn drive_pair(roots: &[(String, PathBuf)], letter: &str) -> Option<(PathBuf, PathBuf)> {
    let find = |name: &str| {
        let (_, path) = roots.iter().find(|(d, _)| d.eq_ignore_ascii_case(name))?;
        path.canonicalize().ok()
    };
    let drive = find(letter)?;
    let home = std::env::var_os("HOME").and_then(|h| PathBuf::from(h).canonicalize().ok());
    if home.is_some_and(|h| h.starts_with(&drive)) {
        return None;
    }
    Some((drive, find("C:")?))
}

/// Never expose a drive containing the environment to the scanner.
pub(super) fn public_drive(roots: &[(String, PathBuf)], letter: &str) -> bool {
    drive_pair(roots, letter).is_some_and(|(drive, own)| !own.starts_with(drive))
}

fn local_file(roots: &[(String, PathBuf)], path: &str, reach: Reach) -> Option<PathBuf> {
    if !guest(roots, path, reach) {
        return None;
    }
    unlinked_path(roots, path)
}

/// The caller supplies only mounted drives permitted for this scan. Local
/// rules do not declare any of the per-user folders available to recipes.
pub(super) fn public_file_size(roots: &[(String, PathBuf)], path: &str) -> Option<u64> {
    let reach = Reach {
        drives: true,
        data: &[],
    };
    let file = local_file(roots, &path.replace('\\', "/"), reach)?;
    let meta = file.metadata().ok()?;
    meta.is_file().then_some(meta.len())
}

fn unlinked_path(roots: &[(String, PathBuf)], path: &str) -> Option<PathBuf> {
    let file = installed_path(roots, path)?;
    let mut part = roots
        .iter()
        .find(|(d, _)| d.eq_ignore_ascii_case(&path[..2]))?
        .1
        .clone();
    for name in path[3..].split('/') {
        part.push(name);
        if part.symlink_metadata().ok()?.is_symlink() {
            return None;
        }
    }
    Some(file)
}

fn invalid() -> mlua::Error {
    mlua::Error::runtime("Invalid library scan result")
}

fn plain(value: &str, limit: usize) -> bool {
    (1..=limit).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn label_of(row: &Table) -> mlua::Result<String> {
    let label: String = row.raw_get("label")?;
    if label.trim().is_empty() || label.len() > 256 || label.chars().any(char::is_control) {
        return Err(invalid());
    }
    Ok(label)
}

fn arguments(row: &Table, allowed: impl Fn(&str) -> bool) -> mlua::Result<Vec<String>> {
    let mut args = Vec::new();
    if let Some(values) = row.raw_get::<Option<Table>>("args")? {
        if values.raw_len() > 12 {
            return Err(invalid());
        }
        for i in 1..=values.raw_len() {
            let arg: String = values.raw_get(i)?;
            if !allowed(&arg) {
                return Err(invalid());
            }
            args.push(arg)
        }
    }
    Ok(args)
}

fn plain_argument(arg: &str, more: &[u8]) -> bool {
    !arg.is_empty()
        && arg.len() <= 128
        && arg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-+.= ".contains(&b) || more.contains(&b))
        && !arg.contains("..")
}

fn link_of(
    row: &Table,
    prefix: &Path,
    client_path: &str,
    own_scheme: Option<&str>,
    args: &[String],
) -> mlua::Result<Option<String>> {
    let uri: Option<String> = row.raw_get("launch_uri")?;
    if let Some(link) = uri.as_deref() {
        let scheme = super::session::uri_scheme(link).ok_or_else(invalid)?;
        if link.len() > 512
            || !link.starts_with(&format!("{scheme}://"))
            || !link
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._:=/-?&".contains(&c))
            || matches!(
                scheme.as_str(),
                "file" | "http" | "https" | "shell" | "data"
            )
            || (own_scheme != Some(scheme.as_str())
                && !super::session::uri_handler_path(prefix, &scheme)
                    .is_some_and(|p| p.replace('\\', "/").eq_ignore_ascii_case(client_path)))
            || !args.is_empty()
        {
            return Err(invalid());
        }
    }
    Ok(uri)
}

/// A game of the recipe's own: its program must be there to be run.
fn custom_game(
    row: &Table,
    prefix: &Path,
    client: &ExecutableRegistration,
    roots: &[(String, PathBuf)],
    reach: Reach,
) -> mlua::Result<DiscoveredContainerGame> {
    let key: String = row.raw_get("id")?;
    let label = label_of(row)?;
    let path: String = row.raw_get("path")?;
    let client_path = client.path.replace('\\', "/");
    let via_client = path.eq_ignore_ascii_case(&client_path);
    if !plain(&key, 96)
        || !path.to_ascii_lowercase().ends_with(".exe")
        || !local_file(roots, &path, reach).is_some_and(|p| p.is_file())
        || (!via_client && is_excluded_installer_or_utility_exe_path(&path))
    {
        return Err(invalid());
    }
    let args = arguments(row, |arg| plain_argument(arg, b""))?;
    let dir: Option<String> = row.raw_get("install_dir")?;
    if dir
        .as_ref()
        .is_some_and(|p| !local_file(roots, p, reach).is_some_and(|d| d.is_dir()))
    {
        return Err(invalid());
    }
    let uri = link_of(row, prefix, &client_path, None, &args)?;
    Ok(DiscoveredContainerGame {
        id: format!("library-{key}"),
        label,
        path,
        store: "library".into(),
        args,
        install_dir: dir,
        launch_uri: uri,
        store_app_id: via_client.then_some(key),
        steam_build_id: None,
        epic_catalog_id: None,
    })
}

// The trusted Luau policy selects installation evidence. Untrusted code cannot
// probe protected paths, enumerate their files, or choose a marker to look for.
fn protected_install(
    roots: &[(String, PathBuf)],
    path: &str,
    store: &Store,
    user_root: Option<&str>,
    drives: bool,
) -> bool {
    if !well_formed(path) {
        return false;
    }
    let letter = &path[..2];
    if letter.eq_ignore_ascii_case("C:") {
        let Some(root) = user_root else { return false };
        if !path
            .get(..root.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(root))
        {
            return false;
        }
    } else {
        if !drives
            || !store.bundled
            || letter.eq_ignore_ascii_case("Z:")
            || path[3..].split('/').any(private_name)
        {
            return false;
        }
        let Some((volume, c)) = drive_pair(roots, letter) else {
            return false;
        };
        let library = volume.join("Exevery Library");
        if !c.starts_with(&library)
            || path[3..]
                .split('/')
                .next()
                .is_some_and(|dir| dir.eq_ignore_ascii_case("Exevery Library"))
        {
            return false;
        }
    }
    let (marker, extension): (Option<String>, Option<String>) =
        super::launcher_library::call("install_marker", (store.name.as_str(), path, user_root));
    let Some(marker) = marker.filter(|dir| {
        well_formed(dir)
            && dir.rsplit_once('/').is_some_and(|(parent, _)| {
                path.get(..=parent.len()).is_some_and(|p| {
                    p.ends_with('/') && p[..parent.len()].eq_ignore_ascii_case(parent)
                })
            })
    }) else {
        return false;
    };
    if !unlinked_path(roots, path)
        .and_then(|file| file.metadata().ok())
        .is_some_and(|m| m.is_file() && m.len() > 0)
    {
        return false;
    }
    let Some(folder) = unlinked_path(roots, &marker).filter(|f| f.is_dir()) else {
        return false;
    };
    let Some(extension) = extension else {
        return true;
    };
    fs::read_dir(folder).is_ok_and(|entries| {
        entries.take(256).flatten().any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|ext| ext == extension.as_str())
                && entry.metadata().is_ok_and(|m| m.is_file() && m.len() > 0)
        })
    })
}

/// A game from the launcher's own records. Its files may be missing or on a
/// drive that is not read, which leaves the game out rather than failing.
fn store_game(
    row: &Table,
    prefix: &Path,
    client: Option<&ExecutableRegistration>,
    roots: &[(String, PathBuf)],
    reach: Reach,
    store: &Store,
    user_root: Option<&str>,
) -> mlua::Result<Option<DiscoveredContainerGame>> {
    let id: String = row.raw_get("id")?;
    let path: String = row.raw_get("path")?;
    let client_path = client
        .map(|c| c.path.replace('\\', "/"))
        .unwrap_or_default();
    if !id.starts_with(&store.prefix)
        || !plain(&id, 128)
        || !path.to_ascii_lowercase().ends_with(".exe")
    {
        return Err(invalid());
    }
    if !path.eq_ignore_ascii_case(&client_path)
        && !guest(roots, &path, reach)
        && !protected_install(roots, &path, store, user_root, reach.drives)
    {
        return Ok(None);
    }
    let named: Option<String> = row.raw_get("install_dir")?;
    let dir = named.filter(|p| guest(roots, p, reach));
    let preset = super::launcher_library::preset(&store.name, "", false)
        .map(|p| p.args)
        .unwrap_or_default();
    let folder = dir.as_deref().and_then(|d| {
        super::launcher_library::call::<Option<String>>("folder_argument", (store.name.as_str(), d))
    });
    let args = arguments(row, |arg| {
        plain_argument(arg, b"/")
            || preset.iter().any(|a| a == arg)
            || folder.as_deref() == Some(arg)
    })?;
    let uri = link_of(row, prefix, &client_path, store.scheme.as_deref(), &args)?;
    let code = |key: &str| -> mlua::Result<Option<String>> {
        let value: Option<String> = row.raw_get(key)?;
        if value.as_deref().is_some_and(|v| !plain(v, 128)) {
            return Err(invalid());
        }
        Ok(value)
    };
    Ok(Some(DiscoveredContainerGame {
        id,
        label: label_of(row)?,
        path,
        store: store.name.clone(),
        args,
        install_dir: dir,
        launch_uri: uri,
        store_app_id: code("store_app_id")?,
        steam_build_id: row.raw_get("steam_build_id")?,
        epic_catalog_id: code("epic_catalog_id")?,
    }))
}

pub(super) fn scan(
    prefix: &Path,
    roots: &[(String, PathBuf)],
    client: Option<&ExecutableRegistration>,
    registrations: &[ExecutableRegistration],
    source: &str,
    drives: bool,
    inventory: &mut Inventory,
) -> mlua::Result<()> {
    let Declared { store, appdata } = declared(source)?;
    let store = store.as_ref();
    let user_root: Option<String> = store
        .and_then(|s| super::launcher_library::resolve(prefix, "user_game_root", s.name.as_str()));
    let reach = Reach {
        drives,
        data: &appdata,
    };
    let lua = Lua::new();
    lua.set_memory_limit(64 << 20)?;
    let start = Instant::now();
    let ticks = Cell::new(0);
    lua.set_interrupt(move |_| {
        ticks.set(ticks.get() + 1);
        if ticks.get() > 4_000_000 || start.elapsed() > Duration::from_secs(30) {
            return Err(mlua::Error::runtime("Library scan exhausted"));
        }
        Ok(VmState::Continue)
    });
    lua.sandbox(true)?;
    let env = lua.create_table()?;
    for key in [
        "string", "table", "math", "bit32", "pairs", "ipairs", "type", "tonumber", "tostring",
        "assert", "error",
    ] {
        env.set(key, lua.globals().get::<mlua::Value>(key)?)?;
    }
    let client_path = client.map(|r| r.path.replace('\\', "/"));
    env.set("client", client_path.as_deref())?;
    let watch = RefCell::new(BTreeSet::new());
    let remaining = Cell::new(32000);
    let bytes = Cell::new(64usize << 20);
    // False for a place this script may not read, such as a drive that was not
    // allowed: it then looks empty. A path that tries to leave its place fails.
    let track = |path: &str| -> mlua::Result<bool> {
        let n = remaining.get();
        if n == 0 || !well_formed(path) {
            return Err(invalid());
        }
        remaining.set(n - 1);
        if !guest(roots, path, reach) {
            return Ok(false);
        }
        watch.borrow_mut().insert(path.to_owned());
        Ok(true)
    };
    let load = |path: &str, limit: Option<u64>| -> mlua::Result<Option<Vec<u8>>> {
        if !track(path)? {
            return Ok(None);
        }
        let Some(file) = local_file(roots, path, reach) else {
            return Ok(None);
        };
        if !matches!(
            file.extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "json"
                | "jsonl"
                | "item"
                | "info"
                | "ini"
                | "cfg"
                | "acf"
                | "vdf"
                | "xml"
                | "manifest"
                | "txt"
                | "csv"
                | "db"
                | "dat"
                | "lnk"
                | "yaml"
        ) {
            return Err(invalid());
        }
        let Ok(meta) = file.metadata() else {
            return Ok(None);
        };
        if !meta.is_file() || meta.len() > limit.unwrap_or(u64::MAX).min(bytes.get() as u64) {
            return Ok(None);
        }
        let Some(data) = formats::read_bounded(&file, meta.len()) else {
            return Ok(None);
        };
        bytes.set(bytes.get() - data.len());
        Ok(Some(data))
    };
    let decode = |data: &[u8]| {
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
        serde_json::from_slice::<serde_json::Value>(data).ok()
    };
    let images = |images: Option<Table>| -> mlua::Result<BTreeMap<String, String>> {
        let mut art = BTreeMap::new();
        let Some(images) = images else { return Ok(art) };
        let mut stamps = Vec::new();
        for kind in ["hero", "cover", "logo", "icon", "video"] {
            let Some(path) = images.raw_get::<Option<String>>(kind)? else {
                continue;
            };
            if !track(&path)? {
                continue;
            }
            if let Some(meta) = local_file(roots, &path, reach)
                .and_then(|p| p.metadata().ok())
                .filter(|m| m.is_file())
            {
                if let Some(date) = meta
                    .modified()
                    .ok()
                    .and_then(|d| d.duration_since(std::time::UNIX_EPOCH).ok())
                {
                    stamps.push(format!("{kind}:{}:{}", date.as_nanos(), meta.len()));
                }
                art.insert(kind.to_owned(), path);
            }
        }
        if !stamps.is_empty() {
            art.insert("revision".into(), stamps.join("|"));
        }
        Ok(art)
    };
    let out = RefCell::new(inventory);
    // A path put together from a launcher's records may name no place at all.
    let within = |path: &str| -> mlua::Result<Option<PathBuf>> {
        Ok(if well_formed(path) && track(path)? {
            local_file(roots, path, reach)
        } else {
            None
        })
    };
    // A script speaks only for the launcher of its own environment.
    let own =
        |id_prefix: &str| store.is_some_and(|s| s.prefix == id_prefix) || id_prefix == "library-";
    let add = |row: Table| -> mlua::Result<()> {
        let claimed: Option<String> = row.raw_get("store")?;
        let game = match claimed.as_deref() {
            None | Some("library") => {
                custom_game(&row, prefix, client.ok_or_else(invalid)?, roots, reach)?
            }
            Some(name) => {
                let store = store.filter(|s| s.name == name).ok_or_else(invalid)?;
                match store_game(
                    &row,
                    prefix,
                    client,
                    roots,
                    reach,
                    store,
                    user_root.as_deref(),
                )? {
                    Some(game) => game,
                    None => return Ok(()),
                }
            }
        };
        let art = images(row.raw_get("artwork")?)?;
        let mut out = out.borrow_mut();
        if out.games.len() >= 4096 {
            return Err(invalid());
        }
        if !art.is_empty() {
            out.artwork.insert(game.id.clone(), art);
        }
        out.games.push(game);
        Ok(())
    };
    lua.scope(|scope| -> mlua::Result<()> {
        let read = lua.create_table()?;
        read.set(
            "drives",
            lua.create_sequence_from(
                roots
                    .iter()
                    .filter(|(d, _)| {
                        d == "C:"
                            || (reach.drives && d != "Z:" && public_drive(roots, d))
                    })
                    .map(|(d, _)| d.as_str()),
            )?,
        )?;
        read.set("client", client_path.as_deref())?;
        // Some launchers map several product IDs to one artwork cache key.
        // Only return a fixed-size key, never expose arbitrary alias files.
        read.set(
            "cache_alias",
            scope.create_function(|_, (folder, id): (String, String)| {
                use sha2::{Digest, Sha256};
                if id.is_empty() || id.len() > 512 || bytes.get() < 64 {
                    return Ok(None);
                }
                let path = format!("{folder}/{:x}.alias", Sha256::digest(id.as_bytes()));
                let Some(file) = within(&path)? else { return Ok(None) };
                if !file.metadata().is_ok_and(|m| m.is_file() && m.len() == 64) {
                    return Ok(None);
                }
                bytes.set(bytes.get() - 64);
                Ok(formats::read_bounded(&file, 64)
                    .filter(|v| v.len() == 64 && v.iter().all(u8::is_ascii_hexdigit))
                    .and_then(|v| String::from_utf8(v).ok()))
            })?,
        )?;
        read.set(
            "watch",
            scope.create_function(|_, p: String| track(&p).map(|_| ()))?,
        )?;
        read.set(
            "list",
            scope.create_function(|_, p: String| {
                let mut files = Vec::new();
                if track(&p)?
                    && let Some(dir) =
                        local_file(roots, &p, reach).and_then(|d| fs::read_dir(d).ok())
                {
                    for entry in dir.flatten().take(16384) {
                        if entry.file_type().is_ok_and(|t| t.is_file() || t.is_dir()) {
                            files.push(entry.file_name().to_string_lossy().to_string());
                        }
                    }
                }
                files.sort();
                Ok(files)
            })?,
        )?;
        read.set(
            "exists",
            scope.create_function(|_, p: String| {
                Ok(track(&p)? && local_file(roots, &p, reach).is_some())
            })?,
        )?;
        read.set(
            "text",
            scope.create_function(|lua, (p, limit): (String, Option<u64>)| {
                load(&p, limit)?
                    .map(|v| lua.create_string(v))
                    .transpose()
            })?,
        )?;
        read.set(
            "json",
            scope.create_function(|lua, p: String| {
                load(&p, None)?
                    .and_then(|v| decode(&v))
                    .map(|v| lua.to_value(&v))
                    .transpose()
            })?,
        )?;
        read.set(
            "decode",
            scope.create_function(|lua, s: mlua::LuaString| {
                decode(&s.as_bytes())
                    .map(|v| lua.to_value(&v))
                    .transpose()
            })?,
        )?;
        let programs = std::cell::OnceCell::<mlua::Value>::new();
        let hives = &watch;
        read.set("installed",scope.create_function(move |lua,():()|{
                if let Some(rows)=programs.get(){return Ok(rows.clone())}
                hives.borrow_mut().extend(["user.reg".into(),"system.reg".into()]);
                let rows=super::installed::programs(prefix,roots,&[]).into_iter()
                    .filter(|r|guest(roots,&r.folder,reach)).take(1024)
                    .map(|r|json!({"name":r.name,"folder":r.folder,"exe":r.exe,"publisher":r.publisher})).collect::<Vec<_>>();
                let data=lua.to_value(&rows)?;
                let _=programs.set(data.clone());
                Ok(data)
            })?)?;
        read.set(
            "primary",
            scope.create_function(|_, p: String| {
                if !track(&p)? {
                    return Ok(None);
                }
                Ok(local_file(roots, &p, reach).and_then(|d| find_primary_exe_in_dir(&d)))
            })?,
        )?;
        read.set(
            "owner",
            scope.create_function(|_, s: String| {
                watch
                    .borrow_mut()
                    .extend(["system.reg".into(), "user.reg".into()]);
                Ok(super::session::uri_handler_path(prefix, &s).map(|s| s.replace('\\', "/")))
            })?,
        )?;
        let catalog = std::cell::OnceCell::<mlua::Value>::new();
        let hives = &watch;
        let registered = client_path.as_deref();
        read.set(
            "catalog",
            scope.create_function(move |lua, (): ()| {
                if let Some(rows) = catalog.get() {
                    return Ok(rows.clone());
                }
                let rows = if let (Some(client), Some(store)) = (registered, store) {
                    hives.borrow_mut().extend(["system.reg".into(), "user.reg".into()]);
                    super::launcher_rules::catalog_rows(prefix, client, &store.name)
                } else {
                    Vec::new()
                };
                let rows = lua.to_value(&rows)?;
                let _ = catalog.set(rows.clone());
                Ok(rows)
            })?,
        )?;
        read.set(
            "sections",
            scope.create_function(|lua, (parents, expand): (Vec<String>, Option<bool>)| {
                watch.borrow_mut().insert("system.reg".into());
                formats::sections(lua, prefix, parents, expand.unwrap_or(false))
            })?,
        )?;
        // What was recorded for a game before, so it is looked up only once.
        read.set(
            "known",
            scope.create_function(|_, id: String| {
                Ok(registrations
                    .iter()
                    .find(|r| r.source == RegistrationSource::AutoDiscovered && r.id == id)
                    .map(|r| r.path.replace('\\', "/")))
            })?,
        )?;
        read.set(
            "previous",
            scope.create_function(|_, (id, path, app): (String, String, Option<String>)| {
                Ok(registrations
                    .iter()
                    .find(|r| {
                        r.source == RegistrationSource::AutoDiscovered
                            && r.id.starts_with(&id)
                            && match (
                                app.as_deref(),
                                r.launch_override
                                    .as_ref()
                                    .and_then(|o| o.store_app_id.as_deref()),
                            ) {
                                (Some(current), Some(old)) => current == old,
                                _ => r.path.replace('\\', "/").eq_ignore_ascii_case(&path),
                            }
                    })
                    .map(|r| r.id.clone()))
            })?,
        )?;
        read.set(
            "file",
            scope.create_function(|_, p: String| {
                Ok(within(&p)?.and_then(|f| f.metadata().ok())
                    .is_some_and(|m| m.is_file() && m.len() > 0))
            })?,
        )?;
        read.set(
            "size",
            scope.create_function(|_, p: String| {
                let mut file = within(&p)?;
                // Launchers may keep a stable Windows link to their current version.
                // Check the target under the same scan permissions as the link.
                if file.is_none()
                    && client_path.as_deref() == Some(p.as_str())
                    && let Some((letter, path)) = p.split_once(":/")
                    && letter.eq_ignore_ascii_case("C")
                    && guest(roots, &p, reach)
                {
                    let drive = prefix.join("drive_c");
                    let target = crate::wine_links::follow(&drive, path);
                    if let Ok(relative) = target.strip_prefix(&drive)
                        && let Some(name) = relative.to_str()
                        && name != path
                    {
                        file = within(&format!("C:/{name}"))?;
                    }
                }
                Ok(file.and_then(|f| f.metadata().ok()).map(|m| m.len()))
            })?,
        )?;
        read.set(
            "inside",
            scope.create_function(|_, (dir, path): (String, String)| {
                let (Some(file), Some(dir)) = (within(&path)?, within(&dir)?) else {
                    return Ok(false);
                };
                Ok(file.is_file()
                    && file
                        .canonicalize()
                        .ok()
                        .zip(dir.canonicalize().ok())
                        .is_some_and(|(f, d)| f.starts_with(d)))
            })?,
        )?;
        read.set(
            "xml",
            lua.create_function(|lua, text: String| {
                let Ok(doc) = roxmltree::Document::parse(&text) else {
                    return Ok(None);
                };
                let root = doc.root_element();
                let row = lua.create_table()?;
                row.set("tag", root.tag_name().name())?;
                let fields = lua.create_table()?;
                for child in root.children().filter(|n| n.is_element()) {
                    let key = child.tag_name().name();
                    if !fields.contains_key(key)? {
                        fields.set(key, child.text().unwrap_or("").trim())?
                    }
                }
                row.set("fields", fields)?;
                Ok(Some(row))
            })?,
        )?;
        read.set(
            "sqlite_bson_pairs",
            scope.create_function(
                |lua, (p, source, fields): (String, Vec<String>, Vec<String>)| {
                    let file = within(&p)?.filter(|f| {
                        f.extension().is_some_and(|e| e.eq_ignore_ascii_case("db"))
                    });
                    let size = file
                        .as_ref()
                        .and_then(|f| f.metadata().ok())
                        .filter(|m| m.is_file() && m.len() <= bytes.get() as u64)
                        .map(|m| m.len() as usize);
                    let rows = match (file, size) {
                        (Some(file), Some(size)) => {
                            bytes.set(bytes.get() - size);
                            formats::pairs(&file, &source, fields).unwrap_or_default()
                        }
                        _ => Vec::new(),
                    };
                    lua.to_value(&rows)
                },
            )?,
        )?;
        read.set(
            "mmkv_json",
            scope.create_function(|lua, p: String| {
                let Some(data) = load(&p, Some(4 << 20))? else {
                    return Ok(None);
                };
                formats::catalog(&data).map(|v| lua.to_value(&v)).transpose()
            })?,
        )?;
        read.set(
            "shortcut_matches",
            scope.create_function(|_, (p, exe, arg): (String, String, String)| {
                Ok(load(&p, Some(65536))?
                    .and_then(|b| formats::shortcut_matches(&b, &exe, &arg))
                    == Some(true))
            })?,
        )?;
        read.set("fields", lua.create_function(protobuf)?)?;
        env.set("read", read)?;
        env.set(
            "install_link",
            scope.create_function(
                |_, (scheme, owner, id_prefix): (String, String, Option<String>)| {
                    let owner = owner.replace('\\', "/");
                    let clients = client.is_some_and(|r| {
                        r.path.replace('\\', "/").eq_ignore_ascii_case(&owner)
                    });
                    let stores = store.is_some_and(|s| s.scheme.as_deref() == Some(scheme.as_str()));
                    if !(clients || stores)
                        || id_prefix.as_deref().is_some_and(|p| !own(p))
                        || !(2..=32).contains(&scheme.len())
                        || !scheme
                            .bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-.".contains(&c))
                        || matches!(
                            scheme.as_str(),
                            "http" | "https" | "file" | "data" | "shell"
                        )
                    {
                        return Err(invalid());
                    }
                    watch
                        .borrow_mut()
                        .extend(["system.reg".into(), "user.reg".into()]);
                    if super::session::uri_handler_path(prefix, &scheme)
                        .is_some_and(|p| p.replace('\\', "/").eq_ignore_ascii_case(&owner))
                    {
                        out.borrow_mut().install_link = Some(InstallLink {
                            scheme,
                            client: owner,
                            id_prefix: id_prefix.unwrap_or_else(|| "library-".into()),
                        });
                    }
                    Ok(())
                },
            )?,
        )?;
        env.set(
            "launcher_artwork",
            scope.create_function(|_, row: Table| {
                let id = &client.ok_or_else(invalid)?.id;
                out.borrow_mut()
                    .artwork
                    .insert(id.clone(), images(Some(row))?);
                Ok(())
            })?,
        )?;
        env.set("register", scope.create_function(|_, row: Table| add(row))?)?;
        // The whole list of one launcher: games it no longer names are gone.
        env.set(
            "publish",
            scope.create_function(
                |_, (id_prefix, rows, icons): (String, Vec<Table>, Option<BTreeMap<String, String>>)| {
                    if !own(&id_prefix) || rows.len() > 4096 {
                        return Err(invalid());
                    }
                    out.borrow_mut().prefix = Some(id_prefix);
                    for row in rows {
                        add(row)?;
                    }
                    for (id, path) in icons.unwrap_or_default() {
                        if track(&path)? {
                            out.borrow_mut().icons.insert(id, path);
                        }
                    }
                    Ok(())
                },
            )?,
        )?;
        env.set(
            "presetArgs",
            lua.create_function(|_, id: String| {
                Ok(super::launcher_library::preset(&id, "", false)
                    .map(|p| p.args)
                    .unwrap_or_default())
            })?,
        )?;
        env.set(
            "listed",
            scope.create_function(|_, (id_prefix, ids): (String, Vec<String>)| {
                if !own(&id_prefix) {
                    return Err(invalid());
                }
                out.borrow_mut()
                    .listed
                    .push((id_prefix, ids.into_iter().collect()));
                Ok(())
            })?,
        )?;
        env.set(
            "exclude",
            scope.create_function(|_, pattern: String| {
                if !store.is_some_and(|s| pattern == format!("^{}[0-9]+$", s.prefix)) {
                    return Err(invalid());
                }
                out.borrow_mut().exclude =
                    Some(regex::Regex::new(&pattern).map_err(mlua::Error::external)?);
                Ok(())
            })?,
        )?;
        lua.load(source)
            .set_name("Library scan")
            .set_mode(ChunkMode::Text)
            .set_environment(env)
            .exec()
    })?;
    out.borrow_mut().watch_files.extend(watch.into_inner());
    Ok(())
}

pub(super) fn validate_update(source: &str) -> Result<()> {
    declared(source)?;
    let lua = Lua::new();
    lua.sandbox(true)?;
    lua.load(source).set_mode(ChunkMode::Text).into_function()?;
    Ok(())
}
