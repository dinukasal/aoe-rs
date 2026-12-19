//! Save-file storage.
//!
//! On the desktop (and in tests) saves are plain files in the working
//! directory, exactly as before. In the browser there is no writable
//! filesystem, so the same names are stored as `localStorage` entries under
//! an `aoe:save:` prefix. The JS side of that lives in `web/index.html` as a
//! miniquad plugin (see `register_plugin`).

/// localStorage key prefix, shared with the plugin in index.html.
#[cfg(target_arch = "wasm32")]
const PREFIX: &str = "aoe:save:";

/// True when the page was opened with `?mute` (used to start silently,
/// e.g. for automated screenshots or quiet testing).
pub fn start_muted() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        unsafe { js::aoe_start_muted() != 0 }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// Seconds since the Unix epoch (real wall clock, even in the browser).
pub fn now_secs() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        (unsafe { js::aoe_now_ms() } / 1000.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::util::now_secs()
    }
}

/// Write `data` under `name`.
pub fn write_file(name: &str, data: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let key = format!("{PREFIX}{name}");
        let ok = unsafe {
            js::aoe_storage_set(key.as_ptr(), key.len(), data.as_ptr(), data.len())
        };
        if ok == 1 {
            Ok(())
        } else {
            Err("browser storage is full".to_string())
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::write(name, data).map_err(|e| format!("write {name}: {e}"))
    }
}

/// Read the entry stored under `name`.
pub fn read_file(name: &str) -> Result<String, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let key = format!("{PREFIX}{name}");
        // First call only asks for the length, then the buffer is sized once.
        let needed = unsafe { js::aoe_storage_get(key.as_ptr(), key.len(), std::ptr::null_mut(), 0) };
        if needed < 0 {
            return Err(format!("read {name}: not found"));
        }
        let mut buf = vec![0u8; needed as usize];
        let written = unsafe {
            js::aoe_storage_get(key.as_ptr(), key.len(), buf.as_mut_ptr(), buf.len())
        };
        if written != needed {
            return Err(format!("read {name}: storage changed while reading"));
        }
        String::from_utf8(buf).map_err(|e| format!("read {name}: {e}"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read_to_string(name).map_err(|e| format!("read {name}: {e}"))
    }
}

/// Delete the entry stored under `name` (missing entries are ignored).
#[allow(dead_code)]
pub fn remove_file(name: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        let key = format!("{PREFIX}{name}");
        unsafe {
            js::aoe_storage_remove(key.as_ptr(), key.len());
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = std::fs::remove_file(name);
    }
}

/// Every stored entry, newest first, as `(name, modified epoch secs)`.
pub fn list_files() -> Vec<(String, u64)> {
    #[cfg(target_arch = "wasm32")]
    {
        let needed = unsafe { js::aoe_storage_index(std::ptr::null_mut(), 0) };
        if needed <= 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; needed as usize];
        let written = unsafe { js::aoe_storage_index(buf.as_mut_ptr(), buf.len()) };
        if written != needed {
            return Vec::new();
        }
        let json = String::from_utf8_lossy(&buf);
        parse_index(&json)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut out = Vec::new();
        if let Ok(dir) = std::fs::read_dir(".") {
            for entry in dir.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("savegame") && name.ends_with(".json") {
                    let modified = entry
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    out.push((name.into_owned(), modified));
                }
            }
        }
        out.sort_by(|a, b| b.1.cmp(&a.1));
        out
    }
}

/// Parse the plugin's `[{"name":..,"mtime":..}]` index into a sorted list.
#[cfg(target_arch = "wasm32")]
fn parse_index(json: &str) -> Vec<(String, u64)> {
    let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(json) else {
        return Vec::new();
    };
    let mut out: Vec<(String, u64)> = items
        .iter()
        .filter_map(|v| {
            let name = v.get("name")?.as_str()?.to_string();
            let mtime = v.get("mtime").and_then(|m| m.as_u64()).unwrap_or(0);
            Some((name, mtime))
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

#[cfg(target_arch = "wasm32")]
mod js {
    unsafe extern "C" {
        /// Store `val` under `key`; 1 on success, 0 on failure.
        pub fn aoe_storage_set(key: *const u8, key_len: usize, val: *const u8, val_len: usize)
        -> i32;
        /// Copy the value for `key` into `out`; returns its full length, -1 if missing.
        pub fn aoe_storage_get(key: *const u8, key_len: usize, out: *mut u8, out_max: usize)
        -> i32;
        #[allow(dead_code)]
        pub fn aoe_storage_remove(key: *const u8, key_len: usize) -> i32;
        /// JSON index of every stored save; returns its full length.
        pub fn aoe_storage_index(out: *mut u8, out_max: usize) -> i32;
        /// Wall-clock milliseconds since the Unix epoch.
        pub fn aoe_now_ms() -> f64;
        /// 1 when the page URL carries `?mute`.
        pub fn aoe_start_muted() -> i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_a_file() {
        let name = format!("savegame-test-{}.json", now_secs());
        write_file(&name, "{\"hello\":1}").unwrap();
        assert_eq!(read_file(&name).unwrap(), "{\"hello\":1}");
        assert!(list_files().iter().any(|(n, _)| n == &name));
        remove_file(&name);
        assert!(read_file(&name).is_err());
    }
}
