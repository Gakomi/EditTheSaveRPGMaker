//! Edit mapped fields through `SaveDocument` and plugin-specific values through
//! `raw` for MV/MZ. Classic formats keep their original binary in `raw` so
//! object references and opaque data survive serde and subsequent edits.
mod codec;
mod data;
mod lcf;
mod model;
mod ruby;

use base64::{engine::general_purpose::STANDARD, Engine as _};
pub use data::{find_data_dir, Names};
pub use model::{Actor, Inventory, Metadata, SaveDocument, Variable};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Engine {
    MV,
    MZ,
    VXAce,
    VX,
    XP,
    Rpg2000_2003,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoding {
    LzBase64,
    Zlib,
    ZlibUtf8,
    RubyMarshal,
    Lcf,
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("unsupported save file extension")]
    Extension,
    #[error("invalid or unsupported save compression")]
    Compression,
    #[error("invalid save field: {0}")]
    Field(&'static str),
}

pub type Result<T> = std::result::Result<T, SaveError>;

impl SaveDocument {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        Self::open_bytes(path, &fs::read(path)?)
    }

    pub(crate) fn open_bytes(path: &Path, bytes: &[u8]) -> Result<Self> {
        let mut doc = Self::detect(path, bytes)?;
        if doc.encoding == Encoding::RubyMarshal {
            doc.names = ruby::names(path, doc.engine)?;
        } else if matches!(doc.engine, Engine::MV | Engine::MZ) {
            if let Some(dir) = find_data_dir(path) {
                doc.names = Names::load(dir)?;
            }
        }
        Ok(doc)
    }

    pub fn detect(path: &Path, bytes: &[u8]) -> Result<Self> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if bytes.starts_with(b"\x0bLcfSaveData") {
            return lcf::decode(bytes);
        }
        if bytes.starts_with(&[4, 8]) {
            let engine = match ext.as_str() {
                "rvdata2" => Engine::VXAce,
                "rvdata" => Engine::VX,
                "rxdata" => Engine::XP,
                _ => ruby::detect(bytes)?,
            };
            return ruby::decode(engine, bytes);
        }
        // MZ's UTF-8 wrapper may expand the second byte of the zlib header.
        if bytes.starts_with(b"x") && matches!(bytes.get(1), Some(1 | 94 | 156 | 218 | 194 | 195)) {
            return Self::decode(Engine::MZ, bytes);
        }
        let engine = match ext.as_str() {
            "rmmzsave" => Engine::MZ,
            "rpgsave" => Engine::MV,
            _ => {
                let doc = Self::decode(Engine::MV, bytes).map_err(|_| SaveError::Extension)?;
                return Ok(doc);
            }
        };
        Self::decode(engine, bytes)
    }

    /// Reconcile both views when entering or leaving the raw editor.
    pub fn reconcile(mut self, from_raw: bool) -> Result<Self> {
        if !from_raw {
            self.raw = self.merged_raw()?;
            if matches!(self.encoding, Encoding::RubyMarshal | Encoding::Lcf) {
                let source = self.binary_source()?;
                self.raw["fields"] = match self.encoding {
                    Encoding::RubyMarshal => ruby::inspect(&source, None)?.0,
                    _ => lcf::inspect(&source, None)?.0,
                };
            }
            return Ok(self);
        }
        let mut result = match self.encoding {
            Encoding::RubyMarshal | Encoding::Lcf => {
                let source = self.binary_source()?;
                if let Some(fields) = self.raw.get("fields") {
                    let (_, bytes) = match self.encoding {
                        Encoding::RubyMarshal => ruby::inspect(&source, Some(fields))?,
                        _ => lcf::inspect(&source, Some(fields))?,
                    };
                    Self::decode(self.engine, &bytes)?
                } else {
                    Self::decode(self.engine, &source)?
                }
            }
            _ => Self::from_raw(self.engine, self.encoding, self.raw)?,
        };
        result.names = self.names;
        Ok(result)
    }

    fn binary_source(&self) -> Result<Vec<u8>> {
        STANDARD
            .decode(
                self.raw["binary"]
                    .as_str()
                    .ok_or(SaveError::Field("binary"))?,
            )
            .map_err(|_| SaveError::Field("binary"))
    }

    pub fn decode(engine: Engine, bytes: &[u8]) -> Result<Self> {
        match engine {
            Engine::XP | Engine::VX | Engine::VXAce => return ruby::decode(engine, bytes),
            Engine::Rpg2000_2003 => return lcf::decode(bytes),
            _ => {}
        }
        let (encoding, raw) = codec::decode(engine, bytes)?;
        Self::from_raw(engine, encoding, raw)
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        if matches!(self.encoding, Encoding::RubyMarshal | Encoding::Lcf) {
            let source = self.binary_source()?;
            let old = Self::decode(self.engine, &source)?;
            if old.encoding != self.encoding {
                return Err(SaveError::Field("encoding"));
            }
            if self.same_fields(&old) {
                return Ok(source);
            }
            let bytes = match self.encoding {
                Encoding::Lcf => lcf::encode(&source, &old, self)?,
                _ => ruby::encode(&source, &old, self)?,
            };
            // Never silently discard an edit unsupported by the target engine.
            if !self.same_fields(&Self::decode(self.engine, &bytes)?) {
                return Err(SaveError::Field("edit cannot be represented in this save"));
            }
            return Ok(bytes);
        }
        codec::encode(self.encoding, &self.merged_raw()?)
    }

    fn same_fields(&self, other: &Self) -> bool {
        self.metadata == other.metadata
            && self.actors == other.actors
            && self.inventory == other.inventory
            && self.variables == other.variables
            && self.switches == other.switches
    }

    fn binary(engine: Engine, encoding: Encoding, bytes: &[u8]) -> Self {
        Self {
            engine,
            encoding,
            metadata: Metadata::default(),
            actors: Vec::new(),
            inventory: Inventory::default(),
            switches: Default::default(),
            variables: Default::default(),
            names: Names::default(),
            raw: serde_json::json!({"binary": STANDARD.encode(bytes)}),
        }
    }
}

#[cfg(test)]
mod tests;
