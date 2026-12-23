//! Small deterministic boundary for native and WebAssembly front ends.
//! No filesystem, random numbers, dates, network access or executable input.
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::fmt;
pub mod mechanism;
pub mod program;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn fingerprint(value: &Value) -> String {
    digest(value.to_string().as_bytes())
}
pub const LIMIT: usize = 32768;

// Reject duplicate field names *before* conversion to a JSON value. A float
// deserializer would otherwise admit approximate values or exponent notation.
struct Exact(Value);
impl<'de> Deserialize<'de> for Exact {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Exact;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(f, "integer JSON, unique keys")
            }
            fn visit_unit<E: de::Error>(self) -> Result<Exact, E> {
                Ok(Exact(Value::Null))
            }
            fn visit_i64<E: de::Error>(self, n: i64) -> Result<Exact, E> {
                Ok(Exact(n.into()))
            }
            fn visit_u64<E: de::Error>(self, n: u64) -> Result<Exact, E> {
                Ok(Exact(n.into()))
            }
            fn visit_bool<E: de::Error>(self, b: bool) -> Result<Exact, E> {
                Ok(Exact(b.into()))
            }
            fn visit_str<E: de::Error>(self, s: &str) -> Result<Exact, E> {
                Ok(Exact(s.into()))
            }
            fn visit_f64<E: de::Error>(self, n: f64) -> Result<Exact, E> {
                // -0 is returned as an f64 by serde_json. Fraction/exponent tokens
                // were already excluded lexically in decode().
                if n == 0.0 && n.is_sign_negative() {
                    Ok(Exact(0.into()))
                } else {
                    Err(E::custom("expected bounded integer"))
                }
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Exact, A::Error> {
                let mut items = vec![];
                while let Some(Exact(v)) = seq.next_element::<Exact>()? {
                    items.push(v)
                }
                Ok(Exact(Value::Array(items)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Exact, A::Error> {
                let mut fields = Map::new();
                while let Some(k) = m.next_key::<String>()? {
                    if k == "__proto__" || fields.contains_key(&k) {
                        return Err(de::Error::custom("duplicate or unsafe key"));
                    }
                    fields.insert(k, m.next_value::<Exact>()?.0);
                }
                Ok(Exact(Value::Object(fields)))
            }
        }
        d.deserialize_any(V)
    }
}
pub fn decode(raw: &[u8]) -> Result<Value, String> {
    if raw.is_empty() || raw.len() > LIMIT {
        return Err("expected 1..32768 bytes".into());
    }
    let (mut quoted, mut escaped, mut number, mut depth) = (false, false, false, 0u32);
    for &b in raw {
        if escaped {
            escaped = false;
            continue;
        }
        if quoted && b == b'\\' {
            escaped = true;
            continue;
        }
        if b == b'"' {
            quoted = !quoted;
            number = false;
            continue;
        }
        if quoted {
            continue;
        }
        if matches!(b, b'[' | b'{') {
            depth += 1;
            if depth > 48 {
                return Err("input nesting limit".into());
            }
        }
        if matches!(b, b']' | b'}') {
            depth = depth.saturating_sub(1)
        }
        if number && matches!(b, b'.' | b'e' | b'E') {
            return Err("integer tokens required".into());
        }
        number = b.is_ascii_digit() || b == b'-'
    }
    serde_json::from_slice::<Exact>(raw)
        .map(|x| x.0)
        .map_err(|e| e.to_string())
}
pub fn dispatch(op: u32, raw: &[u8]) -> Value {
    let result = decode(raw).and_then(|x| match op {
        1 => program::check(&x),
        2 => mechanism::check(&x),
        _ => Err("unsupported operation".into()),
    });
    match result {
        Ok(data) => json!({"ok":true,"data":data}),
        Err(msg) => json!({"ok":false,"error":msg}),
    }
}
