use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, bail};
use semver::{Version, VersionReq};

use crate::error::Result;
use crate::module::catalog::Catalog;
use crate::module::vault::{StoreIdentifier, Vault};

const SPOTIFY_DEPENDENCY: &str = "Spotify";

#[derive(Debug, Default)]
pub(crate) struct InstallPlan {
    pub(crate) installs: Vec<StoreIdentifier>,
    pub(crate) enables: Vec<StoreIdentifier>,
}

#[derive(Debug)]
pub(crate) struct DisablePlan {
    pub(crate) dependants: Vec<String>,
}

pub(crate) fn install_plan(catalog: &Catalog, vault: &Vault, request: &str) -> Result<InstallPlan> {
    let target = catalog.resolve(request)?;
    let mut plan = InstallPlan::default();
    let mut selected = BTreeMap::new();
    let mut visiting = BTreeSet::new();

    visit_install(catalog, vault, &target, None, &mut plan, &mut selected, &mut visiting)?;

    Ok(plan)
}

fn visit_install(
    catalog: &Catalog,
    vault: &Vault,
    id: &StoreIdentifier,
    required: Option<&VersionReq>,
    plan: &mut InstallPlan,
    selected: &mut BTreeMap<String, StoreIdentifier>,
    visiting: &mut BTreeSet<String>,
) -> Result<()> {
    let module = id.module_identifier().to_string();

    if visiting.contains(&module) {
        bail!("dependency cycle detected at '{module}'");
    }

    if let Some(existing) = selected.get(&module) {
        if let Some(required) = required {
            let version = Version::parse(existing.version())
                .with_context(|| format!("invalid selected version '{}'", existing.version()))?;
            if !required.matches(&version) {
                bail!(
                    "dependency conflict for '{module}': selected {}, required {required}",
                    existing.version()
                );
            }
        }
        return Ok(());
    }

    let _ = selected.insert(module.clone(), id.clone());
    let _ = visiting.insert(module.clone());

    for (dependency, range) in catalog.dependencies(id) {
        if dependency == SPOTIFY_DEPENDENCY {
            continue;
        }

        let requirement = VersionReq::parse(&range)
            .with_context(|| format!("invalid dependency range '{range}' for '{dependency}'"))?;
        let dependency_id = installed_satisfying(vault, &dependency, &requirement)
            .map_or_else(|| catalog.resolve_version(&dependency, &requirement), Ok)?;

        visit_install(
            catalog,
            vault,
            &dependency_id,
            Some(&requirement),
            plan,
            selected,
            visiting,
        )?;
    }

    if !is_installed(vault, id) && !plan.installs.contains(id) {
        plan.installs.push(id.clone());
    }
    if !plan.enables.contains(id) {
        plan.enables.push(id.clone());
    }

    let _ = visiting.remove(&module);
    Ok(())
}

pub(crate) fn enable_plan(vault: &Vault, request: &str) -> Result<Vec<StoreIdentifier>> {
    let target = installed_target(vault, request)?;
    let mut plan = Vec::new();
    let mut selected = BTreeSet::new();
    let mut visiting = BTreeSet::new();

    visit_enable(vault, &target, &mut plan, &mut selected, &mut visiting)?;
    Ok(plan)
}

fn visit_enable(
    vault: &Vault,
    id: &StoreIdentifier,
    plan: &mut Vec<StoreIdentifier>,
    selected: &mut BTreeSet<String>,
    visiting: &mut BTreeSet<String>,
) -> Result<()> {
    let module = id.module_identifier().to_string();

    if selected.contains(&module) {
        return Ok(());
    }
    if visiting.contains(&module) {
        bail!("dependency cycle detected at '{module}'");
    }

    let store =
        vault.get_version(id).ok_or_else(|| anyhow::anyhow!("module '{id}' is not installed"))?;
    if !store.installed {
        bail!("module '{id}' is not installed");
    }

    let _ = visiting.insert(module.clone());

    for (dependency, range) in &store.dependencies {
        if dependency == SPOTIFY_DEPENDENCY {
            continue;
        }

        let requirement = VersionReq::parse(range)
            .with_context(|| format!("invalid dependency range '{range}' for '{dependency}'"))?;
        let dependency_id = installed_satisfying(vault, dependency, &requirement)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "dependency '{dependency}' of '{id}' is not installed at a version satisfying '{range}'"
                )
            })?;

        visit_enable(vault, &dependency_id, plan, selected, visiting)?;
    }

    let _ = visiting.remove(&module);
    let _ = selected.insert(module);
    plan.push(id.clone());
    Ok(())
}

pub(crate) fn installed_target(vault: &Vault, request: &str) -> Result<StoreIdentifier> {
    if request.contains('@') {
        let id = StoreIdentifier::parse(request)?;
        if !is_installed(vault, &id) {
            bail!("module '{id}' is not installed");
        }
        return Ok(id);
    }

    let entry = vault
        .modules
        .get(request)
        .ok_or_else(|| anyhow::anyhow!("module '{request}' is not installed"))?;

    if let Some(enabled) = &entry.enabled
        && entry.versions.get(enabled).is_some_and(|store| store.installed)
    {
        return Ok(StoreIdentifier::new(request, enabled)?);
    }

    let version = entry
        .versions
        .iter()
        .filter(|(_, store)| store.installed)
        .max_by(|(left, _), (right, _)| compare_versions(left, right))
        .map(|(version, _)| version)
        .ok_or_else(|| anyhow::anyhow!("module '{request}' is not installed"))?;

    Ok(StoreIdentifier::new(request, version)?)
}

pub(crate) fn update_plan(catalog: &Catalog, vault: &Vault) -> Result<Vec<StoreIdentifier>> {
    let mut targets: BTreeMap<String, StoreIdentifier> = BTreeMap::new();

    for module in vault.modules.keys() {
        let Ok(current) = installed_target(vault, module) else {
            continue;
        };
        let Ok(target) = catalog.resolve(module) else {
            continue;
        };
        if compare_versions(target.version(), current.version()) == std::cmp::Ordering::Greater {
            let _ = targets.insert(module.clone(), target);
        }
    }

    let mut queue: Vec<StoreIdentifier> = targets.values().cloned().collect();
    while let Some(target) = queue.pop() {
        for (dependency, range) in catalog.dependencies(&target) {
            if dependency == SPOTIFY_DEPENDENCY {
                continue;
            }

            let requirement = VersionReq::parse(&range).with_context(|| {
                format!("invalid dependency range '{range}' for '{dependency}'")
            })?;
            if installed_satisfying(vault, &dependency, &requirement).is_some() {
                continue;
            }

            let dependency_target = catalog.resolve_version(&dependency, &requirement)?;
            match targets.get(&dependency) {
                Some(existing) if existing == &dependency_target => {}
                Some(existing) => bail!(
                    "dependency conflict for '{dependency}': {} and {}",
                    existing.version(),
                    dependency_target.version()
                ),
                None => {
                    let _ = targets.insert(dependency, dependency_target.clone());
                    queue.push(dependency_target);
                }
            }
        }
    }

    let mut order = Vec::new();
    let mut visiting = BTreeSet::new();
    let mut done = BTreeSet::new();
    for target in targets.values() {
        visit_update(target, &targets, catalog, &mut order, &mut visiting, &mut done)?;
    }

    Ok(order)
}

fn visit_update(
    target: &StoreIdentifier,
    targets: &BTreeMap<String, StoreIdentifier>,
    catalog: &Catalog,
    order: &mut Vec<StoreIdentifier>,
    visiting: &mut BTreeSet<String>,
    done: &mut BTreeSet<String>,
) -> Result<()> {
    let module = target.module_identifier().to_string();
    if done.contains(&module) {
        return Ok(());
    }
    if !visiting.insert(module.clone()) {
        bail!("update dependency cycle detected at '{module}'");
    }

    for (dependency, _) in catalog.dependencies(target) {
        if let Some(dependency_target) = targets.get(&dependency) {
            visit_update(dependency_target, targets, catalog, order, visiting, done)?;
        }
    }

    let _ = visiting.remove(&module);
    let _ = done.insert(module);
    order.push(target.clone());
    Ok(())
}

pub(crate) fn disable_plan(vault: &Vault, target: &str) -> DisablePlan {
    let mut reverse: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (module, entry) in &vault.modules {
        let Some(enabled) = &entry.enabled else {
            continue;
        };
        let Some(store) = entry.versions.get(enabled) else {
            continue;
        };

        for dependency in store.dependencies.keys() {
            if dependency == SPOTIFY_DEPENDENCY {
                continue;
            }
            let _ = reverse.entry(dependency.clone()).or_default().insert(module.clone());
        }
    }

    let mut dependants = Vec::new();
    let mut visiting = BTreeSet::new();
    collect_dependants(target, &reverse, &mut dependants, &mut visiting);

    DisablePlan { dependants }
}

fn collect_dependants(
    module: &str,
    reverse: &BTreeMap<String, BTreeSet<String>>,
    dependants: &mut Vec<String>,
    visiting: &mut BTreeSet<String>,
) {
    if !visiting.insert(module.to_string()) {
        return;
    }

    if let Some(children) = reverse.get(module) {
        for child in children {
            if dependants.contains(child) {
                continue;
            }
            collect_dependants(child, reverse, dependants, visiting);
            dependants.push(child.clone());
        }
    }

    let _ = visiting.remove(module);
}

fn installed_satisfying(
    vault: &Vault,
    module: &str,
    requirement: &VersionReq,
) -> Option<StoreIdentifier> {
    let entry = vault.modules.get(module)?;

    if let Some(enabled) = &entry.enabled
        && entry.versions.get(enabled).is_some_and(|store| store.installed)
        && Version::parse(enabled).is_ok_and(|version| requirement.matches(&version))
    {
        return StoreIdentifier::new(module, enabled).ok();
    }

    let version = entry
        .versions
        .iter()
        .filter(|(_, store)| store.installed)
        .filter(|(version, _)| {
            Version::parse(version).is_ok_and(|version| requirement.matches(&version))
        })
        .max_by(|(left, _), (right, _)| compare_versions(left, right))
        .map(|(version, _)| version)?;

    StoreIdentifier::new(module, version).ok()
}

fn is_installed(vault: &Vault, id: &StoreIdentifier) -> bool {
    vault.get_version(id).is_some_and(|store| store.installed)
}

fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    match (Version::parse(left), Version::parse(right)) {
        (Ok(left), Ok(right)) => {
            left.cmp(&right).then_with(|| left.to_string().cmp(&right.to_string()))
        }
        _ => left.cmp(right),
    }
}
