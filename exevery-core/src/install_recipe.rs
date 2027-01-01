//! Launcher profiles declare installation and launch rules in Luau.
//! Approval and file selection stay with the host. Only frozen declarations are installed.
use anyhow::{Context, Result, anyhow, bail, ensure};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const MAX_BYTES: u64 = 8 * 1024;
const MAX_RULES: usize = 64;
/// How often the installation is looked at while something is waited for.
const TICK: Duration = Duration::from_secs(2);
/// A failure as the scripts of a profile report one; `errorCopy.ts` reads it.
#[derive(Debug)]
struct Failure {
    code: i32,
    message: String,
}

fn failure<T>(code: i32, message: impl Into<String>) -> Result<T, Failure> {
    Err(Failure {
        code,
        message: message.into(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Exe,
    Msi,
    Both,
}

#[derive(Debug)]
struct Link {
    prefix: String,
    argument: String,
}

/// A program an installer leaves running, matched by its Windows path.
#[derive(Debug)]
struct LeftOver(Regex);

impl LeftOver {
    /// `Setup*.exe` is a file name in any folder, `ProgramData/Vendor/**/Agent.exe`
    /// a path on C:. `*` stays within one name, `**` goes through folders.
    fn new(pattern: &str) -> Result<Self> {
        let mut expression = String::from(if pattern.contains('/') {
            "^c:/"
        } else {
            "^(?:.*/)?"
        });
        for (i, part) in pattern.split("**").enumerate() {
            if i > 0 {
                expression.push_str(".*");
            }
            let names: Vec<String> = part.split('*').map(regex::escape).collect();
            expression.push_str(&names.join("[^/]*"));
        }
        expression.push('$');
        Ok(Self(Regex::new(&format!("(?i){expression}"))?))
    }

    fn is(&self, program: &str) -> bool {
        self.0.is_match(&program.replace('\\', "/"))
    }
}

#[derive(Debug)]
pub(crate) struct Recipe {
    /// File names of the program. The first one is what is opened and what tells
    /// a new installation from an old one.
    clients: Vec<String>,
    /// Folders on C: the program can be in, the preferred one first.
    places: Vec<String>,
    /// A folder that belongs to a complete installation, seen from its place.
    whole_with: Option<String>,
    directories: Vec<String>,
    removes: Vec<String>,
    format: Format,
    pub(crate) download: Option<(String, String)>,
    pub(crate) page_only: bool,
    registry: Option<String>,
    registry_values: Vec<[String; 4]>,
    environment: Vec<(String, String)>,
    arguments: Vec<String>,
    locale_argument: Option<String>,
    locales: Vec<(String, String)>,
    complete_with_client: bool,
    waits_for: Vec<LeftOver>,
    outcome: Option<String>,
    afterwards: Vec<Vec<String>>,
    ends_session: bool,
    launch: Vec<String>,
    links: Vec<Link>,
}

/// The chunk can describe a profile but cannot perform an installation. Only
/// the host acts, after checking the entire set of declarations.
fn declarations(text: &str) -> Result<Vec<(&'static str, Vec<String>)>> {
    use mlua::{Lua, LuaOptions, MultiValue, StdLib, Value, VmState, chunk::ChunkMode};
    use std::cell::{Cell, RefCell};

    const FUNCTIONS: &[&str] = &[
        "client",
        "format",
        "place",
        "directory",
        "remove",
        "whole_with",
        "download",
        "download_page",
        "registry",
        "registry_value",
        "environment",
        "arguments",
        "locale_argument",
        "locale",
        "complete",
        "waits_for",
        "longest",
        "outcome",
        "afterwards",
        "end_session",
        "launch",
        "link",
    ];
    ensure!(text.len() <= MAX_BYTES as usize, "recipe too long");
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default())?;
    lua.set_memory_limit(4 * 1024 * 1024)?;
    lua.sandbox(true)?;
    let steps = Cell::new(0);
    let start = Instant::now();
    lua.set_interrupt(move |_| {
        steps.set(steps.get() + 1);
        if steps.get() > 10_000 || start.elapsed() > Duration::from_millis(500) {
            return Err(mlua::Error::runtime("recipe limit reached"));
        }
        Ok(VmState::Continue)
    });
    let rows = RefCell::new(Vec::new());
    let budget = Cell::new(MAX_BYTES as usize);
    let phase = Cell::new("");
    lua.scope(|scope| {
        let env = lua.create_table()?;
        let on = lua.create_table()?;
        for stage in ["installer_selected","install_started","installed","before_launch"] {
            let phase=&phase;
            let register=scope.create_function(move |_, mut args:MultiValue| {
                if !phase.get().is_empty() {
                    return Err(mlua::Error::runtime("nested event"));
                }
                if stage=="installer_selected"
                    && !matches!(args.pop_front(),Some(Value::String(s)) if s.as_bytes().as_ref()==b"exe") {
                    return Err(mlua::Error::runtime("only EXE setup accepts arguments"));
                }
                let Some(Value::Function(f))=args.pop_front() else {
                    return Err(mlua::Error::runtime("expected a callback"));
                };
                if !args.is_empty() { return Err(mlua::Error::runtime("unexpected arguments")); }
                phase.set(stage);
                f.call::<()>(())?;
                phase.set("");
                Ok(())
            })?;
            on.set(stage,register)?;
        }
        on.set_readonly(true);
        env.set("on",on)?;
        for &name in FUNCTIONS {
            let phase=&phase;
            let rows = &rows;
            let budget = &budget;
            let emit = scope.create_function(move |_, args: MultiValue| {
                // A handler contributes only to the corresponding host step.
                let allowed=match phase.get() {
                    ""=>true,
                    "installer_selected"=>matches!(name,"arguments"|"locale_argument"|"locale"),
                    "install_started"=>matches!(name,"registry"|"registry_value"),
                    "installed"=>name=="afterwards",
                    "before_launch"=>matches!(name,"launch"|"link"),
                    _=>false,
                };
                if !allowed {return Err(mlua::Error::runtime("rule unavailable at this stage"));}
                let mut rows = rows.borrow_mut();
                if rows.len() >= MAX_RULES || args.is_empty() {
                    return Err(mlua::Error::runtime("invalid number of rules or arguments"));
                }
                let mut strings = Vec::new();
                for arg in args {
                    let Value::String(value) = arg else {
                        return Err(mlua::Error::runtime("expected a string"));
                    };
                    let value = value.to_str()?;
                    if value.is_empty()
                        || value.contains('\\')
                        || value.chars().any(char::is_control)
                    {
                        return Err(mlua::Error::runtime("invalid argument"));
                    }
                    budget.set(
                        budget
                            .get()
                            .checked_sub(value.len())
                            .ok_or_else(|| mlua::Error::runtime("recipe output too long"))?,
                    );
                    strings.push(value.to_string());
                }
                rows.push((name, strings));
                Ok(())
            })?;
            if name == "download_page" {
                let install = lua.create_table()?;
                install.set(name, emit)?;
                install.set_readonly(true);
                env.set("install", install)?;
            } else {
                env.set(name, emit)?;
            }
        }
        let vars = crate::recipe_env::variable_api(&lua, crate::recipe_env::recipe_variables(None))?;
        vars.set_readonly(true);
        env.set("env", vars)?;
        for name in ["tonumber", "ipairs"] {
            env.set(name, lua.globals().get::<Value>(name)?)?;
        }
        env.set_readonly(true);
        lua.load(text)
            .set_name("Profile")
            .set_mode(ChunkMode::Text)
            .set_environment(env)
            .exec()
    })?;
    Ok(rows.into_inner())
}

fn file_name(value: &str) -> bool {
    !value.contains(['/', ':', '*', '?', '<', '>', '|']) && !value.starts_with('.')
}

fn folder(value: &str) -> bool {
    !value.contains([':', '*', '?', '<', '>', '|'])
        && Path::new(value)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// Evaluate once and keep only literal calls. Installed copies must never
/// re-evaluate conditions against a different machine or import adjacent files.
pub fn launcher_plan(source: &str) -> Result<String> {
    let mut calls = Vec::new();
    for (name, args) in declarations(source)? {
        ensure!(
            name != "registry",
            "use registry_value for launcher recipes"
        );
        let values = args
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<Vec<_>, _>>()?;
        calls.push(format!("{name}({})", values.join(",")));
    }
    let frozen = calls.join("\n");
    let recipe = Recipe::parse(&frozen)?;
    recipe.check_launcher_scope()?;
    Ok(frozen)
}

impl Recipe {
    // Shared settings accept fixed data only, never a recipe-provided command or path.
    fn allowed_registry_value(&self, [key, name, kind, value]: &[String; 4]) -> bool {
        let key = key.to_ascii_lowercase();
        let name = name.to_ascii_lowercase();
        match (key.as_str(), name.as_str(), kind.as_str()) {
            (
                r"hkcu\software\microsoft\windows\currentversion\internet settings",
                "autodetect",
                "REG_DWORD",
            ) => value == "0",
            (
                r"hkcu\software\microsoft\windows\currentversion\internet settings\connections",
                "defaultconnectionsettings",
                "REG_BINARY",
            ) => {
                value == "460000000100000001000000000000000000000000000000000000000000000000000000"
            }
            (
                r"hklm\software\microsoft\windows nt\currentversion\aedebug",
                "debugger",
                "REG_SZ",
            ) => value == "false",
            (r"hklm\software\microsoft\windows nt\currentversion\aedebug", "auto", "REG_SZ") => {
                value == "1"
                    && self.registry_values.iter().any(|[k, n, _, _]| {
                        k.eq_ignore_ascii_case(&key) && n.eq_ignore_ascii_case("debugger")
                    })
            }
            (_, "language", "REG_SZ") => {
                let Some(app) = key.strip_prefix("hkcu\\software\\") else {
                    return false;
                };
                !matches!(
                    app,
                    "classes" | "microsoft" | "policies" | "wine" | "wow6432node"
                ) && !app.is_empty()
                    && app
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    && self
                        .clients
                        .iter()
                        .any(|exe| exe.eq_ignore_ascii_case(&format!("{app}.exe")))
                    && (1..=32).contains(&value.len())
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            }
            _ => false,
        }
    }

    fn check_launcher_scope(&self) -> Result<()> {
        ensure!(
            self.registry.is_none(),
            "use registry_value for launcher recipes"
        );
        for dir in self
            .places
            .iter()
            .chain(&self.directories)
            .chain(&self.removes)
        {
            ensure!(
                dir.split('/')
                    .all(|part| !part.is_empty() && part != "." && !part.ends_with([' ', '.'])),
                "invalid launcher directory"
            );
        }
        for dir in &self.removes {
            ensure!(
                self.places
                    .iter()
                    .any(|place| Path::new(place).starts_with(dir)),
                "remove must name a launcher directory"
            );
        }
        for (name, _) in &self.environment {
            ensure!(
                name.ends_with("_DISABLE_BROWSER_SANDBOX")
                    && self.clients.iter().any(|client| name
                        .strip_suffix("_DISABLE_BROWSER_SANDBOX")
                        .is_some_and(|key| key.eq_ignore_ascii_case(&client[..client.len() - 4]))),
                "unsupported launcher environment variable"
            );
        }
        Ok(())
    }

    pub(crate) fn installed_launcher(dir: &Path, client: &str) -> Result<Option<Self>> {
        let path = dir.join("profile/install.luau");
        if !path.is_file() {
            return Ok(None);
        }
        let recipe = Self::load(&path)?;
        recipe.check_launcher_scope()?;
        let exe = client.rsplit(['/', '\\']).next().unwrap_or_default();
        Ok(recipe.registration_args(exe).is_some().then_some(recipe))
    }

    pub(crate) fn environment(&self) -> &[(String, String)] {
        &self.environment
    }

    pub(crate) fn link_arg(&self, uri: &str) -> Option<String> {
        self.links.iter().find_map(|link| {
            let rest = uri.strip_prefix(&link.prefix)?;
            Some(link.argument.replace("{rest}", rest).replace("{link}", uri))
        })
    }

    pub(crate) fn registration_args(&self, exe: &str) -> Option<&[String]> {
        self.clients
            .iter()
            .any(|name| name.eq_ignore_ascii_case(exe))
            .then_some(&self.launch)
    }

    pub(crate) fn check_installer(&self, installer: &Path) -> Result<()> {
        ensure!(
            self.accepts(installer),
            "launcher installer format mismatch"
        );
        Ok(())
    }

    pub(crate) fn launch_args(source: &str) -> Vec<String> {
        Self::parse(source)
            .expect("bundled launcher profile")
            .launch
    }

    pub(crate) fn load(path: &Path) -> Result<Self> {
        let size = fs::metadata(path)
            .with_context(|| format!("missing recipe {}", path.display()))?
            .len();
        ensure!(size <= MAX_BYTES, "recipe is longer than {MAX_BYTES} bytes");
        let recipe = Self::parse(&fs::read_to_string(path)?)
            .with_context(|| format!("invalid recipe {}", path.display()))?;
        if let Some(registry) = &recipe.registry {
            ensure!(
                path.with_file_name(registry).is_file(),
                "missing registry file {registry} beside the recipe"
            );
        }
        Ok(recipe)
    }

    pub(crate) fn parse(text: &str) -> Result<Self> {
        let mut recipe = Self {
            clients: vec![],
            places: vec![],
            whole_with: None,
            directories: vec![],
            removes: vec![],
            format: Format::Exe,
            download: None,
            page_only: false,
            registry: None,
            registry_values: vec![],
            environment: vec![],
            arguments: vec![],
            locale_argument: None,
            locales: vec![],
            complete_with_client: false,
            waits_for: vec![],
            outcome: None,
            afterwards: vec![],
            ends_session: false,
            launch: vec![],
            links: vec![],
        };
        let mut once = Vec::new();
        // Snapshots written before Luau used a hash for full-line comments.
        let source = text
            .lines()
            .map(|line| {
                if line.trim_start().starts_with('#') {
                    ""
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        for (name, args) in declarations(&source)? {
            recipe
                .rule(name, args, &mut once)
                .with_context(|| format!("invalid {name}"))?;
        }
        ensure!(!recipe.clients.is_empty(), "a recipe needs client(…)");
        ensure!(!recipe.places.is_empty(), "a recipe needs place(…)");
        ensure!(
            recipe
                .registry_values
                .iter()
                .all(|row| recipe.allowed_registry_value(row)),
            "unsupported launcher registry value"
        );
        ensure!(
            recipe.locale_argument.is_some() != recipe.locales.is_empty(),
            "locale_argument(…) and locale(…) belong together"
        );
        ensure!(
            !recipe.complete_with_client || recipe.places.len() == 1,
            "complete(…) needs a single place(…)"
        );
        if let Some((name, _)) = &recipe.download {
            ensure!(
                recipe.accepts(Path::new(name)),
                "download(…) is not of the recipe's format(…)"
            );
        }
        Ok(recipe)
    }

    fn rule(&mut self, name: &str, args: Vec<String>, once: &mut Vec<String>) -> Result<()> {
        let one = || match args.as_slice() {
            [value] => Ok(value.clone()),
            _ => Err(anyhow!("expected one value")),
        };
        let two = || match args.as_slice() {
            [a, b] => Ok((a.clone(), b.clone())),
            _ => Err(anyhow!("expected two values")),
        };
        if matches!(
            name,
            "format"
                | "whole_with"
                | "download"
                | "registry"
                | "arguments"
                | "locale_argument"
                | "complete"
                | "longest"
                | "outcome"
                | "end_session"
                | "launch"
        ) {
            ensure!(
                !once.iter().any(|known| known == name),
                "{name} is there twice"
            );
            once.push(name.to_owned());
        }
        match name {
            "client" => {
                let value = one()?;
                ensure!(
                    file_name(&value) && value.to_ascii_lowercase().ends_with(".exe"),
                    "client is the file name of a program"
                );
                self.clients.push(value);
            }
            "format" => {
                self.format = match one()?.as_str() {
                    "exe" => Format::Exe,
                    "msi" => Format::Msi,
                    "both" => Format::Both,
                    _ => bail!("format is exe, msi or both"),
                }
            }
            "place" | "directory" | "remove" => {
                let value = one()?;
                ensure!(folder(&value), "{name} is a folder on C:");
                match name {
                    "place" => self.places.push(value),
                    "directory" => self.directories.push(value),
                    _ => {
                        // Never all of C:, Windows or Program Files.
                        ensure!(
                            value.contains('/')
                                && !value.to_ascii_lowercase().starts_with("windows/"),
                            "remove needs the program's own folder"
                        );
                        self.removes.push(value);
                    }
                }
            }
            "whole_with" => {
                let value = one()?;
                ensure!(
                    folder(value.trim_start_matches("../")),
                    "whole_with is a folder seen from the program's"
                );
                self.whole_with = Some(value);
            }
            "download" | "download_page" => {
                ensure!(
                    self.download.is_none(),
                    "only one installer source is allowed"
                );
                self.page_only = name == "download_page";
                let (name, url) = two()?;
                ensure!(file_name(&name), "download needs a file name");
                ensure!(url.starts_with("https://"), "download needs https");
                self.download = Some((name, url));
            }
            "registry_value" => {
                let [key, name, kind, value]: [String; 4] = args
                    .try_into()
                    .map_err(|_| anyhow!("expected key, name, type and value"))?;
                ensure!(
                    ["HKCU/Software/", "HKLM/Software/"].iter().any(|root| key
                        .get(..root.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(root)))
                        && folder(&key)
                        && file_name(&name)
                        && !name.starts_with('-')
                        && match kind.as_str() {
                            "REG_SZ" => !value.starts_with(['-', '/']),
                            "REG_DWORD" => value.parse::<u32>().is_ok(),
                            "REG_BINARY" =>
                                value.len() % 2 == 0 && value.bytes().all(|b| b.is_ascii_hexdigit()),
                            _ => false,
                        },
                    "invalid Windows registry value"
                );
                self.registry_values
                    .push([key.replace('/', "\\"), name, kind, value]);
            }
            "registry" => {
                let value = one()?;
                ensure!(
                    file_name(&value) && value.ends_with(".reg"),
                    "registry is a .reg file beside the recipe"
                );
                self.registry = Some(value);
            }
            "environment" => {
                let (key, value) = two()?;
                ensure!(
                    key.bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
                        && !["WINE", "EXEVERY", "DYLD", "PATH", "HOME"]
                            .iter()
                            .any(|own| key.starts_with(own)),
                    "environment is a variable of the program, not of the engine"
                );
                self.environment.push((key, value));
            }
            "arguments" => self.arguments = args,
            "locale_argument" => {
                let value = one()?;
                ensure!(
                    value.contains("{locale}"),
                    "locale_argument needs {{locale}}"
                );
                self.locale_argument = Some(value);
            }
            "locale" => {
                let (ours, theirs) = two()?;
                self.locales.push((ours.to_ascii_lowercase(), theirs));
            }
            "complete" => {
                ensure!(one()? == "client", "complete is \"client\"");
                self.complete_with_client = true;
            }
            "waits_for" => {
                let value = one()?;
                ensure!(
                    !value.starts_with('/') && !value.contains(':'),
                    "waits_for is a file name or a path on C:"
                );
                self.waits_for.push(LeftOver::new(&value)?);
            }
            "longest" => {
                let seconds: u64 = one()?.parse().context("longest is in seconds")?;
                ensure!(
                    (1..=3600).contains(&seconds),
                    "longest is an hour at the most"
                );
                // Older frozen plans must remain readable. No deadline is armed.
            }
            "outcome" => {
                let rule = one()?;
                crate::installer_outcome::decide(Some(&rule), &Default::default())?;
                self.outcome = Some(rule);
            }
            "afterwards" => {
                ensure!(
                    file_name(&args[0]) && args[0].to_ascii_lowercase().ends_with(".exe"),
                    "afterwards starts with a program in the client's folder"
                );
                self.afterwards.push(args);
            }
            "end_session" => {
                self.ends_session = match one()?.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => bail!("end_session is \"true\" or \"false\""),
                }
            }
            "launch" => self.launch = args,
            "link" => {
                let (prefix, argument) = two()?;
                ensure!(
                    prefix.strip_suffix("://").is_some_and(|scheme| scheme
                        .starts_with(|c: char| c.is_ascii_alphabetic())
                        && scheme
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"+.-".contains(&c))),
                    "link starts with a scheme://"
                );
                ensure!(
                    argument.contains("{link}") || argument.contains("{rest}"),
                    "link needs {{link}} or {{rest}}"
                );
                self.links.push(Link { prefix, argument });
            }
            _ => bail!("no such rule: {name}"),
        }
        Ok(())
    }

    fn accepts(&self, installer: &Path) -> bool {
        match self.format {
            Format::Both => true,
            Format::Msi => is_msi(installer),
            Format::Exe => !is_msi(installer),
        }
    }

    /// The installer's name for the user's language; none when it has no such one.
    fn locale(&self, wanted: &str) -> Option<&str> {
        let wanted = wanted
            .split(['.', '@'])
            .next()?
            .replace('_', "-")
            .to_ascii_lowercase();
        self.locales
            .iter()
            .find(|(ours, _)| {
                wanted
                    .strip_prefix(ours.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
            })
            .map(|(_, theirs)| theirs.as_str())
    }
}

fn is_msi(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("msi"))
}

fn filled(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

fn digest(path: &Path) -> Option<[u8; 32]> {
    let mut file = fs::File::open(path).ok()?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).ok()?;
    Some(hash.finalize().into())
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// The Windows programs that run in this environment, by the path in their
/// first argument. Programs of other environments are not in it.
#[cfg(target_os = "macos")]
fn programs_in(prefix: &Path) -> Vec<String> {
    let Ok(prefix) = prefix.canonicalize() else {
        return vec![];
    };
    // SAFETY: with no buffer it only answers how many there are.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    let mut pids = vec![0 as libc::pid_t; count.max(0) as usize + 64];
    // SAFETY: the buffer is as large as the size that is given.
    let filled = unsafe {
        libc::proc_listallpids(
            pids.as_mut_ptr().cast(),
            std::mem::size_of_val(pids.as_slice()) as i32,
        )
    };
    pids.truncate(filled.max(0) as usize);
    pids.into_iter()
        .filter(|pid| *pid > 0)
        .filter_map(|pid| program_of(pid, &prefix))
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn programs_in(_prefix: &Path) -> Vec<String> {
    vec![]
}

/// What macOS keeps of a process's start: the argument count, the executable,
/// zeros, the arguments, zeros, the environment. Another user's is refused.
#[cfg(target_os = "macos")]
fn program_of(pid: libc::pid_t, prefix: &Path) -> Option<String> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = 0;
    // SAFETY: with no buffer it only answers the size.
    let asked = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if asked != 0 || size <= 4 || size > 1024 * 1024 {
        return None;
    }
    let mut bytes = vec![0u8; size];
    // SAFETY: the buffer holds `size` bytes, and `size` becomes what was written.
    let read = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            bytes.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 || size <= 4 {
        return None;
    }
    let count = i32::from_ne_bytes(bytes[..4].try_into().ok()?);
    let mut fields = bytes[4..size]
        .split(|byte| *byte == 0)
        .skip(1)
        .skip_while(|field| field.is_empty());
    let program = String::from_utf8_lossy(fields.next()?).into_owned();
    let own = fields
        .skip(usize::try_from(count).ok()?.saturating_sub(1))
        .find_map(|field| field.strip_prefix(b"WINEPREFIX="))?;
    let own = Path::new(std::str::from_utf8(own).ok()?);
    (own.canonicalize().ok()? == prefix).then_some(program)
}

struct Run<'a> {
    recipe: &'a Recipe,
    recipe_dir: &'a Path,
    slug: String,
    instance_id: String,
    instance_dir: PathBuf,
    prefix: PathBuf,
    logs: PathBuf,
    tmp: PathBuf,
    wine: Option<Vec<String>>,
    server: Option<PathBuf>,
}

impl<'a> Run<'a> {
    fn new(
        recipe: &'a Recipe,
        recipe_dir: &'a Path,
        slug: &str,
        action: &str,
    ) -> Result<Self, Failure> {
        let required = |name: &str| match variable(name) {
            Some(value) => Ok(value),
            None => failure(90, format!("missing required environment variable {name}")),
        };
        let runtime = variable("EXEVERY_METAL_RUNTIME_DIR").map(PathBuf::from);
        let wine = if variable("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() == Some("1") {
            None
        } else if let Some(bin) = variable("EXEVERY_WINE_BIN") {
            Some(vec![bin])
        } else if let Some(command) = variable("EXEVERY_WINE_CMD") {
            Some(command.split_whitespace().map(str::to_owned).collect())
        } else if let Some(bin) = runtime.as_ref().and_then(|dir| {
            ["wine/bin/wine64", "wine/bin/wine"]
                .iter()
                .map(|name| dir.join(name))
                .find(|path| path.is_file())
        }) {
            Some(vec![bin.to_string_lossy().into_owned()])
        } else if matches!(action, "uninstall" | "cleanup") {
            // An app can be removed after its runtime is gone.
            None
        } else {
            return failure(
                20,
                "no verified ARM64 + FEX runtime; prepare exevery-macos-arm64-fex-wine-v1",
            );
        };
        Ok(Self {
            recipe,
            recipe_dir,
            slug: slug.to_owned(),
            instance_id: required("EXEVERY_INSTANCE_ID")?,
            instance_dir: required("EXEVERY_INSTANCE_DIR")?.into(),
            prefix: required("EXEVERY_PREFIX_DIR")?.into(),
            logs: required("EXEVERY_LOGS_DIR")?.into(),
            tmp: required("EXEVERY_TMP_DIR")?.into(),
            wine,
            server: runtime
                .map(|dir| dir.join("wine/bin/wineserver"))
                .filter(|path| path.is_file()),
        })
    }

    fn c(&self, relative: &str) -> PathBuf {
        self.prefix.join("drive_c").join(relative)
    }

    /// `c`, through the Windows links an installer may have made on the way.
    fn followed(&self, relative: &str) -> PathBuf {
        crate::wine_links::follow(&self.prefix.join("drive_c"), relative)
    }

    fn mode(&self) -> &'static str {
        if self.wine.is_some() { "wine" } else { "stub" }
    }

    // Some Windows folders point back to the Mac. Never follow those links
    // when creating files or cleaning up a launcher installation.
    fn check_destination(&self, path: &Path) -> Result<(), Failure> {
        for part in path.ancestors().take_while(|p| *p != self.prefix) {
            if part.is_symlink() {
                return failure(90, "launcher destination is a symbolic link");
            }
        }
        Ok(())
    }

    fn make(&self, dir: &Path) -> Result<(), Failure> {
        if dir.starts_with(&self.prefix) {
            self.check_destination(dir)?;
        }
        fs::create_dir_all(dir)
            .or_else(|error| failure(90, format!("cannot make {}: {error}", dir.display())))
    }

    fn prepare(&self) -> Result<(), Failure> {
        let shared = variable("EXEVERY_SHARED_DIR")
            .map_or_else(|| self.instance_dir.join("shared"), PathBuf::from);
        for dir in [&self.prefix, &self.logs, &self.tmp, &shared] {
            self.make(dir)?;
        }
        self.make(&self.c(&self.recipe.places[0]))?;
        for directory in &self.recipe.directories {
            self.make(&self.c(directory))?;
        }
        Ok(())
    }

    /// Whether the program in this folder has what belongs to it.
    fn is_whole(&self, place: &str) -> bool {
        let Some(part) = &self.recipe.whole_with else {
            return true;
        };
        let mut dir = Path::new(place);
        let mut rest = part.as_str();
        while let Some(next) = rest.strip_prefix("../") {
            let Some(parent) = dir.parent() else {
                return false;
            };
            dir = parent;
            rest = next;
        }
        self.prefix.join("drive_c").join(dir).join(rest).is_dir()
    }

    fn client_in(&self, place: &str) -> Option<PathBuf> {
        self.recipe
            .clients
            .iter()
            .map(|name| self.followed(&format!("{place}/{name}")))
            .find(|path| path.is_file())
    }

    /// The folder and program of the installation, or where it is expected.
    fn installed(&self) -> (PathBuf, PathBuf) {
        let with_client: Vec<&String> = self
            .recipe
            .places
            .iter()
            .filter(|place| self.client_in(place).is_some())
            .collect();
        let place = with_client
            .iter()
            .find(|place| self.is_whole(place))
            .or(with_client.first())
            .copied()
            .unwrap_or(&self.recipe.places[0]);
        let dir = self.c(place);
        let client = self.client_in(place).unwrap_or_else(|| {
            dir.join(match self.recipe.clients.last() {
                Some(name) => name,
                None => unreachable!("a recipe has a client"),
            })
        });
        (dir, client)
    }

    /// A copy of the program alone does not run, but would be found and offered.
    /// It goes when a whole installation is in a preferred place.
    fn remove_orphans(&self) {
        if self.recipe.whole_with.is_none() {
            return;
        }
        let mut whole = false;
        for place in &self.recipe.places {
            let Some(client) = self.client_in(place) else {
                continue;
            };
            if self.is_whole(place) {
                whole = true;
            } else if whole {
                if self.check_destination(&client).is_ok() {
                    let _ = fs::remove_file(client);
                }
            }
        }
    }

    fn check_client(&self) -> Result<PathBuf, Failure> {
        let (_, client) = self.installed();
        if client.is_file() {
            Ok(client)
        } else {
            failure(31, format!("executable not found at {}", client.display()))
        }
    }

    /// Wine is ARM64 and runs x86 code through FEX. Its graphics are in its own
    /// tree, so no paths are set for them.
    fn command<I: AsRef<std::ffi::OsStr>>(
        &self,
        args: impl IntoIterator<Item = I>,
    ) -> Result<Command, Failure> {
        let Some((program, first)) = self.wine.as_ref().and_then(|wine| wine.split_first()) else {
            return failure(20, "no explicit Exevery Host-Metal Wine runtime");
        };
        let mut command = Command::new(program);
        command
            .args(first)
            .args(args)
            .env("WINEPREFIX", &self.prefix);
        for (name, value) in [
            ("WINEDEBUG", "-all"),
            ("WINEMSYNC", "1"),
            ("WINEESYNC", "0"),
            ("WINEDLLOVERRIDES", "winemenubuilder.exe=d;mscoree,mshtml=d"),
            ("WINE_SIMULATE_WRITECOPY", "1"),
        ] {
            if variable(name).is_none() {
                command.env(name, value);
            }
        }
        command.envs(
            self.recipe
                .environment
                .iter()
                .map(|(name, value)| (name, value)),
        );
        Ok(command)
    }

    /// Runs a helper whose result does not decide the installation.
    fn quietly<I: AsRef<std::ffi::OsStr>>(
        &self,
        args: impl IntoIterator<Item = I>,
    ) -> Result<bool, Failure> {
        Ok(self
            .command(args)?
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success()))
    }

    fn start(&self, mut command: Command) -> Result<Child, Failure> {
        command
            .spawn()
            .or_else(|error| failure(30, format!("installer_failed start={error}")))
    }

    fn installer(&self) -> Result<PathBuf, Failure> {
        if let Some(given) = variable("EXEVERY_INSTALLER_PATH").map(PathBuf::from)
            && given.is_file()
        {
            return Ok(given);
        }
        // A missing or moved file must never turn into a network request.
        failure(10, "missing_installer_path")
    }

    fn left_over(&self) -> bool {
        !self.recipe.waits_for.is_empty()
            && programs_in(&self.prefix)
                .iter()
                .any(|program| self.recipe.waits_for.iter().any(|rule| rule.is(program)))
    }

    fn run_installer(&self, installer: &Path) -> Result<(), Failure> {
        let recipe = self.recipe;
        // An installation over an existing one starts with the old client on the
        // disk. Only a new client or the installer's success confirm this one.
        let main_path = format!("{}/{}", recipe.places[0], recipe.clients[0]);
        let main = self.followed(&main_path);
        let existed = main.exists();
        let before = if existed { digest(&main) } else { None };

        // A short copy on C:, not the Mac path: msiexec overflows on a long one
        // and runs the path's characters as code.
        let staged = is_msi(installer).then(|| self.c("windows/temp/exevery-install.msi"));
        let command = if let Some(staged) = &staged {
            self.make(&self.c("windows/temp"))?;
            self.check_destination(staged)?;
            if let Err(error) = fs::copy(installer, staged) {
                return failure(30, format!("installer_failed copy={error}"));
            }
            self.command([
                "msiexec",
                "/i",
                r"C:\windows\temp\exevery-install.msi",
                "/qn",
            ])?
        } else {
            let place = format!("C:\\{}", recipe.places[0].replace('/', "\\"));
            let mut command = self.command([installer])?;
            let wanted = variable("EXEVERY_WINDOWS_LOCALE").or_else(|| variable("LANG"));
            if let Some(argument) = &recipe.locale_argument
                && let Some(locale) = wanted.and_then(|wanted| recipe.locale(&wanted))
            {
                command.arg(argument.replace("{locale}", locale));
            }
            command.args(
                recipe
                    .arguments
                    .iter()
                    .map(|argument| argument.replace("{place}", &place)),
            );
            command
        };

        use crate::installer_outcome::{Decision, Facts, decide};
        // A file appearing during a copy is never permission to kill setup.
        let status = self.start(command)?.wait();
        if let Some(staged) = &staged {
            let _ = fs::remove_file(staged);
        }
        let Ok(status) = status else {
            return failure(30, "installer_failed wait");
        };
        loop {
            // The installer makes its links as it goes.
            let main = self.followed(&main_path);
            let clients_present = recipe
                .clients
                .iter()
                .all(|name| filled(&self.followed(&format!("{}/{name}", recipe.places[0]))));
            let client_changed = filled(&main)
                && (!existed
                    || before.is_some_and(|old| digest(&main).is_some_and(|now| old != now)));
            let facts = Facts {
                host_exit_code: status.code(),
                matching_programs: self.left_over(),
                use_client: recipe.complete_with_client,
                clients_present,
                client_changed,
                ..Facts::default()
            };
            match decide(recipe.outcome.as_deref(), &facts) {
                Ok(Decision::Wait) => std::thread::sleep(TICK),
                Ok(Decision::Finish)
                    if status.success()
                        || (recipe.complete_with_client && client_changed && clients_present) =>
                {
                    return Ok(());
                }
                Err(_) => return failure(30, "installer_failed invalid_outcome"),
                _ => {
                    return failure(
                        30,
                        format!("installer_failed exit_code={}", status.code().unwrap_or(1)),
                    );
                }
            }
        }
    }

    fn end_session(&self) {
        if self.recipe.ends_session
            && let Some(server) = &self.server
        {
            let _ = Command::new(server)
                .arg("-k")
                .env("WINEPREFIX", &self.prefix)
                .stderr(Stdio::null())
                .status();
        }
    }

    fn install(&self) -> Result<PathBuf, Failure> {
        self.prepare()?;
        if self.wine.is_none() {
            let (dir, client) = self.installed();
            self.write(&client, &format!("Exevery stub for {}\n", self.instance_id))?;
            self.write(
                &dir.join("exevery-install.marker"),
                &format!(
                    "mode=stub\ninstance={}\nengine=host-metal-v1\n",
                    self.instance_id
                ),
            )?;
            return Ok(client);
        }
        let installer = self.installer()?;
        if !self.recipe.accepts(&installer) {
            return failure(10, "this is not the kind of installer the recipe is for");
        }
        if let Some(registry) = &self.recipe.registry {
            self.quietly([
                "regedit".as_ref(),
                "/S".as_ref(),
                self.recipe_dir.join(registry).as_os_str(),
            ])?;
        }
        for [key, name, kind, value] in &self.recipe.registry_values {
            if !self.quietly(["reg", "add", key, "/v", name, "/t", kind, "/d", value, "/f"])? {
                return failure(30, "could not set Windows registry value");
            }
        }
        let ran = self.run_installer(&installer);
        if ran.is_ok() {
            // Look again for where it is now. The program is never copied out of its
            // folder: it needs what is beside it.
            self.remove_orphans();
            let (dir, _) = self.installed();
            for step in &self.recipe.afterwards {
                let program = dir.join(&step[0]);
                if program.is_file() {
                    let mut args = vec![program.into_os_string()];
                    args.extend(step[1..].iter().map(Into::into));
                    self.quietly(args)?;
                }
            }
        }
        self.end_session();
        ran?;
        let client = self.check_client()?;
        self.write(
            &client.with_file_name("exevery-install.marker"),
            &format!(
                "mode=host-metal-v1\ninstance={}\ninstaller={}\n",
                self.instance_id,
                installer.display()
            ),
        )?;
        Ok(client)
    }

    fn write(&self, path: &Path, text: &str) -> Result<(), Failure> {
        self.check_destination(path)?;
        fs::write(path, text)
            .or_else(|error| failure(90, format!("cannot write {}: {error}", path.display())))
    }

    fn launch(&self) -> Result<PathBuf, Failure> {
        let client = self.check_client()?;
        if self.wine.is_none() {
            return Ok(client);
        }
        let mut command = self.command([&client])?;
        command.args(&self.recipe.launch);
        if let Some(dir) = client.parent() {
            command.current_dir(dir);
        }
        if let Some(uri) = variable("EXEVERY_LAUNCH_URI") {
            let Some(arg) = self.recipe.link_arg(&uri) else {
                return failure(40, "this program has no such link");
            };
            command.arg(arg);
        }
        if let Some(more) = variable("EXEVERY_LAUNCH_ARGS") {
            command.args(more.split_whitespace());
        }
        match command.status() {
            Ok(status) if status.success() => Ok(client),
            Ok(status) => failure(
                40,
                format!("launch failed (exit {})", status.code().unwrap_or(1)),
            ),
            Err(error) => failure(40, format!("launch failed: {error}")),
        }
    }

    fn repair(&self) -> Result<PathBuf, Failure> {
        self.prepare()?;
        self.remove_orphans();
        let (_, client) = self.installed();
        if self.wine.is_none() && !client.is_file() {
            self.write(
                &client,
                &format!("Exevery repaired stub for {}\n", self.instance_id),
            )?;
        }
        self.check_client()
    }

    fn verify(&self) -> Result<PathBuf, Failure> {
        let client = self.check_client()?;
        if self.wine.is_some() && !self.quietly(["--version"])? {
            return failure(50, "Host-Metal Wine runtime failed version probe");
        }
        Ok(client)
    }

    fn remove(&self, dirs: impl IntoIterator<Item = PathBuf>) -> Result<(), Failure> {
        for dir in dirs {
            if dir.starts_with(&self.prefix) {
                self.check_destination(&dir)?;
            }
            match fs::remove_dir_all(&dir) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return failure(1, format!("cannot remove {}: {error}", dir.display()));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn act(&self, action: &str) -> Result<String, Failure> {
        let id = &self.instance_id;
        let mode = self.mode();
        Ok(match action {
            "install" => {
                let exe = self.install()?;
                format!(
                    "EXEVERY_PROFILE_INSTALL_OK instance={id} mode={mode} exe={}",
                    exe.display()
                )
            }
            "launch" => {
                let exe = self.launch()?;
                format!(
                    "EXEVERY_PROFILE_LAUNCH_OK instance={id} mode={mode} exe={}",
                    exe.display()
                )
            }
            "repair" => {
                self.repair()?;
                format!("EXEVERY_PROFILE_REPAIR_OK instance={id} mode={mode}")
            }
            "verify" => {
                self.verify()?;
                format!("EXEVERY_PROFILE_VERIFY_OK instance={id} mode={mode}")
            }
            "uninstall" => {
                self.remove(self.recipe.removes.iter().map(|dir| self.c(dir)))?;
                format!("EXEVERY_PROFILE_UNINSTALL_OK instance={id}")
            }
            "cleanup" => {
                let cache = variable("EXEVERY_CACHE_DIR")
                    .map_or_else(|| self.instance_dir.join("cache"), PathBuf::from);
                self.remove([self.tmp.join(&self.slug), cache.join(&self.slug)])?;
                format!("EXEVERY_PROFILE_CLEANUP_OK instance={id}")
            }
            _ => return failure(2, format!("a recipe has no action {action}")),
        })
    }
}

/// What a recipe answers. `detect` is left to the core's own search.
pub(crate) fn has_action(action: &str) -> bool {
    matches!(
        action,
        "install" | "launch" | "repair" | "verify" | "uninstall" | "cleanup"
    )
}

/// `profile run-recipe`: one action of an app, with the environment the core
/// gives the scripts of a profile. Returns the exit code.
pub fn cmd_run(action: &str, path: &Path, slug: &str) -> Result<i32> {
    ensure!(file_name(slug), "invalid slug");
    let recipe = Recipe::load(path)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let done = match Run::new(&recipe, dir, slug, action) {
        Ok(run) => run.act(action),
        Err(failure) => Err(failure),
    };
    Ok(match done {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(Failure { code, message }) => {
            eprintln!("EXEVERY_PROFILE_ERROR code={code} message={message}");
            code
        }
    })
}
