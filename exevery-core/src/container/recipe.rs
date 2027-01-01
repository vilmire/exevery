use super::*;

/// An instance's `<instanceDir>/compatibility-recipe.json`: how its program is
/// launched, and the settings it needs. Older versions wrote it; this one reads
/// it and keeps its paths right when a game moves.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct CompatibilityRecipe {
    #[serde(skip_serializing_if = "Option::is_none", alias = "target_exe")]
    pub target_exe: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", alias = "launch_args")]
    pub launch_args: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none", alias = "working_dir")]
    pub working_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub renderer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codepage: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", alias = "ddraw_config")]
    pub ddraw_config: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty", alias = "registry_patches")]
    pub registry_patches: Vec<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        alias = "preserve_user_ddraw_ini"
    )]
    pub preserve_user_ddraw_ini: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Values of older versions that nothing reads, kept as they are.
    #[serde(flatten)]
    pub other: BTreeMap<String, serde_json::Value>,
}

fn compatibility_recipe_path(inst_dir: &Path) -> PathBuf {
    inst_dir.join("compatibility-recipe.json")
}

pub fn read_compatibility_recipe(inst_dir: &Path) -> Option<CompatibilityRecipe> {
    let raw = fs::read(compatibility_recipe_path(inst_dir)).ok()?;
    serde_json::from_slice(&raw).ok()
}

pub fn write_compatibility_recipe(inst_dir: &Path, recipe: &CompatibilityRecipe) -> Result<()> {
    let json = serde_json::to_string_pretty(recipe)?;
    fs::write(compatibility_recipe_path(inst_dir), format!("{json}\n"))?;
    Ok(())
}
