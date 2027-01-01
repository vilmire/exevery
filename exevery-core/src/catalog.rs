use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path};

use crate::profile::{self, ProfilePackage, ProfileSummary};

#[derive(Debug, Default, Clone)]
pub struct CatalogFilters {
    pub query: Option<String>,
    pub category: Option<String>,
    pub support_level: Option<String>,
    pub risk_level: Option<String>,
    pub verified_only: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategorySummary {
    pub id: String,
    pub count: usize,
}

pub fn cmd_list_filtered(profiles_dir: &Path, filters: CatalogFilters) -> Result<()> {
    let packages = load_catalog(profiles_dir)?;
    let profiles = filtered_summaries(&packages, &filters);
    write_json(&json!({
        "profiles": profiles,
        "categories": categories(&packages),
        "filters": filters_json(&filters),
    }))
}

pub fn cmd_search_filtered(profiles_dir: &Path, filters: CatalogFilters) -> Result<()> {
    let packages = load_catalog(profiles_dir)?;
    let profiles = filtered_summaries(&packages, &filters);
    write_json(&json!({
        "query": filters.query.clone().unwrap_or_default(),
        "profiles": profiles,
        "categories": categories(&packages),
        "filters": filters_json(&filters),
    }))
}

pub fn cmd_show(profiles_dir: &Path, slug: &str) -> Result<()> {
    let package = find_profile(profiles_dir, slug)?;
    write_json(&json!({ "profile": package.profile, "profile_dir": package.dir }))
}

pub fn find_profile(profiles_dir: &Path, slug: &str) -> Result<ProfilePackage> {
    let direct = profiles_dir.join(slug);
    if direct.is_dir() {
        let package = profile::load_and_validate(&direct)?;
        if package.profile.slug == slug {
            return Ok(package);
        }
    }

    for package in load_catalog(profiles_dir)? {
        if package.profile.slug == slug {
            return Ok(package);
        }
    }
    bail!(
        "profile '{slug}' not found under {}",
        profiles_dir.display()
    );
}

pub fn load_catalog(profiles_dir: &Path) -> Result<Vec<ProfilePackage>> {
    let mut packages = Vec::new();
    let entries = fs::read_dir(profiles_dir)
        .with_context(|| format!("failed to read profiles dir {}", profiles_dir.display()))?;
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() || !path.join("profile.yaml").is_file() {
            continue;
        }
        let package = profile::load_and_validate(&path)
            .with_context(|| format!("invalid profile package {}", path.display()))?;
        packages.push(package);
    }
    packages.sort_by(|a, b| a.profile.slug.cmp(&b.profile.slug));
    Ok(packages)
}

fn filtered_summaries(
    packages: &[ProfilePackage],
    filters: &CatalogFilters,
) -> Vec<ProfileSummary> {
    packages
        .iter()
        .filter(|package| matches_filters(package, filters))
        .map(|package| {
            let mut summary = profile::summary(&package.profile);
            if let Some(path) = &package.profile.recipe {
                summary.installer_download =
                    crate::install_recipe::Recipe::load(&Path::new(&package.dir).join(path))
                        .ok()
                        .and_then(|recipe| {
                            let (filename, url) = recipe.download?;
                            let policy =
                                &crate::launcher_catalog::INSTALLER_POLICIES[&package.profile.slug];
                            let mut source = json!({ "filename":filename, "url":url });
                            if let Some(page) = policy.get("page") {
                                source["url"] = page.clone();
                                source["terms"] = policy["terms"].clone();
                            }
                            if recipe.page_only || policy.get("page").is_some() {
                                source["pageOnly"] = true.into();
                            }
                            Some(source)
                        });
            }
            summary
        })
        .collect()
}

fn matches_filters(package: &ProfilePackage, filters: &CatalogFilters) -> bool {
    let profile = &package.profile;
    if let Some(query) = filters.query.as_deref() {
        if !query.trim().is_empty() && !profile::matches_query(profile, query) {
            return false;
        }
    }
    if let Some(category) = filters.category.as_deref() {
        if !category.trim().is_empty() && profile.category != category {
            return false;
        }
    }
    if let Some(support_level) = filters.support_level.as_deref() {
        if !support_level.trim().is_empty() && profile.support_level != support_level {
            return false;
        }
    }
    if let Some(risk_level) = filters.risk_level.as_deref() {
        if !risk_level.trim().is_empty() && profile.risk_level != risk_level {
            return false;
        }
    }
    if filters.verified_only && profile.support_level != "verified" {
        return false;
    }
    true
}

fn categories(packages: &[ProfilePackage]) -> Vec<CategorySummary> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for package in packages {
        *counts.entry(package.profile.category.clone()).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(id, count)| CategorySummary { id, count })
        .collect()
}

fn filters_json(filters: &CatalogFilters) -> serde_json::Value {
    json!({
        "category": filters.category,
        "support_level": filters.support_level,
        "risk_level": filters.risk_level,
        "verified_only": filters.verified_only,
    })
}

fn write_json(value: &serde_json::Value) -> Result<()> {
    serde_json::to_writer(std::io::stdout(), value)?;
    println!();
    Ok(())
}
