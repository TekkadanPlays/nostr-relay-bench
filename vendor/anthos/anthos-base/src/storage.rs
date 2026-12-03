//! Cross-target application state & preferences persistence (`AppStorage`) backed by
//! atomic temp-file renames on desktop and `window.localStorage` on `wasm32`.

use std::collections::HashMap;
#[cfg(not(target_family = "wasm"))]
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Clone)]
enum StorageBackend {
    #[cfg(not(target_family = "wasm"))]
    Disk(PathBuf),
    #[cfg(target_family = "wasm")]
    WebPrefix(String),
    Memory(Arc<Mutex<HashMap<String, String>>>),
}

/// Typed key-value persistence store (`get`, `get_or_default`, `set`, `remove`).
#[derive(Clone)]
pub struct AppStorage {
    backend: StorageBackend,
}

fn sanitize_slug(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "anthos-app".to_string()
    } else {
        cleaned
    }
}

#[cfg(not(target_family = "wasm"))]
static OVERRIDE_STORAGE_ROOT: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Overrides the base directory used by [`AppStorage::new`] on embedded/mobile hosts
/// (e.g., Android `context.filesDir`) where desktop env vars (`LOCALAPPDATA`, `HOME`) are unset.
pub fn set_default_storage_root(dir: impl Into<std::path::PathBuf>) {
    #[cfg(not(target_family = "wasm"))]
    {
        let p = dir.into();
        if let Ok(mut guard) = OVERRIDE_STORAGE_ROOT.lock() {
            *guard = (!p.as_os_str().is_empty()).then_some(p);
        }
    }
    #[cfg(target_family = "wasm")]
    let _ = dir.into();
}

#[cfg(not(target_family = "wasm"))]
fn resolve_app_data_dir(slug: &str) -> PathBuf {
    if let Ok(guard) = OVERRIDE_STORAGE_ROOT.lock()
        && let Some(ref root) = *guard
    {
        return root.join(slug);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("anthos-ecosystem").join(slug);
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("anthos-ecosystem").join(slug);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let base = if cfg!(target_os = "macos") {
            PathBuf::from(home).join("Library").join("Application Support")
        } else {
            PathBuf::from(home).join(".config")
        };
        return base.join("anthos-ecosystem").join(slug);
    }
    std::env::temp_dir().join("anthos-ecosystem").join(slug)
}

impl AppStorage {
    /// Opens an isolated persistent store for `app_slug` using platform app-data conventions.
    pub fn new(app_slug: impl AsRef<str>) -> Self {
        let slug = sanitize_slug(app_slug.as_ref());
        #[cfg(not(target_family = "wasm"))]
        {
            Self {
                backend: StorageBackend::Disk(resolve_app_data_dir(&slug)),
            }
        }
        #[cfg(target_family = "wasm")]
        {
            Self {
                backend: StorageBackend::WebPrefix(format!("anthos.{slug}.")),
            }
        }
    }

    /// Opens a disk-backed store rooted at an explicit directory.
    #[cfg(not(target_family = "wasm"))]
    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            backend: StorageBackend::Disk(dir.into()),
        }
    }

    /// Creates an ephemeral in-memory store for deterministic unit/E2E tests.
    pub fn memory() -> Self {
        Self {
            backend: StorageBackend::Memory(Arc::new(Mutex::new(HashMap::new()))),
        }
    }

    pub fn get_raw(&self, key: &str) -> Option<String> {
        let clean = sanitize_slug(key);
        match &self.backend {
            #[cfg(not(target_family = "wasm"))]
            StorageBackend::Disk(dir) => std::fs::read_to_string(dir.join(format!("{clean}.json"))).ok(),
            #[cfg(target_family = "wasm")]
            StorageBackend::WebPrefix(prefix) => web_sys::window()
                .and_then(|w| w.local_storage().ok().flatten())
                .and_then(|st| st.get_item(&format!("{prefix}{clean}")).ok().flatten()),
            StorageBackend::Memory(map) => map.lock().ok()?.get(&clean).cloned(),
        }
    }

    pub fn set_raw(&self, key: &str, json: &str) -> Result<(), String> {
        let clean = sanitize_slug(key);
        match &self.backend {
            #[cfg(not(target_family = "wasm"))]
            StorageBackend::Disk(dir) => {
                std::fs::create_dir_all(dir).map_err(|e| format!("create storage dir: {e}"))?;
                let tmp = dir.join(format!("{clean}.json.tmp"));
                let dst = dir.join(format!("{clean}.json"));
                std::fs::write(&tmp, json).map_err(|e| format!("write storage temp: {e}"))?;
                std::fs::rename(&tmp, &dst).map_err(|e| format!("commit storage file: {e}"))?;
                Ok(())
            }
            #[cfg(target_family = "wasm")]
            StorageBackend::WebPrefix(prefix) => {
                let st = web_sys::window()
                    .and_then(|w| w.local_storage().ok().flatten())
                    .ok_or_else(|| "localStorage unavailable".to_string())?;
                st.set_item(&format!("{prefix}{clean}"), json)
                    .map_err(|_| "localStorage set_item failed".to_string())
            }
            StorageBackend::Memory(map) => {
                let mut g = map.lock().map_err(|_| "storage lock poisoned".to_string())?;
                g.insert(clean, json.to_string());
                Ok(())
            }
        }
    }

    /// Reads and deserializes `key`, returning `None` if missing or invalid JSON.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let raw = self.get_raw(key)?;
        serde_json::from_str(&raw).ok()
    }

    /// Reads `key` or falls back to `T::default()`.
    pub fn get_or_default<T: DeserializeOwned + Default>(&self, key: &str) -> T {
        self.get(key).unwrap_or_default()
    }

    /// Serializes `value` cleanly and persists under `key`.
    pub fn set<T: Serialize>(&self, key: &str, value: &T) -> Result<(), String> {
        let json = serde_json::to_string_pretty(value)
            .map_err(|e| format!("serialize storage value: {e}"))?;
        self.set_raw(key, &json)
    }

    /// Deletes `key` from the backing store if present.
    pub fn remove(&self, key: &str) -> Result<(), String> {
        let clean = sanitize_slug(key);
        match &self.backend {
            #[cfg(not(target_family = "wasm"))]
            StorageBackend::Disk(dir) => {
                let dst = dir.join(format!("{clean}.json"));
                if dst.exists() {
                    std::fs::remove_file(&dst).map_err(|e| format!("remove storage file: {e}"))?;
                }
                Ok(())
            }
            #[cfg(target_family = "wasm")]
            StorageBackend::WebPrefix(prefix) => {
                if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
                    let _ = st.remove_item(&format!("{prefix}{clean}"));
                }
                Ok(())
            }
            StorageBackend::Memory(map) => {
                if let Ok(mut g) = map.lock() {
                    g.remove(&clean);
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    struct Prefs {
        volume: u8,
        theater: bool,
    }

    #[test]
    fn memory_and_disk_storage_roundtrip_and_remove() {
        let mem = AppStorage::memory();
        let prefs = Prefs {
            volume: 82,
            theater: true,
        };
        mem.set("prefs", &prefs).expect("save memory");
        assert_eq!(mem.get::<Prefs>("prefs"), Some(prefs.clone()));
        mem.remove("prefs").expect("remove memory");
        assert_eq!(mem.get::<Prefs>("prefs"), None);

        let dir = std::env::temp_dir().join(format!("anthos_storage_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let disk = AppStorage::with_dir(&dir);
        disk.set("prefs", &prefs).expect("save disk");
        assert_eq!(disk.get::<Prefs>("prefs"), Some(prefs));
        disk.remove("prefs").expect("remove disk");
        assert_eq!(disk.get::<Prefs>("prefs"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
