//! Pure-Rust dynamic Kiwi binary schema + message codec (compatible with Figma `.fig` & clipboard).
//!
//! Supports:
//! - Decoding embedded binary Kiwi schemas (`decode_binary_schema`)
//! - Decoding dynamic Kiwi messages into `serde_json::Value`
//! - Encoding schemas & messages back to Kiwi binary (used for tests & built-in sample `.fig` generation)
//! - Extracting raw `fig-kiwi` / `fig-jam.` binary buffers from Figma clipboard HTML payloads

use crate::error::{AppError, AppResult};
use base64::Engine;
use serde_json::{Map, Number, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefKind {
    Enum = 0,
    Struct = 1,
    Message = 2,
}

#[derive(Debug, Clone)]
pub struct KiwiField {
    pub name: String,
    /// Negative values are primitives:
    /// -1 = bool, -2 = byte, -3 = int, -4 = uint, -5 = float, -6 = string, -7 = int64, -8 = uint64
    /// Non-negative values index into `KiwiSchema.definitions`.
    pub type_id: i32,
    pub is_array: bool,
    pub value: u32,
}

#[derive(Debug, Clone)]
pub struct KiwiDefinition {
    pub name: String,
    pub kind: DefKind,
    pub fields: Vec<KiwiField>,
}

#[derive(Debug, Clone)]
pub struct KiwiSchema {
    pub definitions: Vec<KiwiDefinition>,
}

impl KiwiSchema {
    pub fn find_definition_index(&self, name: &str) -> Option<usize> {
        self.definitions.iter().position(|d| d.name == name)
    }
}

pub struct ByteReader<'a> {
    data: &'a [u8],
    offset: usize,
    /// Memory that the values decoded from `data` may still take, and the ceiling it started at.
    allowance: usize,
    budget: usize,
}

impl<'a> ByteReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0, allowance: usize::MAX, budget: usize::MAX }
    }

    fn charge(&mut self, bytes: usize) -> AppResult<()> {
        self.allowance = self
            .allowance
            .checked_sub(bytes)
            .ok_or(AppError::FigTooLarge(self.budget as u64 >> 20))?;
        Ok(())
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    pub fn read_byte(&mut self) -> AppResult<u8> {
        if self.offset >= self.data.len() {
            return Err(AppError::Kiwi(format!(
                "Unexpected EOF reading byte at offset {}",
                self.offset
            )));
        }
        let b = self.data[self.offset];
        self.offset += 1;
        Ok(b)
    }

    pub fn read_bytes(&mut self, len: usize) -> AppResult<&'a [u8]> {
        if self.offset + len > self.data.len() {
            return Err(AppError::Kiwi(format!(
                "Unexpected EOF reading {} bytes at offset {} (total {})",
                len,
                self.offset,
                self.data.len()
            )));
        }
        let slice = &self.data[self.offset..self.offset + len];
        self.offset += len;
        Ok(slice)
    }

    pub fn read_bool(&mut self) -> AppResult<bool> {
        Ok(self.read_byte()? != 0)
    }

    pub fn read_var_uint(&mut self) -> AppResult<u32> {
        let mut value: u32 = 0;
        let mut shift: u32 = 0;
        loop {
            let b = self.read_byte()?;
            if shift < 32 {
                value |= ((b & 0x7F) as u32) << shift;
            } else {
                return Err(AppError::Kiwi("Varuint u32 overflow".into()));
            }
            if (b & 0x80) == 0 {
                break;
            }
            shift += 7;
        }
        Ok(value)
    }

    pub fn read_var_int(&mut self) -> AppResult<i32> {
        let v = self.read_var_uint()?;
        Ok(((v >> 1) as i32) ^ -((v & 1) as i32))
    }

    /// Kiwi 64-bit unsigned varint (up to 8 continuation bytes + 1 full 8-bit high byte).
    pub fn read_var_uint64(&mut self) -> AppResult<u64> {
        let mut value: u64 = 0;
        let mut shift: u32 = 0;
        loop {
            let b = self.read_byte()?;
            if shift == 56 {
                value |= (b as u64) << 56;
                break;
            }
            value |= ((b & 0x7F) as u64) << shift;
            if (b & 0x80) == 0 {
                break;
            }
            shift += 7;
        }
        Ok(value)
    }

    pub fn read_var_int64(&mut self) -> AppResult<i64> {
        let v = self.read_var_uint64()?;
        Ok(((v >> 1) as i64) ^ -((v & 1) as i64))
    }

    /// Evan Wallace's Kiwi variable-length float32 encoding:
    /// - Single `0x00` byte encodes `0.0` (or denormal).
    /// - Otherwise 4 little-endian bytes whose bits were rotated `(bits >> 23) | (bits << 9)`.
    pub fn read_var_float(&mut self) -> AppResult<f32> {
        let first = self.read_byte()?;
        if first == 0 {
            return Ok(0.0);
        }
        let rest = self.read_bytes(3)?;
        let rotated = u32::from_le_bytes([first, rest[0], rest[1], rest[2]]);
        let bits = (rotated << 23) | (rotated >> 9);
        Ok(f32::from_bits(bits))
    }

    /// Null-terminated UTF-8 string.
    pub fn read_string(&mut self) -> AppResult<String> {
        let start = self.offset;
        while self.offset < self.data.len() {
            if self.data[self.offset] == 0 {
                let slice = &self.data[start..self.offset];
                self.offset += 1;
                return Ok(String::from_utf8_lossy(slice).into_owned());
            }
            self.offset += 1;
        }
        Err(AppError::Kiwi(format!(
            "Unterminated string starting at offset {}",
            start
        )))
    }
}

pub struct ByteWriter {
    pub buf: Vec<u8>,
}

impl ByteWriter {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn write_byte(&mut self, b: u8) {
        self.buf.push(b);
    }

    pub fn write_bool(&mut self, b: bool) {
        self.buf.push(if b { 1 } else { 0 });
    }

    pub fn write_var_uint(&mut self, mut value: u32) {
        loop {
            let mut byte = (value & 0x7F) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            self.buf.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    pub fn write_var_int(&mut self, value: i32) {
        let zigzag = ((value << 1) ^ (value >> 31)) as u32;
        self.write_var_uint(zigzag);
    }

    pub fn write_var_uint64(&mut self, mut value: u64) {
        let mut count = 0;
        loop {
            if count == 8 {
                self.buf.push((value & 0xFF) as u8);
                break;
            }
            let mut byte = (value & 0x7F) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            self.buf.push(byte);
            count += 1;
            if value == 0 {
                break;
            }
        }
    }

    pub fn write_var_int64(&mut self, value: i64) {
        let zigzag = ((value << 1) ^ (value >> 63)) as u64;
        self.write_var_uint64(zigzag);
    }

    pub fn write_var_float(&mut self, value: f32) {
        let bits = value.to_bits();
        let rotated = (bits >> 23) | (bits << 9);
        if (rotated & 0xFF) == 0 {
            self.buf.push(0);
        } else {
            self.buf.extend_from_slice(&rotated.to_le_bytes());
        }
    }

    pub fn write_string(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
    }
}

/// Decode a Kiwi binary schema buffer.
pub fn decode_binary_schema(bytes: &[u8]) -> AppResult<KiwiSchema> {
    let mut reader = ByteReader::new(bytes);
    let def_count = reader.read_var_uint()? as usize;
    let mut definitions = Vec::with_capacity(def_count.min(4096));

    for _ in 0..def_count {
        let name = reader.read_string()?;
        let kind_byte = reader.read_byte()?;
        let kind = match kind_byte {
            0 => DefKind::Enum,
            1 => DefKind::Struct,
            2 => DefKind::Message,
            other => {
                return Err(AppError::Kiwi(format!(
                    "Invalid Kiwi definition kind {} for '{}'",
                    other, name
                )))
            }
        };
        let field_count = reader.read_var_uint()? as usize;
        let mut fields = Vec::with_capacity(field_count.min(512));
        for _ in 0..field_count {
            let field_name = reader.read_string()?;
            let type_id = reader.read_var_int()?;
            let is_array = reader.read_byte()? != 0;
            let value = reader.read_var_uint()?;
            fields.push(KiwiField {
                name: field_name,
                type_id,
                is_array,
                value,
            });
        }
        definitions.push(KiwiDefinition { name, kind, fields });
    }

    Ok(KiwiSchema { definitions })
}

/// Encode a KiwiSchema into binary schema format.
pub fn encode_binary_schema(schema: &KiwiSchema) -> Vec<u8> {
    let mut writer = ByteWriter::new();
    writer.write_var_uint(schema.definitions.len() as u32);
    for def in &schema.definitions {
        writer.write_string(&def.name);
        writer.write_byte(def.kind as u8);
        writer.write_var_uint(def.fields.len() as u32);
        for field in &def.fields {
            writer.write_string(&field.name);
            writer.write_var_int(field.type_id);
            writer.write_byte(if field.is_array { 1 } else { 0 });
            writer.write_var_uint(field.value);
        }
    }
    writer.buf
}

#[cfg(test)]
fn decode_message(schema: &KiwiSchema, root_name: &str, bytes: &[u8]) -> AppResult<Value> {
    decode_message_within(schema, root_name, bytes, usize::MAX)
}

/// Dynamically decode a Kiwi root message/struct into `serde_json::Value`, refusing one whose values
/// would take more than `budget` bytes of memory.
pub(crate) fn decode_message_within(
    schema: &KiwiSchema,
    root_name: &str,
    bytes: &[u8],
    budget: usize,
) -> AppResult<Value> {
    let root_idx = schema
        .find_definition_index(root_name)
        .ok_or_else(|| AppError::Kiwi(format!("Root definition '{}' not found in schema", root_name)))?;
    let mut reader = ByteReader::new(bytes);
    reader.allowance = budget;
    reader.budget = budget;
    decode_definition(schema, root_idx, &mut reader, 0)
}

fn decode_definition(
    schema: &KiwiSchema,
    def_idx: usize,
    reader: &mut ByteReader<'_>,
    depth: usize,
) -> AppResult<Value> {
    if depth > 64 {
        return Err(AppError::Kiwi("Maximum Kiwi nesting depth exceeded".into()));
    }
    let def = schema
        .definitions
        .get(def_idx)
        .ok_or_else(|| AppError::Kiwi(format!("Definition index {} out of bounds", def_idx)))?;

    let before = reader.remaining();
    let value = decode_body(schema, def, reader, depth)?;
    // The schema comes from the file. A value that takes no bytes could be repeated billions of
    // times by a tiny file.
    if reader.remaining() == before {
        return Err(AppError::Kiwi(format!("Kiwi value '{}' consumes no data", def.name)));
    }
    Ok(value)
}

fn decode_body(
    schema: &KiwiSchema,
    def: &KiwiDefinition,
    reader: &mut ByteReader<'_>,
    depth: usize,
) -> AppResult<Value> {
    match def.kind {
        DefKind::Enum => {
            let v = reader.read_var_uint()?;
            if let Some(field) = def.fields.iter().find(|f| f.value == v) {
                Ok(Value::String(field.name.clone()))
            } else {
                Ok(Value::Number(Number::from(v)))
            }
        }
        DefKind::Struct => {
            let mut map = Map::with_capacity(def.fields.len());
            for field in &def.fields {
                let val = decode_field_value(schema, field, reader, depth + 1)?;
                insert(&mut map, &field.name, val, reader)?;
            }
            Ok(Value::Object(map))
        }
        DefKind::Message => {
            let mut map = Map::new();
            loop {
                if reader.remaining() == 0 {
                    break;
                }
                let field_tag = reader.read_var_uint()?;
                if field_tag == 0 {
                    break;
                }
                let field = def.fields.iter().find(|f| f.value == field_tag).ok_or_else(|| {
                    AppError::Kiwi(format!(
                        "Unknown field tag {} in Kiwi message '{}'",
                        field_tag, def.name
                    ))
                })?;
                let val = decode_field_value(schema, field, reader, depth + 1)?;
                insert(&mut map, &field.name, val, reader)?;
            }
            Ok(Value::Object(map))
        }
    }
}

/// A key costs its text, its `String` and a share of the map's index.
fn insert(
    map: &mut Map<String, Value>,
    key: &str,
    value: Value,
    reader: &mut ByteReader<'_>,
) -> AppResult<()> {
    reader.charge(key.len() + std::mem::size_of::<String>() + 16)?;
    map.insert(key.to_string(), value);
    Ok(())
}

fn decode_field_value(
    schema: &KiwiSchema,
    field: &KiwiField,
    reader: &mut ByteReader<'_>,
    depth: usize,
) -> AppResult<Value> {
    if field.is_array {
        let len = reader.read_var_uint()? as usize;
        // Fast path for byte arrays (blobs/hashes): store as base64 string to keep JSON compact
        if field.type_id == -2 {
            let raw = reader.read_bytes(len)?;
            reader.charge(std::mem::size_of::<Value>() + len.div_ceil(3) * 4)?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(raw);
            return Ok(Value::String(encoded));
        }
        let mut items = Vec::with_capacity(len.min(1024));
        for _ in 0..len {
            items.push(decode_single_type(schema, field.type_id, reader, depth)?);
        }
        Ok(Value::Array(items))
    } else {
        decode_single_type(schema, field.type_id, reader, depth)
    }
}

fn decode_single_type(
    schema: &KiwiSchema,
    type_id: i32,
    reader: &mut ByteReader<'_>,
    depth: usize,
) -> AppResult<Value> {
    // However few bytes it takes in the file, every value takes this much once decoded.
    reader.charge(std::mem::size_of::<Value>())?;
    match type_id {
        -1 => Ok(Value::Bool(reader.read_bool()?)),
        -2 => Ok(Value::Number(Number::from(reader.read_byte()?))),
        -3 => Ok(Value::Number(Number::from(reader.read_var_int()?))),
        -4 => Ok(Value::Number(Number::from(reader.read_var_uint()?))),
        -5 => {
            let f = reader.read_var_float()? as f64;
            if f.is_finite() {
                Ok(Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or(Value::Null))
            } else {
                Ok(Value::Number(Number::from(0)))
            }
        }
        -6 => {
            let text = reader.read_string()?;
            reader.charge(text.len())?;
            Ok(Value::String(text))
        }
        -7 => Ok(Value::Number(Number::from(reader.read_var_int64()?))),
        -8 => Ok(Value::Number(Number::from(reader.read_var_uint64()?))),
        id if id >= 0 => decode_definition(schema, id as usize, reader, depth),
        other => Err(AppError::Kiwi(format!("Unsupported Kiwi type_id {}", other))),
    }
}

/// Encode a `serde_json::Value` according to a `KiwiSchema` definition.
pub fn encode_message(schema: &KiwiSchema, root_name: &str, value: &Value) -> AppResult<Vec<u8>> {
    let root_idx = schema
        .find_definition_index(root_name)
        .ok_or_else(|| AppError::Kiwi(format!("Root definition '{}' not found", root_name)))?;
    let mut writer = ByteWriter::new();
    encode_definition(schema, root_idx, value, &mut writer)?;
    Ok(writer.buf)
}

fn encode_definition(
    schema: &KiwiSchema,
    def_idx: usize,
    value: &Value,
    writer: &mut ByteWriter,
) -> AppResult<()> {
    let def = &schema.definitions[def_idx];
    match def.kind {
        DefKind::Enum => {
            let code = match value {
                Value::String(name) => def
                    .fields
                    .iter()
                    .find(|f| f.name == *name)
                    .map(|f| f.value)
                    .ok_or_else(|| {
                        AppError::Kiwi(format!("Unknown enum variant '{}' in {}", name, def.name))
                    })?,
                Value::Number(n) => n.as_u64().unwrap_or(0) as u32,
                _ => 0,
            };
            writer.write_var_uint(code);
            Ok(())
        }
        DefKind::Struct => {
            let obj = value.as_object().ok_or_else(|| {
                AppError::Kiwi(format!("Expected object for struct '{}'", def.name))
            })?;
            for field in &def.fields {
                let v = obj.get(&field.name).unwrap_or(&Value::Null);
                encode_field_value(schema, field, v, writer)?;
            }
            Ok(())
        }
        DefKind::Message => {
            let obj = value.as_object().ok_or_else(|| {
                AppError::Kiwi(format!("Expected object for message '{}'", def.name))
            })?;
            for field in &def.fields {
                if let Some(v) = obj.get(&field.name) {
                    if !v.is_null() {
                        writer.write_var_uint(field.value);
                        encode_field_value(schema, field, v, writer)?;
                    }
                }
            }
            writer.write_var_uint(0); // end of message sentinel
            Ok(())
        }
    }
}

fn encode_field_value(
    schema: &KiwiSchema,
    field: &KiwiField,
    value: &Value,
    writer: &mut ByteWriter,
) -> AppResult<()> {
    if field.is_array {
        if field.type_id == -2 {
            if let Some(b64) = value.as_str() {
                let raw = base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .map_err(|e| AppError::Kiwi(e.to_string()))?;
                writer.write_var_uint(raw.len() as u32);
                writer.buf.extend_from_slice(&raw);
                return Ok(());
            }
        }
        let arr = value.as_array().cloned().unwrap_or_default();
        writer.write_var_uint(arr.len() as u32);
        for item in &arr {
            encode_single_type(schema, field.type_id, item, writer)?;
        }
        Ok(())
    } else {
        encode_single_type(schema, field.type_id, value, writer)
    }
}

fn encode_single_type(
    schema: &KiwiSchema,
    type_id: i32,
    value: &Value,
    writer: &mut ByteWriter,
) -> AppResult<()> {
    match type_id {
        -1 => writer.write_bool(value.as_bool().unwrap_or(false)),
        -2 => writer.write_byte(value.as_u64().unwrap_or(0) as u8),
        -3 => writer.write_var_int(value.as_i64().unwrap_or(0) as i32),
        -4 => writer.write_var_uint(value.as_u64().unwrap_or(0) as u32),
        -5 => writer.write_var_float(value.as_f64().unwrap_or(0.0) as f32),
        -6 => writer.write_string(value.as_str().unwrap_or("")),
        -7 => writer.write_var_int64(value.as_i64().unwrap_or(0)),
        -8 => writer.write_var_uint64(value.as_u64().unwrap_or(0)),
        id if id >= 0 => encode_definition(schema, id as usize, value, writer)?,
        other => return Err(AppError::Kiwi(format!("Unsupported type_id {}", other))),
    }
    Ok(())
}

/// Extract Figma Kiwi binary buffer from clipboard HTML (`<!--(figma)BASE64(/figma)-->`) or raw base64.
pub fn extract_figma_clipboard_bytes(input: &str) -> AppResult<(Option<Value>, Vec<u8>)> {
    let meta = extract_marker(input, "<!--(figmeta)", "(/figmeta)-->").and_then(|b64| {
        let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(cleaned)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    });

    let b64_payload = if let Some(inner) = extract_marker(input, "<!--(figma)", "(/figma)-->") {
        inner
    } else {
        input.trim()
    };

    let cleaned: String = b64_payload.chars().filter(|c| !c.is_whitespace()).collect();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(cleaned)
        .map_err(|e| {
            AppError::FigmaParse(format!(
                "Clipboard payload does not contain valid Figma base64 Kiwi data: {}",
                e
            ))
        })?;

    Ok((meta, decoded))
}

fn extract_marker<'a>(haystack: &'a str, start_marker: &str, end_marker: &str) -> Option<&'a str> {
    let start = haystack.find(start_marker)? + start_marker.len();
    let rest = &haystack[start..];
    let end = rest.find(end_marker)?;
    Some(&rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_var_float_roundtrip() {
        let samples = [0.0f32, 1.0, -1.0, 0.5, 16.0, 1440.25, -42.125, 0.00390625, 255.0];
        let mut w = ByteWriter::new();
        for &v in &samples {
            w.write_var_float(v);
        }
        let mut r = ByteReader::new(&w.buf);
        for &expected in &samples {
            let got = r.read_var_float().unwrap();
            assert!(
                (got - expected).abs() < 1e-6,
                "expected {}, got {}",
                expected,
                got
            );
        }
    }

    #[test]
    fn test_kiwi_schema_and_message_roundtrip() {
        let schema = KiwiSchema {
            definitions: vec![
                KiwiDefinition {
                    name: "NodeType".into(),
                    kind: DefKind::Enum,
                    fields: vec![
                        KiwiField { name: "FRAME".into(), type_id: 0, is_array: false, value: 1 },
                        KiwiField { name: "TEXT".into(), type_id: 0, is_array: false, value: 2 },
                    ],
                },
                KiwiDefinition {
                    name: "Vec2".into(),
                    kind: DefKind::Struct,
                    fields: vec![
                        KiwiField { name: "x".into(), type_id: -5, is_array: false, value: 1 },
                        KiwiField { name: "y".into(), type_id: -5, is_array: false, value: 2 },
                    ],
                },
                KiwiDefinition {
                    name: "Node".into(),
                    kind: DefKind::Message,
                    fields: vec![
                        KiwiField { name: "name".into(), type_id: -6, is_array: false, value: 1 },
                        KiwiField { name: "type".into(), type_id: 0, is_array: false, value: 2 },
                        KiwiField { name: "size".into(), type_id: 1, is_array: false, value: 3 },
                        KiwiField { name: "visible".into(), type_id: -1, is_array: false, value: 4 },
                    ],
                },
            ],
        };

        let bin_schema = encode_binary_schema(&schema);
        let decoded_schema = decode_binary_schema(&bin_schema).unwrap();
        assert_eq!(decoded_schema.definitions.len(), 3);

        let payload = json!({
            "name": "HeroCard",
            "type": "FRAME",
            "size": { "x": 360.0, "y": 240.5 },
            "visible": true
        });
        let encoded_msg = encode_message(&decoded_schema, "Node", &payload).unwrap();
        let decoded_msg = decode_message(&decoded_schema, "Node", &encoded_msg).unwrap();
        assert_eq!(decoded_msg["name"], "HeroCard");
        assert_eq!(decoded_msg["type"], "FRAME");
        assert_eq!(decoded_msg["size"]["x"], 360.0);
        assert_eq!(decoded_msg["visible"], true);
    }

    #[test]
    fn a_value_that_consumes_no_data_is_rejected() {
        let field = |name: &str, type_id, is_array, value| KiwiField { name: name.into(), type_id, is_array, value };
        let definition = |name: &str, kind, fields| KiwiDefinition { name: name.into(), kind, fields };
        let schema = KiwiSchema {
            definitions: vec![
                definition("Empty", DefKind::Struct, vec![]),
                definition("Node", DefKind::Message, vec![]),
                definition("Message", DefKind::Message, vec![field("empties", 0, true, 1), field("nodes", 1, true, 2)]),
            ],
        };
        // Tag, then an array length of 100 000 that no data backs, so a tiny file could ask for billions.
        for tag in [1u8, 2] {
            let error = decode_message(&schema, "Message", &[tag, 0xA0, 0x8D, 0x06]).unwrap_err();
            assert!(error.to_string().contains("no data"), "{error}");
        }
    }


    #[test]
    fn small_values_cannot_add_up_past_the_budget() {
        let field = |name: &str, type_id, is_array| KiwiField { name: name.into(), type_id, is_array, value: 1 };
        let message = |name: &str, fields| KiwiDefinition { name: name.into(), kind: DefKind::Message, fields };
        // An array of 1 000 entries: tag, length, entries, terminator.
        let payload = |entry: &[u8]| [&[1u8, 0xE8, 0x07][..], &entry.repeat(1000), &[0]].concat();
        // One byte per boolean and three per message, which compress to almost nothing.
        for (type_id, entry) in [(-1, &[0u8][..]), (0, &[1, 0, 0][..])] {
            let schema = KiwiSchema {
                definitions: vec![
                    message("Item", vec![field("flag", -1, false)]),
                    message("Message", vec![field("items", type_id, true)]),
                ],
            };
            let bytes = payload(entry);
            let value = decode_message_within(&schema, "Message", &bytes, 1 << 20).unwrap();
            assert_eq!(value["items"].as_array().unwrap().len(), 1000);
            // Far more than the bytes of the file, far less than what the values take.
            let error = decode_message_within(&schema, "Message", &bytes, bytes.len() * 2).unwrap_err();
            assert!(matches!(error, AppError::FigTooLarge(_)), "{error}");
        }
    }
}
