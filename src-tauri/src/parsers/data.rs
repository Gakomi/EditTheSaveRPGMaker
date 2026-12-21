use super::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const FILES: [&str; 5] = [
    "Items.json",
    "Weapons.json",
    "Armors.json",
    "System.json",
    "Actors.json",
];

pub fn find_data_dir(save: impl AsRef<Path>) -> Option<PathBuf> {
    let base = save.as_ref().parent()?.join("..");
    ["data", "www/data", "resources/data"]
        .into_iter()
        .map(|dir| base.join(dir))
        .find(|dir| FILES.iter().any(|file| dir.join(file).is_file()))
}

/// Names keyed by the same IDs as inventory, switches and variables.
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Names {
    pub items: BTreeMap<u32, String>,
    pub item_descriptions: BTreeMap<u32, String>,
    pub actors: BTreeMap<u32, String>,
    pub weapons: BTreeMap<u32, String>,
    pub armors: BTreeMap<u32, String>,
    pub switches: BTreeMap<u32, String>,
    pub variables: BTreeMap<u32, String>,
}

fn read(path: PathBuf) -> Result<Value> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(serde_json::from_str(s.trim_start_matches('\u{feff}'))?),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(e.into()),
    }
}

fn labels(array: &Value, field: &str) -> BTreeMap<u32, String> {
    array
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, v)| {
            let id = v["id"].as_u64().unwrap_or(i as u64);
            let name = if field == "name" && v.is_string() {
                v.as_str()
            } else {
                v[field].as_str()
            }?;
            (id > 0 && !name.is_empty()).then_some((u32::try_from(id).ok()?, name.to_owned()))
        })
        .collect()
}

impl Names {
    pub fn load(dir: impl AsRef<Path>) -> Result<Self> {
        let [items, weapons, armors, system, actors] = FILES.map(|file| dir.as_ref().join(file));
        let items = read(items)?;
        let system = read(system)?;
        Ok(Self {
            items: labels(&items, "name"),
            item_descriptions: labels(&items, "description"),
            actors: labels(&read(actors)?, "name"),
            weapons: labels(&read(weapons)?, "name"),
            armors: labels(&read(armors)?, "name"),
            switches: labels(&system["switches"], "name"),
            variables: labels(&system["variables"], "name"),
        })
    }
}
