use super::{Encoding, Engine, Result, SaveError};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use serde_json::Value;
use std::io::{Read, Write};

fn inflate(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut json = Vec::new();
    ZlibDecoder::new(bytes).read_to_end(&mut json)?;
    Ok(json)
}

pub(super) fn decode(engine: Engine, bytes: &[u8]) -> Result<(Encoding, Value)> {
    if engine == Engine::MZ {
        if let Ok(json) = inflate(bytes) {
            return Ok((Encoding::Zlib, serde_json::from_slice(&json)?));
        }
        // MZ can write pako's binary JS string through a UTF-8 filesystem API.
        if let Ok(text) = std::str::from_utf8(bytes) {
            if let Ok(binary) = text
                .chars()
                .map(u8::try_from)
                .collect::<std::result::Result<Vec<_>, _>>()
            {
                if let Ok(json) = inflate(&binary) {
                    return Ok((Encoding::ZlibUtf8, serde_json::from_slice(&json)?));
                }
            }
        }
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| SaveError::Compression)?
        .trim();
    if text.is_empty()
        || !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
    {
        return Err(SaveError::Compression);
    }
    let units = lz_str::decompress_from_base64(text).ok_or(SaveError::Compression)?;
    let json = String::from_utf16(&units).map_err(|_| SaveError::Compression)?;
    Ok((Encoding::LzBase64, serde_json::from_str(&json)?))
}

pub(super) fn encode(encoding: Encoding, raw: &Value) -> Result<Vec<u8>> {
    let json = serde_json::to_string(raw)?;
    if encoding == Encoding::LzBase64 {
        // lz-str 0.2.1 adds one excess '=' whenever padding is needed.
        let mut text = lz_str::compress_to_base64(&json);
        text.truncate(text.trim_end_matches('=').len());
        let mut bytes = text.into_bytes();
        bytes.resize(bytes.len().next_multiple_of(4), b'=');
        return Ok(bytes);
    }
    let mut writer = ZlibEncoder::new(Vec::new(), Compression::fast());
    writer.write_all(json.as_bytes())?;
    let bytes = writer.finish()?;
    if encoding == Encoding::ZlibUtf8 {
        Ok(bytes
            .into_iter()
            .map(char::from)
            .collect::<String>()
            .into_bytes())
    } else {
        Ok(bytes)
    }
}
