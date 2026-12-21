//! RGSS: XP and VX write a sequence of Marshal streams; Ace writes a header
//! followed by a symbol-keyed contents hash. Keep each stream's link table.
use super::{Actor, Encoding, Engine, Names, Result, SaveDocument, SaveError, Variable};
use marshal_rs::{Arena, Kind, ValueId, ValueRef};
use std::{collections::BTreeMap, fs, path::Path};

mod inspector;
pub(super) use inspector::inspect;

type Ref<'a> = ValueRef<'a, 'a>;
type Location = (usize, ValueId);
const INVALID: SaveError = SaveError::Field("Ruby Marshal");

pub(super) fn detect(bytes: &[u8]) -> Result<Engine> {
    let streams = marshal_rs::load_many(bytes).map_err(|_| INVALID)?;
    let party = section(&streams, "party").ok_or(INVALID)?;
    if ValueRef::root(&streams[party.0]).kind() == Kind::Hash {
        return Ok(Engine::VXAce);
    }
    let xp = node(&streams, party)
        .get("actors")
        .is_some_and(|v| v.array().any(|a| a.kind() == Kind::Object));
    Ok(if xp { Engine::XP } else { Engine::VX })
}

fn text(v: Ref<'_>) -> Option<String> {
    if v.is_user_defined() {
        return None;
    }
    Some(std::str::from_utf8(v.as_bytes()?).ok()?.to_owned())
}

fn int(v: Option<Ref<'_>>) -> i64 {
    v.and_then(|v| v.as_i64()).unwrap_or_default()
}

fn id(v: Ref<'_>) -> Option<u32> {
    u32::try_from(v.as_i64()?).ok()
}

fn section(streams: &[Arena<'_>], key: &str) -> Option<Location> {
    for (i, stream) in streams.iter().enumerate().rev() {
        let root = ValueRef::root(stream);
        let class = root.class_name().unwrap_or_default();
        let role = class.rsplit(|c| matches!(c, b'_' | b':')).next()?;
        if role.eq_ignore_ascii_case(key.as_bytes())
            || (key == "party" && root.get("gold").is_some())
        {
            return Some((i, root.id()));
        }
        let value = root
            .lookup_symbol(key)
            .or_else(|| {
                if key == "actors" && root.get("gold").is_some() {
                    None
                } else {
                    root.get(key)
                }
            })
            .or_else(|| {
                root.entries()
                    .find(|(k, _)| k.as_bytes() == Some(key.as_bytes()))
                    .map(|(_, v)| v)
            });
        if let Some(v) = value {
            return Some((i, v.id()));
        }
    }
    None
}

fn node<'a>(streams: &'a [Arena<'_>], (i, key): Location) -> Ref<'a> {
    ValueRef::new(&streams[i], key)
}

fn collection(streams: &[Arena<'_>], key: &str) -> Option<Location> {
    let loc = section(streams, key)?;
    let v = node(streams, loc);
    Some((loc.0, v.get("data").unwrap_or(v).id()))
}

fn entries<'a>(v: &'a Ref<'a>) -> impl Iterator<Item = (u32, Ref<'a>)> + 'a {
    v.array()
        .enumerate()
        .skip(1)
        .map(|(i, x)| (i as u32, x))
        .chain(v.entries().filter_map(|(k, x)| Some((id(k)?, x))))
}

fn members(streams: &[Arena<'_>], party: Location) -> Vec<(u32, Location)> {
    let Some(list) = node(streams, party).get("actors") else {
        return vec![];
    };
    let actors = collection(streams, "actors");
    list.array()
        .filter_map(|member| {
            if let Some(id) = id(member) {
                let loc = actors?;
                let actor = node(streams, loc).at(id as usize)?;
                return (!actor.is_nil()).then_some((id, (loc.0, actor.id())));
            }
            // XP stores the actual Game_Actor objects on the party.
            let actor_id = id(member.get("actor_id").or_else(|| member.get("id"))?)?;
            Some((actor_id, (party.0, member.id())))
        })
        .collect()
}

fn actor(id: u32, v: Ref<'_>) -> Actor {
    let class = int(v.get("class_id"));
    let exp = v.get("exp").and_then(|x| {
        x.entries()
            .find(|(k, _)| k.as_i64() == Some(class))
            .map(|(_, n)| n)
            .or(Some(x))
    });
    let bonus = |i, key, alt| {
        int(v
            .get("param_plus")
            .and_then(|p| p.at(i))
            .or_else(|| v.get(key))
            .or_else(|| v.get(alt)))
    };
    Actor {
        id,
        name: v.get("name").and_then(text).unwrap_or_default(),
        level: int(v.get("level")),
        exp: int(exp),
        hp: int(v.get("hp")),
        mp: int(v.get("mp").or_else(|| v.get("sp"))),
        attack: bonus(2, "atk_plus", "str_plus"),
        defense: bonus(3, "def_plus", "pdef_plus"),
        agility: bonus(6, "agi_plus", "agi_plus"),
        luck: bonus(7, "luk_plus", "luk_plus"),
    }
}

fn frames(streams: &[Arena<'_>]) -> Option<Location> {
    if let Some(loc) = section(streams, "system") {
        if let Some(n) = node(streams, loc).get("frames_on_save") {
            return Some((loc.0, n.id()));
        }
    }
    let v = ValueRef::root(streams.get(1)?);
    v.as_i64().map(|_| (1, v.id()))
}

pub(super) fn decode(engine: Engine, bytes: &[u8]) -> Result<SaveDocument> {
    let streams = marshal_rs::load_many(bytes).map_err(|_| INVALID)?;
    let party = section(&streams, "party").ok_or(SaveError::Field("Ruby party"))?;
    let p = node(&streams, party);
    let mut doc = SaveDocument::binary(engine, Encoding::RubyMarshal, bytes);
    doc.metadata.gold = int(p.get("gold"));
    doc.metadata.steps = int(p.get("steps"));
    let n = int(frames(&streams).map(|loc| node(&streams, loc)));
    // XP's default Graphics.frame_rate is 40 rather than 60.
    doc.metadata.playtime_frames = if engine == Engine::XP {
        n.checked_mul(3).ok_or(INVALID)? / 2
    } else {
        n
    };
    doc.actors = members(&streams, party)
        .into_iter()
        .map(|(id, loc)| actor(id, node(&streams, loc)))
        .collect();
    for (key, counts) in [
        ("items", &mut doc.inventory.items),
        ("weapons", &mut doc.inventory.weapons),
        ("armors", &mut doc.inventory.armors),
    ] {
        if let Some(v) = p.get(key) {
            counts.extend(entries(&v).filter_map(|(id, x)| Some((id, x.as_i64()?))));
        }
    }
    if let Some(loc) = collection(&streams, "switches") {
        doc.switches
            .extend(entries(&node(&streams, loc)).filter_map(|(id, x)| Some((id, x.as_bool()?))));
    }
    if let Some(loc) = collection(&streams, "variables") {
        for (id, x) in entries(&node(&streams, loc)) {
            let value = if let Some(n) = x.as_i64() {
                Variable::Number(n.into())
            } else if let Some(n) = x.as_f64().and_then(serde_json::Number::from_f64) {
                Variable::Number(n)
            } else if let Some(s) = text(x) {
                Variable::String(s)
            } else {
                continue;
            };
            doc.variables.insert(id, value);
        }
    }
    Ok(doc)
}

fn number(arena: &mut Arena<'_>, n: i64) -> ValueId {
    if (-(1 << 30)..(1 << 30)).contains(&n) {
        arena.push_fixnum(n as i32)
    } else {
        arena.push_bignum(n < 0, n.unsigned_abs().to_le_bytes().to_vec())
    }
}

fn set_int(a: &mut Arena<'_>, obj: ValueId, key: &str, n: i64) -> Result<()> {
    if int(ValueRef::new(a, obj).get(key)) != n {
        let value = number(a, n);
        a.set_member_value(obj, key.as_bytes(), value)
            .ok_or(INVALID)?;
    }
    Ok(())
}

// Edit slots, not shared scalar nodes. Hash defaults and unrelated keys remain intact.
fn set_slot(a: &mut Arena<'_>, obj: ValueId, key: u32, value: Option<ValueId>) -> Result<()> {
    let v = ValueRef::new(a, obj);
    let len = v.len();
    match v.kind() {
        Kind::Array => {
            let index = key as usize;
            if index >= len {
                if index > 1_000_000 {
                    return Err(INVALID);
                }
                let nil = a.push_nil();
                if !a.insert_array_values(obj, len, &vec![nil; index + 1 - len]) {
                    return Err(INVALID);
                }
            }
            let val = value.unwrap_or_else(|| a.push_nil());
            a.set_array_value(obj, index, val).ok_or(INVALID)?;
        }
        Kind::Hash => {
            let pos = v.entries().position(|(k, _)| id(k) == Some(key));
            match (pos, value) {
                (Some(i), Some(val)) => {
                    a.set_hash_value(obj, i, val).ok_or(INVALID)?;
                }
                (Some(i), None) => {
                    a.remove_hash_entry(obj, i).ok_or(INVALID)?;
                }
                (None, Some(val)) => {
                    let k = number(a, key.into());
                    if !a.insert_hash_entry(obj, len, k, val) {
                        return Err(INVALID);
                    }
                }
                _ => {}
            }
        }
        _ => return Err(INVALID),
    }
    Ok(())
}

fn update<T: PartialEq>(
    a: &mut Arena<'_>,
    obj: ValueId,
    old: &BTreeMap<u32, T>,
    new: &BTreeMap<u32, T>,
    make: impl Fn(&mut Arena<'_>, &T) -> ValueId,
) -> Result<()> {
    for &key in old.keys().filter(|k| !new.contains_key(k)) {
        set_slot(a, obj, key, None)?;
    }
    for (&key, value) in new {
        if old.get(&key) != Some(value) {
            let val = make(a, value);
            set_slot(a, obj, key, Some(val))?;
        }
    }
    Ok(())
}

fn edit_actor(a: &mut Arena<'_>, obj: ValueId, old: &Actor, new: &Actor) -> Result<()> {
    if old.name != new.name {
        let name = ValueRef::new(a, obj).get("name").ok_or(INVALID)?.id();
        a.set_str_content(name, new.name.as_bytes().to_vec())
            .or_else(|| a.set_bytes_content(name, new.name.as_bytes().to_vec()))
            .ok_or(INVALID)?;
    }
    if old.level != new.level {
        set_int(a, obj, "level", new.level)?;
    }
    if old.hp != new.hp {
        set_int(a, obj, "hp", new.hp)?;
    }
    let mp = if ValueRef::new(a, obj).get("mp").is_some() {
        "mp"
    } else {
        "sp"
    };
    if old.mp != new.mp {
        set_int(a, obj, mp, new.mp)?;
    }
    if old.exp != new.exp {
        let v = ValueRef::new(a, obj);
        let exp = v.get("exp").ok_or(INVALID)?;
        if exp.kind() == Kind::Hash {
            let class = v.get("class_id").and_then(id).ok_or(INVALID)?;
            let hash = exp.id();
            let val = number(a, new.exp);
            set_slot(a, hash, class, Some(val))?;
        } else {
            set_int(a, obj, "exp", new.exp)?;
        }
    }
    for (i, key, alt, before, after) in [
        (2, "atk_plus", "str_plus", old.attack, new.attack),
        (3, "def_plus", "pdef_plus", old.defense, new.defense),
        (6, "agi_plus", "agi_plus", old.agility, new.agility),
        (7, "luk_plus", "luk_plus", old.luck, new.luck),
    ] {
        if before == after {
            continue;
        }
        let v = ValueRef::new(a, obj);
        if let Some(params) = v.get("param_plus") {
            let array = params.id();
            let val = number(a, after);
            set_slot(a, array, i, Some(val))?;
        } else {
            let field = if v.get(key).is_some() { key } else { alt };
            set_int(a, obj, field, after)?;
        }
    }
    Ok(())
}

pub(super) fn encode(bytes: &[u8], old: &SaveDocument, doc: &SaveDocument) -> Result<Vec<u8>> {
    let mut streams = marshal_rs::load_many(bytes).map_err(|_| INVALID)?;
    let party = section(&streams, "party").ok_or(INVALID)?;
    let (i, p) = party;
    set_int(&mut streams[i], p, "gold", doc.metadata.gold)?;
    set_int(&mut streams[i], p, "steps", doc.metadata.steps)?;
    if old.metadata.playtime_frames != doc.metadata.playtime_frames {
        let (i, key) = frames(&streams).ok_or(INVALID)?;
        let mut n = doc.metadata.playtime_frames;
        if doc.engine == Engine::XP {
            n = n
                .checked_mul(2)
                .and_then(|n| n.checked_add(1))
                .ok_or(INVALID)?
                / 3;
        }
        streams[i]
            .set_fixnum_value(key, n.try_into().map_err(|_| INVALID)?)
            .ok_or(INVALID)?;
    }
    for (field, before, after) in [
        ("items", &old.inventory.items, &doc.inventory.items),
        ("weapons", &old.inventory.weapons, &doc.inventory.weapons),
        ("armors", &old.inventory.armors, &doc.inventory.armors),
    ] {
        if before != after {
            let key = node(&streams, party).get(field).ok_or(INVALID)?.id();
            update(&mut streams[i], key, before, after, |a, n| number(a, *n))?;
        }
    }
    for ((_, (i, key)), (before, after)) in members(&streams, party)
        .into_iter()
        .zip(old.actors.iter().zip(&doc.actors))
    {
        if before != after {
            edit_actor(&mut streams[i], key, before, after)?;
            // XP serializes party members again in Game_Actors. Party refresh
            // can replace the party's copies with the registry's objects.
            if doc.engine == Engine::XP {
                if let Some(loc) = collection(&streams, "actors") {
                    if let Some(copy) = node(&streams, loc)
                        .at(before.id as usize)
                        .filter(|v| !v.is_nil() && (loc.0, v.id()) != (i, key))
                        .map(|v| v.id())
                    {
                        edit_actor(&mut streams[loc.0], copy, before, after)?;
                    }
                }
            }
        }
    }
    if old.switches != doc.switches {
        let (i, key) = collection(&streams, "switches").ok_or(INVALID)?;
        update(
            &mut streams[i],
            key,
            &old.switches,
            &doc.switches,
            |a, b| a.push_bool(*b),
        )?;
    }
    if old.variables != doc.variables {
        let (i, key) = collection(&streams, "variables").ok_or(INVALID)?;
        update(
            &mut streams[i],
            key,
            &old.variables,
            &doc.variables,
            |a, x| match x {
                Variable::String(s) if doc.engine == Engine::VXAce => a.push_string(s.clone()),
                Variable::String(s) => a.push_bytes(s.as_bytes().to_vec()),
                Variable::Number(n) => match n.as_i64() {
                    Some(i) => number(a, i),
                    None => a.push_f64(n.as_f64().unwrap_or_default()),
                },
            },
        )?;
    }
    Ok(streams.iter().flat_map(marshal_rs::dump).collect())
}

pub(super) fn names(path: &Path, engine: Engine) -> Result<Names> {
    let ext = match engine {
        Engine::XP => "rxdata",
        Engine::VX => "rvdata",
        _ => "rvdata2",
    };
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut names = Names::default();
    for base in [parent.to_path_buf(), parent.join("..")] {
        let dir = base.join("Data");
        let mut found = false;
        for (file, map) in [
            ("Items", &mut names.items),
            ("Actors", &mut names.actors),
            ("Weapons", &mut names.weapons),
            ("Armors", &mut names.armors),
            ("System", &mut names.switches),
        ] {
            let file_path = dir.join(format!("{file}.{ext}"));
            if !file_path.is_file() {
                continue;
            }
            found = true;
            let bytes = fs::read(file_path)?;
            let arena = marshal_rs::load(&bytes).map_err(|_| INVALID)?;
            let root = ValueRef::root(&arena);
            if file == "System" {
                for (field, target) in [("switches", map), ("variables", &mut names.variables)] {
                    if let Some(list) = root.get(field) {
                        target
                            .extend(entries(&list).filter_map(|(i, v)| {
                                Some((i, text(v).filter(|s| !s.is_empty())?))
                            }));
                    }
                }
            } else {
                for (i, v) in entries(&root) {
                    let key = v.get("id").and_then(id).unwrap_or(i);
                    if let Some(s) = v.get("name").and_then(text).filter(|s| !s.is_empty()) {
                        map.insert(key, s);
                    }
                    if file == "Items" {
                        if let Some(s) = v
                            .get("description")
                            .and_then(text)
                            .filter(|s| !s.is_empty())
                        {
                            names.item_descriptions.insert(key, s);
                        }
                    }
                }
            }
        }
        if found {
            break;
        }
    }
    Ok(names)
}
