//! Compares a live response with the type the generated code decodes it into: fields the type does not
//! have, and fields whose JSON kind differs from the declared one. Used by the ignored live audit.
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// `data.0.name` -> `data[].name`
fn normalize(path: &str) -> String {
    path.split('.')
        .filter(|part| *part != "?")
        .map(|part| {
            if !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()) {
                "[]".to_owned()
            } else {
                part.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(".")
        .replace(".[]", "[]")
}

fn compare(original: &Value, typed: &Value, path: &str, out: &mut Vec<String>) {
    match (original, typed) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                if let Some(other) = b.get(key) {
                    compare(
                        value,
                        other,
                        &if path.is_empty() {
                            key.clone()
                        } else {
                            format!("{path}.{key}")
                        },
                        out,
                    );
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            for (x, y) in a.iter().zip(b.iter()) {
                compare(x, y, &format!("{path}[]"), out);
            }
        }
        (a, b) if kind(a) != kind(b) => {
            out.push(format!("{path}: backend sends {}, the type holds {}", kind(a), kind(b)))
        }
        _ => {}
    }
}

/// What differs between `original` and the decoded `T`.
pub fn check<T: DeserializeOwned + Serialize>(original: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut ignored = Vec::new();
    let typed: Result<T, _> = serde_ignored::deserialize(original.clone(), |path| ignored.push(path.to_string()));
    for path in ignored {
        out.push(format!("{}: not in the type", normalize(&path)));
    }
    match typed {
        Ok(typed) => {
            if let Ok(back) = serde_json::to_value(&typed) {
                compare(original, &back, "", &mut out);
            }
        }
        Err(error) => out.push(format!("decode error: {error}")),
    }
    out.sort();
    out.dedup();
    out
}

/// The structure of a response without its values: objects keep their keys, arrays one merged element,
/// scalars become "string", "integer", "float", "bool" or "null"; a trailing "?" marks a field that was
/// null somewhere, "mixed" a field of changing kinds.
pub fn shape(value: &Value) -> Value {
    match value {
        Value::Null => Value::String("null".into()),
        Value::Bool(_) => Value::String("bool".into()),
        Value::Number(number) => Value::String(
            if number.is_f64() && number.as_f64().is_some_and(|float| float.fract() != 0.0) {
                "float"
            } else {
                "integer"
            }
            .into(),
        ),
        Value::String(_) => Value::String("string".into()),
        Value::Array(items) => {
            let merged = items.iter().take(30).map(shape).reduce(merge);
            Value::Array(merged.into_iter().collect())
        }
        Value::Object(fields) => Value::Object(fields.iter().map(|(key, value)| (key.clone(), shape(value))).collect()),
    }
}

/// The shape that fits both.
pub fn merge(left: Value, right: Value) -> Value {
    match (left, right) {
        (Value::Object(mut a), Value::Object(b)) => {
            for (key, value) in b {
                let merged = match a.remove(&key) {
                    Some(existing) => merge(existing, value),
                    None => value,
                };
                a.insert(key, merged);
            }
            Value::Object(a)
        }
        (Value::Array(a), Value::Array(b)) => Value::Array(a.into_iter().chain(b).reduce(merge).into_iter().collect()),
        (Value::String(a), Value::String(b)) => {
            let (base_a, base_b) = (a.trim_end_matches('?'), b.trim_end_matches('?'));
            let nullable = a.ends_with('?') || b.ends_with('?') || a == "null" || b == "null";
            let base = if base_a == "null" {
                base_b
            } else if base_b == "null" {
                base_a
            } else if base_a == base_b {
                base_a
            } else if (base_a == "integer" && base_b == "float") || (base_a == "float" && base_b == "integer") {
                "float"
            } else {
                "mixed"
            };
            Value::String(if nullable && base != "null" {
                format!("{base}?")
            } else {
                base.to_owned()
            })
        }
        (Value::Object(a), Value::String(s)) | (Value::String(s), Value::Object(a)) if s == "null" => Value::Object(a),
        (Value::Array(a), Value::String(s)) | (Value::String(s), Value::Array(a)) if s == "null" => Value::Array(a),
        (a, _) => a,
    }
}

#[cfg(test)]
mod live;
pub mod registry;
