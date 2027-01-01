//! One sandbox per installation. Only approved files are addressable, by name.
use anyhow::{Context, Result, ensure};
use mlua::{Lua, LuaOptions, StdLib, VmState, chunk::ChunkMode};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Flow {
    script: String,
    packages: Vec<Package>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    filename: String,
    sha256: String,
}

pub fn validate_installation_flow(script: &str) -> Result<()> {
    ensure!(
        !script.trim().is_empty() && script.len() <= 8192,
        "invalid installation workflow"
    );
    sandbox()?
        .load(script)
        .set_mode(ChunkMode::Text)
        .into_function()?;
    Ok(())
}

fn sandbox() -> Result<Lua> {
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default())?;
    lua.set_memory_limit(2 * 1024 * 1024)?;
    lua.sandbox(true)?;
    let budget = Cell::new(0);
    lua.set_interrupt(move |_| {
        budget.set(budget.get() + 1);
        if budget.get() > 10000 {
            return Err(mlua::Error::runtime("workflow instruction limit"));
        }
        Ok(VmState::Continue)
    });
    Ok(lua)
}

impl Package {
    fn extension(&self) -> &str {
        if self.filename.to_ascii_lowercase().ends_with(".msi") {
            "msi"
        } else {
            "exe"
        }
    }
    fn path(&self, root: &Path, index: usize) -> PathBuf {
        root.join("installers")
            .join(format!("dependency-{index}.{}", self.extension()))
    }
    fn verify(&self, path: &Path) -> Result<()> {
        let meta = fs::symlink_metadata(path)?;
        ensure!(
            meta.is_file()
                && meta.len() <= 536_870_912
                && crate::redist::sha256_file(path)? == self.sha256,
            "prerequisite_checksum_mismatch"
        );
        Ok(())
    }
}

impl Flow {
    pub(crate) fn validate(&self) -> Result<()> {
        validate_installation_flow(&self.script)?;
        ensure!(self.packages.len() <= 8, "too many prerequisites");
        let mut names = std::collections::HashSet::new();
        for p in &self.packages {
            let name = p.filename.to_ascii_lowercase();
            ensure!(
                name.len() <= 255
                    && name.len() > 4
                    && name.ends_with(&format!(".{}", p.extension()))
                    && !name.contains(['/', '\\', ':'])
                    && !name.chars().any(char::is_control)
                    && names.insert(name)
                    && p.sha256.len() == 64
                    && p.sha256.bytes().all(|c| c.is_ascii_hexdigit()),
                "invalid prerequisite"
            );
        }
        Ok(())
    }

    pub(crate) fn stage(root: &Path, input: &Path, folder: bool) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Input {
            flow: Flow,
            files: Vec<PathBuf>,
        }
        ensure!(
            fs::metadata(input)?.len() <= 65536,
            "invalid installation workflow"
        );
        let Input { flow, files } = serde_json::from_slice(&fs::read(input)?)?;
        flow.validate()?;
        ensure!(
            !folder || flow.packages.is_empty(),
            "folder imports cannot install prerequisites"
        );
        ensure!(files.len() == flow.packages.len(), "missing prerequisites");
        for (index, (p, file)) in flow.packages.iter().zip(files).enumerate() {
            p.verify(&file)?;
            let dest = p.path(root, index);
            crate::container::copy_exclusive_owned_file(&file, &dest)?;
            p.verify(&dest)?;
        }
        Ok(flow)
    }

    fn execute(&self, mut run: impl FnMut(Option<usize>) -> Result<i32>) -> Result<()> {
        self.validate()?;
        let lua = sandbox()?;
        let env = lua.create_table()?;
        let api = lua.create_table()?;
        let next = Cell::new(0);
        let main = Cell::new(false);
        let completed = Cell::new(false);
        let failed = Cell::new(false);
        lua.scope(|scope| {
            let start = scope.create_function_mut(|lua, name: Option<String>| {
                if completed.get() || failed.get() || main.get() {
                    return Err(mlua::Error::runtime("installation step already ended"));
                }
                let index = next.get();
                let step = match name {
                    Some(name) if self.packages.get(index).is_some_and(|p| p.filename == name) => {
                        next.set(index + 1);
                        Some(index)
                    }
                    None if index == self.packages.len() => {
                        main.set(true);
                        None
                    }
                    _ => {
                        return Err(mlua::Error::runtime(
                            "unapproved or out of order installation step",
                        ));
                    }
                };
                let code = run(step).map_err(mlua::Error::external)?;
                failed.set(code != 0);
                let result = lua.create_table()?;
                result.set("exitCode", code)?;
                result.set("ok", code == 0)?;
                result.set_readonly(true);
                Ok(result)
            })?;
            let dependency = start.clone();
            api.set(
                "run",
                scope
                    .create_function(move |_, name: String| dependency.call::<mlua::Table>(name))?,
            )?;
            api.set(
                "main",
                scope.create_function(move |_, (): ()| start.call::<mlua::Table>(()))?,
            )?;
            api.set(
                "complete",
                scope.create_function(|_, (): ()| {
                    if completed.replace(true) || failed.get() || next.get() != self.packages.len()
                    {
                        return Err(mlua::Error::runtime("installation incomplete"));
                    }
                    Ok(())
                })?,
            )?;
            api.set_readonly(true);
            env.set("install", api)?;
            env.set_readonly(true);
            lua.load(&self.script)
                .set_mode(ChunkMode::Text)
                .set_name("installation workflow")
                .set_environment(env)
                .exec()
        })?;
        ensure!(
            completed.get() && !failed.get(),
            "installation did not call install.complete()"
        );
        Ok(())
    }
}

pub(crate) fn run(launcher: bool) -> Result<()> {
    let root =
        PathBuf::from(std::env::var_os("EXEVERY_INSTANCE_DIR").context("missing environment")?);
    let plan = crate::onboarding::read_onboarding(&root)?
        .and_then(|o| o.plan_snapshot)
        .context("missing installation plan")?;
    let folder = plan.primary_asset.kind == crate::onboarding::AssetKind::Folder;
    let flow = plan.installation_flow.unwrap_or_else(|| Flow {
        script: include_str!("default_workflow.luau").into(),
        packages: vec![],
    });
    ensure!(
        !folder || flow.packages.is_empty(),
        "folder imports cannot install prerequisites"
    );
    let wine = std::env::var_os("EXEVERY_WINE_CMD").context("missing Wine")?;
    let prefix = PathBuf::from(std::env::var_os("WINEPREFIX").context("missing prefix")?);
    let profile = root.join("profile");
    flow.execute(|step| {
        let Some(index) = step else {
            println!("EXEVERY_INSTALL_STEP main");
            return if launcher {
                crate::install_recipe::cmd_run(
                    "install",
                    &profile.join("install.luau"),
                    "raw-onboarding",
                )
            } else {
                Command::new("/bin/sh")
                    .arg(profile.join("scripts/install.sh"))
                    .status()?
                    .code()
                    .context("installer interrupted")
            };
        };
        let package = &flow.packages[index];
        let file = package.path(&root, index);
        package.verify(&file)?;
        println!("EXEVERY_INSTALL_STEP prerequisite={}", index + 1);
        let status = if package.extension() == "msi" {
            let name = format!("exevery-dependency-{index}.msi");
            let copy = prefix.join("drive_c/windows/temp").join(&name);
            fs::create_dir_all(copy.parent().unwrap())?;
            crate::container::copy_exclusive_owned_file(&file, &copy)?;
            let result = package.verify(&copy).and_then(|_| {
                Ok(Command::new(&wine)
                    .args(["msiexec", "/i"])
                    .arg(format!(r"C:\windows\temp\{name}"))
                    .status()?)
            });
            let _ = fs::remove_file(copy);
            result?
        } else {
            Command::new(&wine).arg(&file).status()?
        };
        let code = status.code().context("prerequisite interrupted")?;
        println!(
            "EXEVERY_INSTALL_STEP prerequisite={} exit_code={code}",
            index + 1
        );
        Ok(code)
    })?;
    println!("EXEVERY_PROFILE_INSTALL_OK mode=workflow");
    Ok(())
}
