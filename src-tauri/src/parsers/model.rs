use super::{Encoding, Engine, Names, Result, SaveError};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveDocument {
    pub engine: Engine,
    pub encoding: Encoding,
    pub metadata: Metadata,
    /// Party order follows `party._actors`. IDs identify existing actors.
    pub actors: Vec<Actor>,
    pub inventory: Inventory,
    pub switches: BTreeMap<u32, bool>,
    pub variables: BTreeMap<u32, Variable>,
    pub names: Names,
    pub raw: Value,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metadata {
    pub gold: i64,
    pub steps: i64,
    /// 60 frames per second. Keep the fractional second across edits.
    pub playtime_frames: i64,
}

impl Metadata {
    pub fn playtime_seconds(&self) -> i64 {
        self.playtime_frames / 60
    }
}

/// Attack, defense, agility and luck are saved modifiers when available.
/// EXP is for the current class. HP and MP are current points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Actor {
    pub id: u32,
    pub name: String,
    pub level: i64,
    pub exp: i64,
    pub hp: i64,
    pub mp: i64,
    pub attack: i64,
    pub defense: i64,
    pub agility: i64,
    pub luck: i64,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub items: BTreeMap<u32, i64>,
    pub weapons: BTreeMap<u32, i64>,
    pub armors: BTreeMap<u32, i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Variable {
    Number(Number),
    String(String),
}

impl Variable {
    fn read(value: &Value) -> Option<Self> {
        match value {
            Value::Number(n) => Some(Self::Number(n.clone())),
            Value::String(s) => Some(Self::String(s.clone())),
            _ => None,
        }
    }
}

// Older MV JsonEx wraps arrays to attach object identity (@c).
fn array(v: &Value) -> &[Value] {
    v.get("@a")
        .unwrap_or(v)
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn array_mut(v: &mut Value) -> Result<&mut Vec<Value>> {
    let v = if v.get("@a").is_some() {
        &mut v["@a"]
    } else {
        v
    };
    v.as_array_mut().ok_or(SaveError::Field("expected array"))
}

fn integer(v: &Value) -> i64 {
    v.as_i64().unwrap_or_default()
}

fn quantities(v: &Value) -> BTreeMap<u32, i64> {
    v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, n)| Some((id.parse().ok()?, n.as_i64()?)))
        .collect()
}

fn indexed<T>(v: &Value, parse: impl Fn(&Value) -> Option<T>) -> BTreeMap<u32, T> {
    array(v)
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(i, v)| Some((i as u32, parse(v)?)))
        .collect()
}

impl Actor {
    fn read(id: u32, v: &Value) -> Self {
        let params = array(&v["_paramPlus"]);
        let bonus = |i: usize| params.get(i).map(integer).unwrap_or_default();
        let class = v["_classId"].to_string();
        Self {
            id,
            name: v["_name"].as_str().unwrap_or_default().into(),
            level: integer(&v["_level"]),
            exp: integer(&v["_exp"][class]),
            hp: integer(&v["_hp"]),
            mp: integer(&v["_mp"]),
            attack: bonus(2),
            defense: bonus(3),
            agility: bonus(6),
            luck: bonus(7),
        }
    }

    fn apply(&self, v: &mut Value) -> Result<()> {
        let old = Self::read(self.id, v);
        if self.name != old.name {
            v["_name"] = self.name.clone().into();
        }
        if self.level != old.level {
            v["_level"] = self.level.into();
        }
        if self.hp != old.hp {
            v["_hp"] = self.hp.into();
        }
        if self.mp != old.mp {
            v["_mp"] = self.mp.into();
        }
        if self.exp != old.exp {
            let class = v["_classId"].as_u64().ok_or(SaveError::Field("_classId"))?;
            v["_exp"]
                .as_object_mut()
                .ok_or(SaveError::Field("_exp"))?
                .insert(class.to_string(), self.exp.into());
        }
        for (index, before, after) in [
            (2, old.attack, self.attack),
            (3, old.defense, self.defense),
            (6, old.agility, self.agility),
            (7, old.luck, self.luck),
        ] {
            if before != after {
                *array_mut(&mut v["_paramPlus"])?
                    .get_mut(index)
                    .ok_or(SaveError::Field("_paramPlus"))? = after.into();
            }
        }
        Ok(())
    }
}

fn update_indexed<T: Serialize + PartialEq>(
    raw: &mut Value,
    section: &'static str,
    parse: impl Fn(&Value) -> Option<T>,
    after: &BTreeMap<u32, T>,
) -> Result<()> {
    let before = indexed(&raw[section]["_data"], parse);
    if &before == after {
        return Ok(());
    }
    let entries = array_mut(
        raw.get_mut(section)
            .and_then(|v| v.get_mut("_data"))
            .ok_or(SaveError::Field(section))?,
    )?;
    for &id in before.keys() {
        if !after.contains_key(&id) {
            entries[id as usize] = Value::Null;
        }
    }
    for (&id, val) in after {
        if before.get(&id) == Some(val) {
            continue;
        }
        let i = id as usize;
        if i == 0 || (i >= entries.len() && i > 1_000_000) {
            return Err(SaveError::Field("switch or variable ID"));
        }
        if i >= entries.len() {
            entries.resize(i + 1, Value::Null);
        }
        entries[i] = serde_json::to_value(val)?;
    }
    Ok(())
}

impl SaveDocument {
    pub(super) fn from_raw(engine: Engine, encoding: Encoding, raw: Value) -> Result<Self> {
        let party = &raw["party"];
        if !party.is_object() {
            return Err(SaveError::Field("party"));
        }
        let actor_data = array(&raw["actors"]["_data"]);
        let actors = array(&party["_actors"])
            .iter()
            .filter_map(|v| {
                let id = u32::try_from(v.as_u64()?).ok()?;
                let actor = actor_data.get(id as usize).filter(|a| a.is_object())?;
                Some(Actor::read(id, actor))
            })
            .collect();
        Ok(Self {
            engine,
            encoding,
            actors,
            metadata: Metadata {
                gold: integer(&party["_gold"]),
                steps: integer(&party["_steps"]),
                playtime_frames: integer(&raw["system"]["_framesOnSave"]),
            },
            inventory: Inventory {
                items: quantities(&party["_items"]),
                weapons: quantities(&party["_weapons"]),
                armors: quantities(&party["_armors"]),
            },
            switches: indexed(&raw["switches"]["_data"], Value::as_bool),
            variables: indexed(&raw["variables"]["_data"], Variable::read),
            names: Names::default(),
            raw,
        })
    }

    pub fn merged_raw(&self) -> Result<Value> {
        if matches!(self.encoding, Encoding::RubyMarshal | Encoding::Lcf) {
            return Ok(serde_json::json!({"binary": super::STANDARD.encode(self.encode()?)}));
        }
        let mut raw = self.raw.clone();
        let party = raw
            .get_mut("party")
            .filter(|p| p.is_object())
            .ok_or(SaveError::Field("party"))?;
        for (key, n) in [
            ("_gold", self.metadata.gold),
            ("_steps", self.metadata.steps),
        ] {
            if integer(&party[key]) != n {
                party[key] = n.into();
            }
        }
        for (key, counts) in [
            ("_items", &self.inventory.items),
            ("_weapons", &self.inventory.weapons),
            ("_armors", &self.inventory.armors),
        ] {
            let before = quantities(&party[key]);
            if &before == counts {
                continue;
            }
            let obj = party[key].as_object_mut().ok_or(SaveError::Field(key))?;
            for id in before.keys() {
                if !counts.contains_key(id) {
                    obj.shift_remove(&id.to_string());
                }
            }
            for (id, count) in counts {
                if before.get(id) != Some(count) {
                    obj.insert(id.to_string(), (*count).into());
                }
            }
        }
        if integer(&raw["system"]["_framesOnSave"]) != self.metadata.playtime_frames {
            let system = raw
                .get_mut("system")
                .filter(|s| s.is_object())
                .ok_or(SaveError::Field("system"))?;
            system["_framesOnSave"] = self.metadata.playtime_frames.into();
        }
        for actor in &self.actors {
            let data = raw
                .pointer_mut("/actors/_data")
                .ok_or(SaveError::Field("actors"))?;
            let v = array_mut(data)?
                .get_mut(actor.id as usize)
                .filter(|v| v.is_object())
                .ok_or(SaveError::Field("actor ID"))?;
            actor.apply(v)?;
        }
        update_indexed(&mut raw, "switches", Value::as_bool, &self.switches)?;
        update_indexed(&mut raw, "variables", Variable::read, &self.variables)?;
        Ok(raw)
    }
}
