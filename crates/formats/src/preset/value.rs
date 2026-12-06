//! Decoded parameter tree (CBOR body of a reference preset) with JavaScript-style value coercion,
//! so the mapping keeps the semantics the presets were tuned against.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use minicbor::data::Type;
use minicbor::decode::Decoder;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Undef,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Bytes(Vec<u8>),
    F32s(Vec<f32>),
    Arr(Vec<Value>),
    Map(Map),
}

/// String-keyed map in insertion order; a repeated key replaces the earlier value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map(Vec<(String, Value)>);

impl Map {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn insert(&mut self, key: &str, v: Value) {
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = v,
            None => self.0.push((key.to_string(), v)),
        }
    }

    pub fn with(mut self, key: &str, v: Value) -> Self {
        self.insert(key, v);
        self
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// `obj[key]` as a map (an object that is not an array, typed array or null).
    pub fn obj(&self, key: &str) -> Option<&Map> {
        self.get(key).and_then(Value::as_map)
    }

    /// `Number(obj[key] ?? def)`.
    pub fn num_or(&self, key: &str, def: f64) -> f64 {
        match self.get(key) {
            None | Some(Value::Null) | Some(Value::Undef) => def,
            Some(v) => v.num(),
        }
    }

    /// `Number(obj[key]) || 0`.
    pub fn num0(&self, key: &str) -> f64 {
        let v = self.get(key).map_or(f64::NAN, Value::num);
        if v.is_nan() {
            0.0
        } else {
            v
        }
    }

    /// `obj[key] === undefined`.
    pub fn undef(&self, key: &str) -> bool {
        matches!(self.get(key), None | Some(Value::Undef))
    }

    pub fn truthy(&self, key: &str) -> bool {
        self.get(key).is_some_and(Value::truthy)
    }

    /// `String(a || b || '')`.
    pub fn first_string(&self, keys: &[&str]) -> String {
        keys.iter()
            .filter_map(|k| self.get(k))
            .find(|v| v.truthy())
            .map(Value::js_string)
            .unwrap_or_default()
    }
}

impl Value {
    pub fn str_v(s: &str) -> Self {
        Value::Str(s.to_string())
    }

    pub fn as_map(&self) -> Option<&Map> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// JavaScript `Number(v)`.
    pub fn num(&self) -> f64 {
        match self {
            Value::Num(v) => *v,
            Value::Bool(b) => *b as u8 as f64,
            Value::Null => 0.0,
            Value::Str(s) => {
                let t = s.trim();
                if t.is_empty() {
                    0.0
                } else {
                    t.parse::<f64>().unwrap_or(f64::NAN)
                }
            }
            _ => f64::NAN,
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            Value::Undef | Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(v) => *v != 0.0 && !v.is_nan(),
            Value::Str(s) => !s.is_empty(),
            _ => true,
        }
    }

    /// JavaScript `String(v)` for the values a preset holds.
    pub fn js_string(&self) -> String {
        match self {
            Value::Undef => "undefined".into(),
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Num(v) => js_num(*v),
            Value::Str(s) => s.clone(),
            Value::Map(_) => "[object Object]".into(),
            Value::Bytes(b) => join(b.iter().map(|&x| js_num(x as f64))),
            Value::F32s(a) => join(a.iter().map(|&x| js_num(x as f64))),
            Value::Arr(a) => join(a.iter().map(|x| match x {
                Value::Null | Value::Undef => String::new(),
                v => v.js_string(),
            })),
        }
    }

    /// Element count of an array-like value (`typeof v.length === 'number'`).
    pub fn len_like(&self) -> Option<usize> {
        match self {
            Value::Arr(a) => Some(a.len()),
            Value::F32s(a) => Some(a.len()),
            Value::Bytes(a) => Some(a.len()),
            Value::Str(s) => Some(s.encode_utf16().count()),
            _ => None,
        }
    }

    /// `Number(v[i])` for every element of an array-like value.
    pub fn numbers(&self) -> Option<Vec<f64>> {
        match self {
            Value::Arr(a) => Some(a.iter().map(Value::num).collect()),
            Value::F32s(a) => Some(a.iter().map(|&x| x as f64).collect()),
            Value::Bytes(a) => Some(a.iter().map(|&x| x as f64).collect()),
            _ => None,
        }
    }
}

fn join(parts: impl Iterator<Item = String>) -> String {
    let mut out = String::new();
    for (i, p) in parts.enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&p);
    }
    out
}

/// JavaScript number to string.
pub fn js_num(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-6..1e21).contains(&a) {
        let s = format!("{:e}", v);
        return match s.split_once('e') {
            Some((m, e)) if !e.starts_with('-') => format!("{}e+{}", m, e),
            _ => s,
        };
    }
    format!("{}", v)
}

/// `Math.round(v * 1000) / 1000` as a string.
pub fn js_num3(v: f64) -> String {
    js_num(js_round(v * 1000.0) / 1000.0)
}

/// JavaScript `Math.round` (halves toward +infinity).
pub fn js_round(v: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    let f = v.floor();
    if v - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// `Math.min` / `Math.max` / clamp with NaN propagation.
pub fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

pub fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

pub fn jclamp(v: f64, lo: f64, hi: f64) -> f64 {
    jmax(lo, jmin(hi, v))
}

#[derive(Debug, PartialEq, Eq)]
pub enum CborError {
    Truncated,
    TooDeep,
    Malformed(&'static str),
    Trailing,
}

impl CborError {
    pub fn message(&self) -> &'static str {
        match self {
            CborError::Truncated => "Preset body is truncated",
            CborError::TooDeep => "Preset body is nested too deeply",
            CborError::Malformed(m) => m,
            CborError::Trailing => "Preset body has trailing data",
        }
    }
}

fn cbor_err(e: minicbor::decode::Error) -> CborError {
    if e.is_end_of_input() {
        CborError::Truncated
    } else {
        CborError::Malformed("Preset body has an invalid item")
    }
}

/// Decodes one CBOR item filling the whole input. Long arrays of f32 become `F32s`.
pub fn decode_cbor(bytes: &[u8], max_depth: usize) -> Result<Value, CborError> {
    let mut d = Decoder::new(bytes);
    let v = item(&mut d, 0, max_depth)?;
    if d.position() != bytes.len() {
        return Err(CborError::Trailing);
    }
    Ok(v)
}

fn remaining(d: &Decoder) -> usize {
    d.input().len().saturating_sub(d.position())
}

fn at_break(d: &Decoder) -> Result<bool, CborError> {
    match d.datatype() {
        Ok(Type::Break) => Ok(true),
        Ok(_) => Ok(false),
        Err(e) => Err(cbor_err(e)),
    }
}

fn skip_break(d: &mut Decoder) {
    d.set_position(d.position() + 1);
}

fn half(h: u16) -> f64 {
    let e = ((h >> 10) & 31) as i32;
    let m = (h & 1023) as f64;
    let v = match e {
        0 => m * 5.960_464_477_539_063e-8,
        31 if m != 0.0 => f64::NAN,
        31 => f64::INFINITY,
        _ => (1.0 + m / 1024.0) * libm_pow2(e - 15),
    };
    if h & 0x8000 != 0 {
        -v
    } else {
        v
    }
}

fn libm_pow2(e: i32) -> f64 {
    f64::from_bits(((e + 1023) as u64) << 52)
}

fn item(d: &mut Decoder, depth: usize, max: usize) -> Result<Value, CborError> {
    if depth > max {
        return Err(CborError::TooDeep);
    }
    let ty = d.datatype().map_err(cbor_err)?;
    let v = match ty {
        Type::U8 | Type::U16 | Type::U32 | Type::U64 | Type::I8 | Type::I16 | Type::I32 | Type::I64 | Type::Int => {
            Value::Num(i128::from(d.int().map_err(cbor_err)?) as f64)
        }
        Type::Bytes | Type::BytesIndef => {
            let mut out = Vec::new();
            for part in d.bytes_iter().map_err(cbor_err)? {
                out.extend_from_slice(part.map_err(string_err)?);
            }
            Value::Bytes(out)
        }
        Type::String | Type::StringIndef => {
            let mut out = String::new();
            for part in d.str_iter().map_err(cbor_err)? {
                out.push_str(part.map_err(string_err)?);
            }
            Value::Str(out)
        }
        Type::Array | Type::ArrayIndef => array(d, depth, max)?,
        Type::Map | Type::MapIndef => map(d, depth, max)?,
        Type::Tag => {
            d.tag().map_err(cbor_err)?;
            item(d, depth + 1, max)?
        }
        Type::Bool => Value::Bool(d.bool().map_err(cbor_err)?),
        Type::Null => {
            d.null().map_err(cbor_err)?;
            Value::Null
        }
        Type::Undefined => {
            d.undefined().map_err(cbor_err)?;
            Value::Undef
        }
        Type::Simple => {
            d.simple().map_err(cbor_err)?;
            Value::Undef
        }
        Type::F16 => {
            let p = d.position();
            let b = d.input().get(p + 1..p + 3).ok_or(CborError::Truncated)?;
            let h = u16::from_be_bytes([b[0], b[1]]);
            d.set_position(p + 3);
            Value::Num(half(h))
        }
        Type::F32 => Value::Num(d.f32().map_err(cbor_err)? as f64),
        Type::F64 => Value::Num(d.f64().map_err(cbor_err)?),
        Type::Break | Type::Unknown(_) => return Err(CborError::Malformed("Preset body has an invalid item")),
    };
    Ok(v)
}

fn string_err(e: minicbor::decode::Error) -> CborError {
    if e.is_end_of_input() {
        CborError::Truncated
    } else {
        CborError::Malformed("Preset body has a malformed string")
    }
}

fn array(d: &mut Decoder, depth: usize, max: usize) -> Result<Value, CborError> {
    let Some(len) = d.array().map_err(cbor_err)? else {
        let mut arr = Vec::new();
        while !at_break(d)? {
            arr.push(item(d, depth + 1, max)?);
        }
        skip_break(d);
        return Ok(Value::Arr(arr));
    };
    if len > remaining(d) as u64 {
        return Err(CborError::Malformed("Preset body is truncated (array)"));
    }
    let len = len as usize;
    if len >= 256 && d.datatype().ok() == Some(Type::F32) {
        let mut fa = Vec::with_capacity(len);
        while fa.len() < len && d.datatype().map_err(cbor_err)? == Type::F32 {
            fa.push(d.f32().map_err(cbor_err)?);
        }
        if fa.len() == len {
            return Ok(Value::F32s(fa));
        }
        let mut arr: Vec<Value> = fa.into_iter().map(|x| Value::Num(x as f64)).collect();
        while arr.len() < len {
            arr.push(item(d, depth + 1, max)?);
        }
        return Ok(Value::Arr(arr));
    }
    let mut arr = Vec::with_capacity(len);
    for _ in 0..len {
        arr.push(item(d, depth + 1, max)?);
    }
    Ok(Value::Arr(arr))
}

fn key_string(v: Value) -> String {
    match v {
        Value::Str(s) => s,
        v => v.js_string(),
    }
}

fn map(d: &mut Decoder, depth: usize, max: usize) -> Result<Value, CborError> {
    let mut m = Map::new();
    match d.map().map_err(cbor_err)? {
        None => {
            while !at_break(d)? {
                let k = key_string(item(d, depth + 1, max)?);
                let v = item(d, depth + 1, max)?;
                m.insert(&k, v);
            }
            skip_break(d);
        }
        Some(len) => {
            if len > (remaining(d) / 2) as u64 {
                return Err(CborError::Malformed("Preset body is truncated (map)"));
            }
            for _ in 0..len {
                let k = key_string(item(d, depth + 1, max)?);
                let v = item(d, depth + 1, max)?;
                m.insert(&k, v);
            }
        }
    }
    Ok(Value::Map(m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn decodes_maps_arrays_and_scalars() {
        // {"a": [1, -2, 1.5f16, "x"], "b": null, 3: true}
        let b = [
            0xa3, 0x61, b'a', 0x84, 0x01, 0x21, 0xf9, 0x3e, 0x00, 0x61, b'x', 0x61, b'b', 0xf6, 0x03, 0xf5,
        ];
        let v = decode_cbor(&b, 48).unwrap();
        let m = v.as_map().unwrap();
        assert_eq!(
            m.get("a"),
            Some(&Value::Arr(vec![
                Value::Num(1.0),
                Value::Num(-2.0),
                Value::Num(1.5),
                Value::str_v("x")
            ]))
        );
        assert_eq!(m.get("b"), Some(&Value::Null));
        assert_eq!(m.get("3"), Some(&Value::Bool(true)));
    }

    #[test]
    fn long_float_arrays_become_f32s() {
        let mut b = vec![0x99, 0x01, 0x00];
        for i in 0..256 {
            b.push(0xfa);
            b.extend_from_slice(&(i as f32).to_be_bytes());
        }
        assert_eq!(
            decode_cbor(&b, 48).unwrap(),
            Value::F32s((0..256).map(|i| i as f32).collect())
        );
    }

    #[test]
    fn indefinite_items_and_tags() {
        // tag(1) {_ "k": [_ 1, 2] }, "s" in two chunks
        let b = [
            0xc1, 0xbf, 0x61, b'k', 0x9f, 0x01, 0x02, 0xff, 0x7f, 0x61, b'a', 0x61, b'b', 0xff, 0x00, 0xff,
        ];
        let v = decode_cbor(&b, 48).unwrap();
        let m = v.as_map().unwrap();
        assert_eq!(m.get("k"), Some(&Value::Arr(vec![Value::Num(1.0), Value::Num(2.0)])));
        assert_eq!(m.get("ab"), Some(&Value::Num(0.0)));
    }

    #[test]
    fn rejects_malformed_input() {
        assert_eq!(
            decode_cbor(&[0xa1, 0x61], 48),
            Err(CborError::Malformed("Preset body is truncated (map)"))
        );
        assert_eq!(decode_cbor(&[0x62, 0x61], 48), Err(CborError::Truncated));
        assert_eq!(decode_cbor(&[0x01, 0x02], 48), Err(CborError::Trailing));
        assert!(matches!(
            decode_cbor(&[0x9b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff], 48),
            Err(CborError::Malformed(_))
        ));
        assert!(decode_cbor(&[0xff], 48).is_err());
        assert!(decode_cbor(&[0x1c], 48).is_err());
        assert!(decode_cbor(&[0x62, 0xff, 0xfe], 48).is_err());
        let deep = [0x81u8; 60];
        assert_eq!(decode_cbor(&deep, 48), Err(CborError::TooDeep));
    }

    #[test]
    fn js_coercions() {
        assert_eq!(Value::str_v(" 12.5 ").num(), 12.5);
        assert!(Value::str_v("x").num().is_nan());
        assert_eq!(Value::Null.num(), 0.0);
        assert_eq!(js_num(0.25), "0.25");
        assert_eq!(js_num(-4.0), "-4");
        assert_eq!(js_num(1e-7), "1e-7");
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_num3(0.12345), "0.123");
        assert!(jclamp(f64::NAN, 0.0, 1.0).is_nan());
    }
}
