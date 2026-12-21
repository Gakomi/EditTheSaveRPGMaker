//! Project the Ruby object graph as a finite tree. Links, class tags and hash
//! keys describe the structure; only value slots and blob contents are changed.
use super::{number, text, Ref, INVALID};
use crate::parsers::{Result, SaveError};
use marshal_rs::{Arena, Kind, ValueId, ValueRef};
use serde_json::{json, Value};
use std::collections::HashSet;

enum Slot {
    Root,
    Member(ValueId, Vec<u8>),
    Element(ValueId, usize),
    Entry(ValueId, usize),
    Blob(ValueId),
}

#[derive(Default)]
struct View {
    visited: HashSet<ValueId>,
    edits: Vec<(Slot, Value)>,
}

const STRUCTURE: SaveError =
    SaveError::Field("Ruby structure: edit values without changing classes, keys or links");

impl View {
    fn walk(
        &mut self,
        v: Ref<'_>,
        slot: Slot,
        edit: Option<&Value>,
        depth: usize,
    ) -> Result<Value> {
        let id = v.id();
        let kind = v.kind();
        if !matches!(
            kind,
            Kind::Fixnum | Kind::True | Kind::False | Kind::Nil | Kind::Symbol
        ) && (!self.visited.insert(id) || depth >= 90)
        {
            return Ok(json!({"$ref":id}));
        }
        let class = String::from_utf8_lossy(v.class_name().unwrap_or_default());
        match kind {
            Kind::Object | Kind::Struct => {
                let mut fields = json!({"$class":class});
                for (key, child) in v.members() {
                    let name = String::from_utf8_lossy(key);
                    fields[name.as_ref()] = self.walk(
                        child,
                        Slot::Member(id, key.to_vec()),
                        edit.and_then(|e| e.get(name.as_ref())),
                        depth + 1,
                    )?;
                }
                Ok(fields)
            }
            Kind::Array => {
                let mut fields = Vec::new();
                for (i, child) in v.array().enumerate() {
                    fields.push(self.walk(
                        child,
                        Slot::Element(id, i),
                        edit.and_then(|e| e.get(i)),
                        depth + 1,
                    )?);
                }
                Ok(Value::Array(fields))
            }
            Kind::Hash => {
                let mut fields = json!({});
                for (i, (k, child)) in v.entries().enumerate() {
                    let key = if let Some(sym) = k.as_symbol_bytes() {
                        format!(":{}", String::from_utf8_lossy(sym))
                    } else if let Some(n) = k.as_i64() {
                        n.to_string()
                    } else {
                        text(k).unwrap_or_else(|| format!("[key {i}]"))
                    };
                    let key = if fields.get(&key).is_some() {
                        format!("{key} [{i}]")
                    } else {
                        key
                    };
                    fields[&key] = self.walk(
                        child,
                        Slot::Entry(id, i),
                        edit.and_then(|e| e.get(&key)),
                        depth + 1,
                    )?;
                }
                Ok(fields)
            }
            Kind::Bytes | Kind::Str if v.is_user_defined() || text(v).is_none() => {
                let bytes = v.as_bytes().ok_or(INVALID)?;
                let view = json!({"$class":class,"bytes":bytes});
                if let Some(new) = edit
                    .and_then(|e| e.get("bytes"))
                    .filter(|e| **e != view["bytes"])
                {
                    self.edits.push((Slot::Blob(id), new.clone()));
                }
                Ok(view)
            }
            _ => {
                let value = match kind {
                    Kind::Nil => Value::Null,
                    Kind::True | Kind::False => json!(v.as_bool()),
                    Kind::Fixnum | Kind::Bignum => json!(v.as_i64()),
                    Kind::Float => json!(v.as_f64()),
                    Kind::Str | Kind::Bytes => json!(text(v)),
                    Kind::Symbol => return Ok(json!({"$symbol":v.as_str()})),
                    _ => return Ok(json!({"$type":format!("{kind:?}"),"$class":class})),
                };
                if let Some(new) = edit.filter(|e| **e != value) {
                    self.edits.push((slot, new.clone()));
                }
                Ok(value)
            }
        }
    }

    fn apply(self, a: &mut Arena<'_>, legacy: bool) -> Result<()> {
        for (slot, value) in self.edits {
            if let Slot::Blob(id) = slot {
                let data = serde_json::from_value::<Vec<u8>>(value)?;
                if ValueRef::new(a, id).kind() == Kind::Str {
                    a.set_str_content(id, data)
                } else {
                    a.set_bytes_content(id, data)
                }
                .ok_or(INVALID)?;
                continue;
            }
            let new = match value {
                Value::Null => a.push_nil(),
                Value::Bool(b) => a.push_bool(b),
                Value::Number(n) => match n.as_i64() {
                    Some(i) => number(a, i),
                    None => a.push_f64(n.as_f64().ok_or(INVALID)?),
                },
                Value::String(s) if legacy => a.push_bytes(s.into_bytes()),
                Value::String(s) => a.push_string(s),
                _ => return Err(STRUCTURE),
            };
            match slot {
                Slot::Root => a.set_root(new).then_some(new),
                Slot::Member(id, name) => a.set_member_value(id, &name, new),
                Slot::Element(id, i) => a.set_array_value(id, i, new),
                Slot::Entry(id, i) => a.set_hash_value(id, i, new),
                Slot::Blob(_) => unreachable!(),
            }
            .ok_or(INVALID)?;
        }
        Ok(())
    }
}

pub(in crate::parsers) fn inspect(bytes: &[u8], edits: Option<&Value>) -> Result<(Value, Vec<u8>)> {
    let mut streams = marshal_rs::load_many(bytes).map_err(|_| INVALID)?;
    let legacy = streams.len() > 2;
    let mut tree = json!({});
    for (index, a) in streams.iter_mut().enumerate() {
        let key = format!("Stream {}", index + 1);
        let mut view = View::default();
        tree[&key] = view.walk(
            ValueRef::root(a),
            Slot::Root,
            edits.and_then(|e| e.get(&key)),
            0,
        )?;
        view.apply(a, legacy)?;
    }
    let Some(edits) = edits else {
        return Ok((tree, vec![]));
    };
    if *edits == tree {
        return Ok((tree, bytes.to_owned()));
    }
    let output = streams
        .iter()
        .flat_map(marshal_rs::dump)
        .collect::<Vec<_>>();
    if inspect(&output, None)?.0 != *edits {
        return Err(STRUCTURE);
    }
    Ok((tree, output))
}
