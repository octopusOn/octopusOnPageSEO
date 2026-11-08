//! The HTML parser profiles and the user's overrides of them.
//!
//! The profiles read result pages stored by the former browser mode (removed in ADR 0086):
//! snapshots taken with it can still be re-read after a selector fix.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use octopuson_serp::Engine;
use octopuson_serp::mapping::CompiledMapping;
use octopuson_serp::profile::{ProfileOverride, apply_override, builtin};
use serde::{Deserialize, Serialize};

use crate::files::write_atomically;
use crate::{SerpAppError, SerpWorkspace};

/// A parser profile as used, with what changed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParserInfo {
    /// Engine.
    pub engine: Engine,
    /// Key recorded with snapshots (`google-html@1`, `google-html@1+local`).
    pub key: String,
    /// Whether a user override is applied.
    pub patched: bool,
    /// The override was written for another revision of the built-in profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale_base: Option<String>,
    /// Why the override is not applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The effective mapping as JSON.
    pub mapping: serde_json::Value,
    /// Key of the built-in profile (`google-html@1`), which overrides are written against.
    pub base: String,
    /// The user's override (a JSON merge patch of the mapping), applied or not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<serde_json::Value>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct OverridesFile {
    version: u32,
    overrides: Vec<ProfileOverride>,
}

fn overrides_path(data_dir: &Path) -> PathBuf {
    data_dir.join("parser-overrides.json")
}

fn load_overrides(path: &Path) -> Result<Vec<ProfileOverride>, SerpAppError> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<OverridesFile>(&text)
            .map(|file| file.overrides)
            .map_err(|error| SerpAppError::invalid_file(path, error)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(SerpAppError::Io {
            path: path.to_owned(),
            source,
        }),
    }
}

impl SerpWorkspace {
    /// The parser profiles in use, with overrides applied where they are valid.
    ///
    /// # Errors
    /// [`SerpAppError`] for an unreadable overrides file.
    pub fn parsers(&self) -> Result<Vec<ParserInfo>, SerpAppError> {
        let overrides = load_overrides(&overrides_path(self.data_dir()))?;
        Engine::ALL
            .into_iter()
            .map(|engine| {
                let base = builtin(engine)
                    .map_err(|error| SerpAppError::InvalidProvider(error.to_string()))?;
                let mut info = ParserInfo {
                    engine,
                    key: base.key(),
                    patched: false,
                    stale_base: None,
                    error: None,
                    mapping: serde_json::to_value(&base.mapping).unwrap_or_default(),
                    base: base.key(),
                    patch: overrides
                        .iter()
                        .find(|patch| patch.engine == engine)
                        .map(|patch| patch.mapping.clone()),
                };
                if let Some(patch) = overrides
                    .iter()
                    .find(|patch| patch.engine == engine && patch.enabled)
                {
                    match apply_override(&base, patch) {
                        Ok(effective) => {
                            info.key = effective.key(true);
                            info.patched = true;
                            info.stale_base = effective.stale_base;
                            info.mapping = serde_json::to_value(&effective.profile.mapping)
                                .unwrap_or_default();
                        }
                        Err(error) => info.error = Some(error.to_string()),
                    }
                }
                Ok(info)
            })
            .collect()
    }

    /// Saves (or replaces) the override of an engine's parser profile after checking it.
    ///
    /// # Errors
    /// [`SerpAppError::InvalidProvider`] when the patched profile is invalid.
    pub fn save_parser_override(&self, patch: ProfileOverride) -> Result<(), SerpAppError> {
        let base = builtin(patch.engine)
            .map_err(|error| SerpAppError::InvalidProvider(error.to_string()))?;
        apply_override(&base, &patch)
            .map_err(|error| SerpAppError::InvalidProvider(error.to_string()))?;
        let path = overrides_path(self.data_dir());
        let mut overrides = load_overrides(&path)?;
        overrides.retain(|existing| existing.engine != patch.engine);
        overrides.push(patch);
        save_overrides(&path, overrides)
    }

    /// Removes the override of an engine's parser profile.
    ///
    /// # Errors
    /// I/O errors.
    pub fn remove_parser_override(&self, engine: Engine) -> Result<(), SerpAppError> {
        let path = overrides_path(self.data_dir());
        let mut overrides = load_overrides(&path)?;
        overrides.retain(|existing| existing.engine != engine);
        save_overrides(&path, overrides)
    }

    /// Compiled profiles by engine, with the keys snapshots record.
    pub(crate) fn compiled_parsers(
        &self,
    ) -> Result<BTreeMap<Engine, (CompiledMapping, String)>, SerpAppError> {
        let mut compiled = BTreeMap::new();
        for info in self.parsers()? {
            let mapping: octopuson_serp::mapping::Mapping = serde_json::from_value(info.mapping)
                .map_err(|error| SerpAppError::InvalidProvider(error.to_string()))?;
            let mapping = mapping
                .compile()
                .map_err(|error| SerpAppError::InvalidProvider(error.to_string()))?;
            compiled.insert(info.engine, (mapping, info.key));
        }
        Ok(compiled)
    }
}

fn save_overrides(path: &Path, overrides: Vec<ProfileOverride>) -> Result<(), SerpAppError> {
    let text = serde_json::to_string_pretty(&OverridesFile {
        version: 1,
        overrides,
    })
    .map_err(|error| SerpAppError::InvalidProvider(error.to_string()))?;
    write_atomically(path, text.as_bytes())
}
