//! Programs Windows' own uninstall records list, for any app in an environment.
//!
//! Nearly every installer writes one: a name, a folder, often the program's
//! icon. That covers launchers and apps Exevery knows nothing about. The record
//! does not say how to start the program, so it is offered, never registered
//! on its own: the user adds it, and picks the file when the record names none.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledProgram {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// Windows path of the install folder.
    pub folder: String,
    /// The same folder on this Mac, where a file picker can start.
    pub folder_host_path: String,
    /// The program, when the record's icon is one that is not an uninstaller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
}

const UNINSTALL_KEYS: [&str; 2] = [
    r"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    r"Software\\Wow6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
];

fn value(values: &str, name: &str) -> Option<String> {
    values.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        if !k.trim().eq_ignore_ascii_case(&format!("\"{name}\"")) {
            return None;
        }
        super::fonts::cjk_wine_value_name(v)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty() && !v.chars().any(char::is_control))
    })
}

fn has_dword_one(values: &str, name: &str) -> bool {
    values.lines().any(|line| {
        line.split_once('=').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case(&format!("\"{name}\""))
                && v.trim().eq_ignore_ascii_case("dword:00000001")
        })
    })
}

/// `"C:\x\app.exe",0` → `C:/x/app.exe`.
fn icon_file(icon: &str) -> String {
    let icon = icon.trim().trim_start_matches('"');
    let end = icon.find('"').unwrap_or(icon.len());
    let icon = &icon[..end];
    let icon = match icon.rsplit_once(',') {
        Some((file, index))
            if index
                .trim()
                .trim_start_matches('-')
                .chars()
                .all(|c| c.is_ascii_digit()) =>
        {
            file
        }
        _ => icon,
    };
    icon.trim().replace('\\', "/")
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn is_uninstaller(path: &str) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    name.starts_with("unins") || name.contains("uninstall") || name == "msiexec.exe"
}

/// Runtimes and system parts every environment has; nobody opens them.
fn is_support_package(name: &str, publisher: Option<&str>) -> bool {
    let name = name.to_ascii_lowercase();
    let microsoft = publisher.is_some_and(|p| p.to_ascii_lowercase().starts_with("microsoft"));
    name.starts_with("wine mono")
        || name.starts_with("wine gecko")
        || (microsoft
            && [
                "visual c++",
                ".net",
                "directx",
                "webview2",
                "edge",
                "windows sdk",
                "xna",
                "vc++",
            ]
            .iter()
            .any(|s| name.contains(s)))
}

fn windows_path_of(roots: &[(String, PathBuf)], path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    if !path.starts_with('/') {
        return Some(path.trim_end_matches('/').to_ascii_lowercase());
    }
    roots.iter().find_map(|(letter, root)| {
        let root = root.to_string_lossy();
        let rest = path.strip_prefix(root.trim_end_matches('/'))?;
        (rest.is_empty() || rest.starts_with('/')).then(|| {
            format!("{letter}{rest}")
                .trim_end_matches('/')
                .to_ascii_lowercase()
        })
    })
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// What the records list that no registration of the environment already
/// starts: neither the same program nor one in the same folder.
pub(super) fn programs(
    prefix: &Path,
    roots: &[(String, PathBuf)],
    registrations: &[ExecutableRegistration],
) -> Vec<InstalledProgram> {
    let mut taken_files = HashSet::new();
    let mut taken_folders = HashSet::new();
    for reg in registrations {
        if let Some(path) = windows_path_of(roots, &reg.path) {
            taken_folders.insert(parent(&path).to_string());
            taken_files.insert(path);
        }
        if let Some(dir) = reg
            .launch_override
            .as_ref()
            .and_then(|o| o.install_dir.as_deref())
        {
            if let Some(dir) = windows_path_of(roots, dir) {
                taken_folders.insert(dir);
            }
        }
    }
    let mut found: Vec<InstalledProgram> = Vec::new();
    for hive in ["system.reg", "user.reg"] {
        let Ok(text) = fs::read_to_string(prefix.join(hive)) else {
            continue;
        };
        for section in text.trim_start_matches('[').split("\n[") {
            let Some((key, values)) = section.split_once(']') else {
                continue;
            };
            let Some((parent_key, _)) = key.rsplit_once(r"\\") else {
                continue;
            };
            if !UNINSTALL_KEYS
                .iter()
                .any(|k| parent_key.eq_ignore_ascii_case(k))
                || has_dword_one(values, "SystemComponent")
                || value(values, "ParentKeyName").is_some()
                || value(values, "ReleaseType").is_some()
            {
                continue;
            }
            let Some(name) = value(values, "DisplayName") else {
                continue;
            };
            let publisher = value(values, "Publisher");
            if is_support_package(&name, publisher.as_deref()) {
                continue;
            }
            let icon = value(values, "DisplayIcon").map(|i| icon_file(&i));
            let exe = icon.clone().filter(|i| {
                i.to_ascii_lowercase().ends_with(".exe")
                    && !is_uninstaller(i)
                    && !super::exe_select::is_excluded_installer_or_support_exe(i)
                    && installed_file(roots, i).is_some()
            });
            let folder = value(values, "InstallLocation")
                .or_else(|| value(values, "InstallPath"))
                .map(|f| f.replace('\\', "/").trim_end_matches('/').to_string())
                .or_else(|| {
                    exe.as_deref()
                        .or(icon.as_deref())
                        .map(|f| parent(f).to_string())
                });
            // Launchers put their helpers there, not apps.
            let Some(folder) = folder.filter(|f| {
                !f.is_empty() && !f.to_ascii_lowercase().starts_with("c:/programdata/")
            }) else {
                continue;
            };
            // With no program named, only a record whose own icon is there
            // stands for an app rather than a codec or a helper.
            if exe.is_none()
                && !icon
                    .as_deref()
                    .is_some_and(|i| !is_uninstaller(i) && installed_file(roots, i).is_some())
            {
                continue;
            }
            let Some(folder_host) = installed_path(roots, &folder).filter(|p| p.is_dir()) else {
                continue;
            };
            let folder_key = folder.to_ascii_lowercase();
            if taken_folders.contains(&folder_key)
                || exe
                    .as_deref()
                    .is_some_and(|e| taken_files.contains(&e.to_ascii_lowercase()))
                || found.iter().any(|p| p.folder.eq_ignore_ascii_case(&folder))
            {
                continue;
            }
            found.push(InstalledProgram {
                name,
                publisher,
                folder,
                folder_host_path: folder_host.to_string_lossy().into_owned(),
                exe,
            });
        }
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

/// The program of an uninstall record, as a file on this Mac, and the record's
/// name. Only a program the records list now: never a path taken on trust.
pub(super) fn listed_program(
    instance_dir: &Path,
    record: &InstanceRecord,
    exe: &str,
) -> Result<(PathBuf, String)> {
    let prefix = resolve_container_prefix_dir(instance_dir, record)?;
    let roots = super::scan::scan_roots(&prefix, record);
    let wanted = exe.replace('\\', "/");
    let program = programs(&prefix, &roots, &[])
        .into_iter()
        .find(|p| {
            p.exe
                .as_deref()
                .is_some_and(|e| e.eq_ignore_ascii_case(&wanted))
        })
        .with_context(|| {
            format!("{wanted} is not a program the environment's install records list")
        })?;
    let host =
        installed_file(&roots, &wanted).with_context(|| format!("program not found: {wanted}"))?;
    Ok((host, program.name))
}
