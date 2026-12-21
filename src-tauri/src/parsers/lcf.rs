//! LcfSaveData (RPG Maker 2000/2003). Scalar integers use big-endian
//! base-128 groups. Packed vectors use fixed-width little-endian elements.
use super::{Actor, Encoding, Engine, Result, SaveDocument, SaveError, Variable};
use serde_json::{json, Value};

const HEADER: &[u8] = b"\x0bLcfSaveData";
const SYSTEM: u32 = 0x65;
const ACTORS: u32 = 0x6c;
const INVENTORY: u32 = 0x6d;
const INVALID: SaveError = SaveError::Field("LCF save data");

fn read(input: &mut &[u8]) -> Result<u32> {
    let mut n = 0u32;
    for _ in 0..5 {
        let (byte, rest) = input.split_first().ok_or(INVALID)?;
        *input = rest;
        n = n.checked_mul(128).ok_or(INVALID)? | u32::from(byte & 127);
        if byte & 128 == 0 {
            return Ok(n);
        }
    }
    Err(INVALID)
}

fn write(n: u32, out: &mut Vec<u8>) {
    for shift in [28, 21, 14, 7] {
        if n >> shift != 0 {
            out.push((n >> shift) as u8 | 128);
        }
    }
    out.push((n & 127) as u8);
}

// Keep order, unrecognized payloads and untouched chunk headers verbatim.
struct Chunk {
    id: u32,
    header: Vec<u8>,
    data: Vec<u8>,
}

#[derive(Default)]
struct Fields {
    chunks: Vec<Chunk>,
    terminated: bool,
}

impl Fields {
    fn parse(input: &mut &[u8]) -> Result<Self> {
        let mut fields = Self::default();
        while !input.is_empty() {
            let start = *input;
            let id = read(input)?;
            if id == 0 {
                fields.terminated = true;
                break;
            }
            let size = read(input)? as usize;
            let header = start[..start.len() - input.len()].to_vec();
            let (data, rest) = input.split_at_checked(size).ok_or(INVALID)?;
            *input = rest;
            fields.chunks.push(Chunk {
                id,
                header,
                data: data.to_vec(),
            });
        }
        Ok(fields)
    }

    fn complete(mut input: &[u8]) -> Result<Self> {
        let fields = Self::parse(&mut input)?;
        if !input.is_empty() {
            return Err(INVALID);
        }
        Ok(fields)
    }

    fn bytes(self) -> Vec<u8> {
        let mut out = vec![];
        for chunk in self.chunks {
            out.extend(chunk.header);
            out.extend(chunk.data);
        }
        if self.terminated {
            out.push(0);
        }
        out
    }

    fn get(&self, id: u32) -> &[u8] {
        self.chunks
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.data.as_slice())
            .unwrap_or_default()
    }

    fn set(&mut self, id: u32, data: Vec<u8>) -> Result<()> {
        let mut header = vec![];
        write(id, &mut header);
        write(data.len().try_into().map_err(|_| INVALID)?, &mut header);
        let chunk = Chunk { id, header, data };
        if let Some(old) = self.chunks.iter_mut().find(|c| c.id == id) {
            if old.data != chunk.data {
                *old = chunk;
            }
        } else {
            let pos = self
                .chunks
                .iter()
                .position(|c| c.id > id)
                .unwrap_or(self.chunks.len());
            self.chunks.insert(pos, chunk);
        }
        Ok(())
    }

    fn int(&self, id: u32, default: i64) -> Result<i64> {
        let mut data = self.get(id);
        if data.is_empty() {
            return Ok(default);
        }
        let n = read(&mut data)? as i32;
        if !data.is_empty() {
            return Err(INVALID);
        }
        Ok(n.into())
    }

    fn change(&mut self, id: u32, before: i64, after: i64) -> Result<()> {
        if before != after {
            let mut data = vec![];
            write(i32::try_from(after).map_err(|_| INVALID)? as u32, &mut data);
            self.set(id, data)?;
        }
        Ok(())
    }

    fn ids(&self, id: u32) -> Result<Vec<u32>> {
        let (ids, tail) = self.get(id).as_chunks::<2>();
        if !tail.is_empty() {
            return Err(INVALID);
        }
        Ok(ids.iter().map(|&b| u16::from_le_bytes(b) as u32).collect())
    }
}

struct Save {
    root: Fields,
    system: Fields,
    inventory: Fields,
    actors: Vec<(u32, Fields)>,
}

// Show the raw bytes of each chunk, including unknown plugin fields. Separate
// the nested records so lengths and terminators need never be edited by hand.
fn chunk_view(fields: &mut Fields, edits: Option<&Value>) -> Result<Value> {
    let mut view = json!({});
    let mut changes = Vec::new();
    for chunk in &fields.chunks {
        let key = chunk.id.to_string();
        let data = json!(chunk.data);
        if let Some(new) = edits.and_then(|e| e.get(&key)) {
            if new != &data {
                changes.push((chunk.id, serde_json::from_value::<Vec<u8>>(new.clone())?));
            }
        }
        view[key] = data;
    }
    for (id, bytes) in changes {
        fields.set(id, bytes)?;
    }
    Ok(view)
}

pub(super) fn inspect(bytes: &[u8], edits: Option<&Value>) -> Result<(Value, Vec<u8>)> {
    let mut save = Save::parse(bytes)?;
    let mut view = json!({});
    for (id, label, fields) in [
        (SYSTEM, "101 System", &mut save.system),
        (INVENTORY, "109 Inventory", &mut save.inventory),
    ] {
        view[label] = chunk_view(fields, edits.and_then(|e| e.get(label)))?;
        if edits.is_some() && save.root.chunks.iter().any(|c| c.id == id) {
            save.root.set(id, std::mem::take(fields).bytes())?;
        }
    }
    let mut actors = vec![];
    write(save.actors.len() as u32, &mut actors);
    for (id, mut fields) in save.actors {
        let key = id.to_string();
        view["108 Actors"][&key] =
            chunk_view(&mut fields, edits.and_then(|v| v["108 Actors"].get(&key)))?;
        write(id, &mut actors);
        actors.extend(fields.bytes());
    }
    if !save.root.get(ACTORS).is_empty() {
        save.root.set(ACTORS, actors)?;
    }
    let mut rest = Fields::default();
    for chunk in &save.root.chunks {
        if !matches!(chunk.id, SYSTEM | INVENTORY | ACTORS) {
            rest.set(chunk.id, chunk.data.clone())?;
        }
    }
    view["Other chunks"] = chunk_view(&mut rest, edits.and_then(|v| v.get("Other chunks")))?;
    let Some(edits) = edits else {
        return Ok((view, vec![]));
    };
    if edits == &view {
        return Ok((view, bytes.to_owned()));
    }
    for chunk in rest.chunks {
        save.root.set(chunk.id, chunk.data)?;
    }
    let mut out = HEADER.to_vec();
    out.extend(save.root.bytes());
    if inspect(&out, None)?.0 != *edits {
        return Err(SaveError::Field("LCF chunk structure"));
    }
    Ok((view, out))
}

impl Save {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let root = Fields::complete(bytes.strip_prefix(HEADER).ok_or(INVALID)?)?;
        if !root.chunks.iter().any(|c| c.id == INVENTORY) {
            return Err(INVALID);
        }
        let system = Fields::complete(root.get(SYSTEM))?;
        let inventory = Fields::complete(root.get(INVENTORY))?;
        let mut data = root.get(ACTORS);
        let mut actors = vec![];
        if !data.is_empty() {
            let count = read(&mut data)?;
            for _ in 0..count {
                let id = read(&mut data)?;
                let fields = Fields::parse(&mut data)?;
                if !fields.terminated {
                    return Err(INVALID);
                }
                actors.push((id, fields));
            }
            if !data.is_empty() {
                return Err(INVALID);
            }
        }
        Ok(Self {
            root,
            system,
            inventory,
            actors,
        })
    }
}

fn actor(id: u32, fields: &Fields) -> Result<Actor> {
    let name = match fields.get(1) {
        b"\x01" => String::new(), // use database name
        bytes => String::from_utf8_lossy(bytes).into_owned(),
    };
    Ok(Actor {
        id,
        name,
        level: fields.int(31, -1)?,
        exp: fields.int(32, -1)?,
        hp: fields.int(71, -1)?,
        mp: fields.int(72, -1)?,
        attack: fields.int(41, 0)?,
        defense: fields.int(42, 0)?,
        agility: fields.int(44, 0)?,
        luck: 0,
    })
}

pub(super) fn decode(bytes: &[u8]) -> Result<SaveDocument> {
    let save = Save::parse(bytes)?;
    let mut doc = SaveDocument::binary(Engine::Rpg2000_2003, Encoding::Lcf, bytes);
    let inv = &save.inventory;
    doc.metadata.gold = inv.int(21, 0)?;
    doc.metadata.steps = inv.int(42, 0)?;
    doc.metadata.playtime_frames = save.system.int(11, 0)?;
    for id in inv.ids(2)? {
        if let Some((_, f)) = save.actors.iter().find(|(k, _)| *k == id) {
            doc.actors.push(actor(id, f)?);
        }
    }
    // LCF uses one shared database ID space for all equipment and items.
    let ids = inv.ids(12)?;
    if ids.len() != inv.get(13).len() {
        return Err(INVALID);
    }
    doc.inventory
        .items
        .extend(ids.into_iter().zip(inv.get(13).iter().map(|&n| n as i64)));
    for (i, &b) in save.system.get(32).iter().enumerate() {
        doc.switches.insert(i as u32 + 1, b != 0);
    }
    let (vars, tail) = save.system.get(34).as_chunks::<4>();
    if !tail.is_empty() {
        return Err(INVALID);
    }
    for (i, &b) in vars.iter().enumerate() {
        let n = i32::from_le_bytes(b);
        doc.variables
            .insert(i as u32 + 1, Variable::Number(n.into()));
    }
    Ok(doc)
}

fn edit_items(inv: &mut Fields, doc: &SaveDocument) -> Result<()> {
    let items = &doc.inventory.items;
    let ids = inv.ids(12)?;
    let usage = inv.get(14);
    if !usage.is_empty() && usage.len() != ids.len() {
        return Err(INVALID);
    }
    let mut order = vec![];
    let mut counts = vec![];
    let mut uses = vec![];
    for (id, used) in ids
        .iter()
        .enumerate()
        .map(|(i, k)| (k, usage.get(i).copied().unwrap_or_default()))
        .chain(items.keys().filter(|k| !ids.contains(k)).map(|k| (k, 0)))
    {
        if let Some(&n) = items.get(id) {
            order.extend(u16::try_from(*id).map_err(|_| INVALID)?.to_le_bytes());
            counts.push(u8::try_from(n).map_err(|_| INVALID)?);
            uses.push(used);
        }
    }
    if !usage.is_empty() || ids.len() != items.len() {
        inv.set(14, uses)?;
    }
    inv.change(11, ids.len() as i64, items.len() as i64)?;
    inv.set(12, order)?;
    inv.set(13, counts)
}

pub(super) fn encode(bytes: &[u8], old: &SaveDocument, doc: &SaveDocument) -> Result<Vec<u8>> {
    let Save {
        mut root,
        mut system,
        mut inventory,
        actors,
    } = Save::parse(bytes)?;
    inventory.change(21, old.metadata.gold, doc.metadata.gold)?;
    inventory.change(42, old.metadata.steps, doc.metadata.steps)?;
    if old.inventory.items != doc.inventory.items {
        edit_items(&mut inventory, doc)?;
    }
    root.set(INVENTORY, inventory.bytes())?;
    if old.switches != doc.switches
        || old.variables != doc.variables
        || old.metadata.playtime_frames != doc.metadata.playtime_frames
    {
        if root.get(SYSTEM).is_empty() {
            system.terminated = true;
        }
        system.change(
            11,
            old.metadata.playtime_frames,
            doc.metadata.playtime_frames,
        )?;
        if old.switches != doc.switches {
            let mut data = Vec::new();
            for (&id, &val) in &doc.switches {
                if id as usize != data.len() + 1 {
                    return Err(SaveError::Field("LCF switches must be contiguous"));
                }
                let original = system.get(32).get(data.len()).copied().unwrap_or_default();
                data.push(if (original != 0) == val {
                    original
                } else {
                    val as u8
                });
            }
            system.change(31, old.switches.len() as i64, data.len() as i64)?;
            system.set(32, data)?;
        }
        if old.variables != doc.variables {
            let mut data = Vec::new();
            for (&id, value) in &doc.variables {
                if id as usize != data.len() / 4 + 1 {
                    return Err(SaveError::Field("LCF variables must be contiguous"));
                }
                let Variable::Number(n) = value else {
                    return Err(SaveError::Field("LCF integer variable"));
                };
                let n = i32::try_from(n.as_i64().ok_or(INVALID)?).map_err(|_| INVALID)?;
                data.extend(n.to_le_bytes());
            }
            system.change(33, old.variables.len() as i64, doc.variables.len() as i64)?;
            system.set(34, data)?;
        }
        root.set(SYSTEM, system.bytes())?;
    }
    if old.actors != doc.actors {
        let mut data = vec![];
        write(actors.len() as u32, &mut data);
        for (id, mut fields) in actors {
            write(id, &mut data);
            if let Some(new) = doc.actors.iter().find(|a| a.id == id) {
                let prev = actor(id, &fields)?;
                if prev.name != new.name {
                    fields.set(1, new.name.as_bytes().to_vec())?;
                }
                for (key, before, after) in [
                    (31, prev.level, new.level),
                    (32, prev.exp, new.exp),
                    (41, prev.attack, new.attack),
                    (42, prev.defense, new.defense),
                    (44, prev.agility, new.agility),
                    (71, prev.hp, new.hp),
                    (72, prev.mp, new.mp),
                ] {
                    fields.change(key, before, after)?;
                }
            }
            data.extend(fields.bytes());
        }
        root.set(ACTORS, data)?;
    }
    let mut out = HEADER.to_vec();
    out.extend(root.bytes());
    Ok(out)
}
