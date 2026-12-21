pub mod parsers;
#[cfg(all(not(target_arch = "wasm32"), any(feature = "desktop", test)))]
mod translator;

use parsers::SaveDocument;

pub use commands::*;
mod commands {
    use super::SaveDocument;
    #[cfg(not(target_arch = "wasm32"))]
    use std::{fs, path::Path, time::SystemTime};

    #[cfg_attr(feature = "desktop", tauri::command)]
    pub fn open_save(path: String) -> Result<SaveDocument, String> {
        SaveDocument::open(path).map_err(|e| e.to_string())
    }

    #[cfg_attr(feature = "desktop", tauri::command)]
    pub fn sync_document(doc: SaveDocument, from_raw: bool) -> Result<SaveDocument, String> {
        doc.reconcile(from_raw).map_err(|e| e.to_string())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[cfg_attr(feature = "desktop", tauri::command)]
    pub fn save_file(path: String, doc: SaveDocument) -> Result<String, String> {
        let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
        let original = fs::read(&path).map_err(|e| e.to_string())?;
        let current = SaveDocument::detect(&path, &original).map_err(|e| e.to_string())?;
        if current.engine != doc.engine || current.encoding != doc.encoding {
            return Err("The destination format has changed. Reopen the save.".into());
        }
        let updated = doc.encode().map_err(|e| e.to_string())?;
        SaveDocument::decode(doc.engine, &updated).map_err(|e| e.to_string())?;
        replace(&path, &original, &updated)
    }

    #[derive(serde::Serialize)]
    pub struct Backup {
        pub name: String,
        pub modified_ms: u64,
        pub size: u64,
    }

    // Only the exact sibling .bak and the timestamped files produced by
    // replace() belong to this save. Never accept a path supplied as a name.
    #[cfg(not(target_arch = "wasm32"))]
    fn belongs_to(path: &Path, name: &str) -> bool {
        let Some(base) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        let Some(suffix) = name.strip_prefix(base) else {
            return false;
        };
        suffix == ".bak"
            || suffix
                .strip_prefix('.')
                .and_then(|s| s.strip_suffix(".bak"))
                .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[cfg_attr(feature = "desktop", tauri::command)]
    pub fn list_backups(path: String) -> Result<Vec<Backup>, String> {
        let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
        let dir = path.parent().ok_or("Missing save directory")?;
        let mut files = vec![];
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !belongs_to(&path, &name) {
                continue;
            }
            let metadata = entry.metadata().map_err(|e| e.to_string())?;
            if !metadata.is_file() {
                continue;
            }
            let modified_ms = metadata
                .modified()
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |t| t.as_millis() as u64);
            files.push(Backup {
                name,
                modified_ms,
                size: metadata.len(),
            });
        }
        files.sort_by(|a, b| {
            b.modified_ms
                .cmp(&a.modified_ms)
                .then_with(|| b.name.cmp(&a.name))
        });
        Ok(files)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[cfg_attr(feature = "desktop", tauri::command)]
    pub fn restore_backup(path: String, name: String) -> Result<SaveDocument, String> {
        let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
        if !belongs_to(&path, &name) {
            return Err("Backup does not belong to this save.".into());
        }
        let backup = path.with_file_name(name);
        if !fs::symlink_metadata(&backup)
            .map_err(|e| e.to_string())?
            .is_file()
        {
            return Err("Select a regular backup file.".into());
        }
        let bytes = fs::read(backup).map_err(|e| e.to_string())?;
        // Parse using the destination's extension and load its game database
        // before touching the live file. Restore the exact bytes, not a re-encode.
        let doc =
            SaveDocument::open_bytes(&path, &bytes).map_err(|e| format!("Invalid backup: {e}"))?;
        let original = fs::read(&path).map_err(|e| e.to_string())?;
        let current = SaveDocument::detect(&path, &original).map_err(|e| e.to_string())?;
        if current.engine != doc.engine || current.encoding != doc.encoding {
            return Err("Backup format differs from the open save.".into());
        }
        replace(&path, &original, &bytes)?;
        Ok(doc)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn replace(path: &Path, original: &[u8], updated: &[u8]) -> Result<String, String> {
        use std::io::Write;
        use tempfile::NamedTempFile;
        let dir = path.parent().ok_or("Missing save directory")?;

        // Both files are staged on the destination filesystem. A failed write or
        // backup cannot truncate the live save, even when the disk is full.
        let stage = |data: &[u8]| -> std::io::Result<NamedTempFile> {
            let mut file = NamedTempFile::new_in(dir)?;
            file.write_all(data)?;
            file.as_file()
                .set_permissions(fs::metadata(path)?.permissions())?;
            file.as_file().sync_all()?;
            Ok(file)
        };
        let replacement = stage(updated).map_err(|e| e.to_string())?;
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let mut name = path.file_name().ok_or("Missing file name")?.to_owned();
        name.push(format!(".{stamp}.bak"));
        let backup = dir.join(name);
        stage(original)
            .map_err(|e| e.to_string())?
            .persist_noclobber(&backup)
            .map_err(|e| format!("Backup failed: {e}"))?;
        if fs::read(path).map_err(|e| e.to_string())? != original {
            return Err("The save changed during the operation. Reopen it and try again.".into());
        }
        replacement
            .persist(path)
            .map_err(|e| format!("Replacement failed: {e}"))?;
        Ok(backup.to_string_lossy().into_owned())
    }
}

#[cfg(feature = "desktop")]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::open_save,
            commands::save_file,
            commands::list_backups,
            commands::restore_backup,
            translator::translate_labels,
            commands::sync_document
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Tauri");
}

// Browser previews use the same Rust parsers, without filesystem access.
#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub fn parse(name: &str, bytes: &[u8]) -> Result<String, String> {
        let doc = SaveDocument::detect(name.as_ref(), bytes).map_err(|e| e.to_string())?;
        serde_json::to_string(&doc).map_err(|e| e.to_string())
    }

    #[wasm_bindgen]
    pub fn sync(json: &str, from_raw: bool) -> Result<String, String> {
        let doc = serde_json::from_str(json).map_err(|e| e.to_string())?;
        serde_json::to_string(&sync_document(doc, from_raw)?).map_err(|e| e.to_string())
    }

    #[wasm_bindgen]
    pub fn encode(json: &str) -> Result<Vec<u8>, String> {
        let doc: SaveDocument = serde_json::from_str(json).map_err(|e| e.to_string())?;
        doc.encode().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn restore_validates_the_selection_and_is_reversible() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slot.rpgsave");
        let name = path.to_str().unwrap().to_owned();
        let original = include_bytes!("../../reference/samples/file1.rpgsave");
        fs::write(&path, original).unwrap();
        fs::write(dir.path().join("slot.rpgsave.bak"), original).unwrap();
        fs::write(dir.path().join("slot.rpgsave.12.bak"), b"bad").unwrap();
        fs::write(dir.path().join("slot.rpgsave2.12.bak"), original).unwrap();
        fs::create_dir(dir.path().join("slot.rpgsave.11.bak")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&path, dir.path().join("slot.rpgsave.10.bak")).unwrap();
        assert_eq!(list_backups(name.clone()).unwrap().len(), 2);
        for invalid in [
            "../slot.rpgsave.bak",
            "slot.rpgsave.12.bak",
            "slot.rpgsave2.12.bak",
            "slot.rpgsave.10.bak",
        ] {
            assert!(restore_backup(name.clone(), invalid.into()).is_err());
        }
        assert_eq!(fs::read(&path).unwrap(), original);
        let mut doc = open_save(name.clone()).unwrap();
        doc.metadata.gold = 55;
        save_file(name.clone(), doc).unwrap();
        let edited = fs::read(&path).unwrap();
        let restored = restore_backup(name.clone(), "slot.rpgsave.bak".into()).unwrap();
        assert_ne!(restored.metadata.gold, 55);
        assert_eq!(fs::read(&path).unwrap(), original);
        let backups = list_backups(name.clone()).unwrap();
        assert_eq!(backups.len(), 4);
        let undo = backups
            .into_iter()
            .find(|f| fs::read(dir.path().join(&f.name)).unwrap() == edited)
            .unwrap();
        assert_eq!(restore_backup(name, undo.name).unwrap().metadata.gold, 55);
        assert_eq!(fs::read(path).unwrap(), edited);
    }

    #[test]
    fn backup_and_raw_edits_survive_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slot.dat");
        let original = include_bytes!("../../reference/samples/file1.rpgsave");
        fs::write(&path, original).unwrap();
        let name = path.to_str().unwrap().to_owned();
        let mut doc = open_save(name.clone()).unwrap();
        doc.metadata.gold = 12;
        let mut doc = sync_document(doc, false).unwrap();
        assert_eq!(doc.raw["party"]["_gold"], 12);
        doc.raw["party"]["_gold"] = 23.into();
        let doc = sync_document(doc, true).unwrap();
        assert_eq!(doc.metadata.gold, 23);
        let backup = save_file(name.clone(), doc).unwrap();
        assert!(backup.ends_with(".bak"));
        assert_eq!(fs::read(&backup).unwrap(), original);
        let mut doc = open_save(name.clone()).unwrap();
        assert_eq!(doc.metadata.gold, 23);
        let first = fs::read(&path).unwrap();
        doc.metadata.gold = 24;
        let second = save_file(name.clone(), doc).unwrap();
        assert_ne!(second, backup);
        assert_eq!(fs::read(second).unwrap(), first);
        let mut invalid = open_save(name.clone()).unwrap();
        invalid.raw = serde_json::Value::Null;
        assert!(save_file(name.clone(), invalid).is_err());
        assert_eq!(open_save(name).unwrap().metadata.gold, 24);
    }
}
