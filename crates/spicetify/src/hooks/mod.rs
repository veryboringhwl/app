pub mod manifest;

pub use manifest::HookSet;

use crate::context::AppContext;
use crate::platform;

#[derive(Debug, Clone)]
pub struct ResolvedHookSets {
    pub spotify_version: Option<semver::Version>,
    pub matching: Vec<HookSet>,
}

impl ResolvedHookSets {
    #[must_use]
    pub fn best_match(&self) -> Option<HookSet> {
        if self.matching.is_empty() {
            return None;
        }
        let mut sorted = self.matching.clone();
        sorted.sort_by(|left, right| {
            let left = semver::Version::parse(&left.hooks_version).ok();
            let right = semver::Version::parse(&right.hooks_version).ok();
            right.cmp(&left)
        });
        sorted.into_iter().next()
    }
}

pub fn resolve_hook_sets(sets: &[HookSet], ctx: &AppContext) -> ResolvedHookSets {
    let spotify_version = platform::detect_spotify_version(&ctx.spotify_exec).ok();

    let matching: Vec<HookSet> = spotify_version.as_ref().map_or_else(Vec::new, |version| {
        sets.iter().filter(|set| set.matches_version(version)).cloned().collect()
    });

    ResolvedHookSets { spotify_version, matching }
}
