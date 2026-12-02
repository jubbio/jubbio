//! What the generated REST modules share: argument helpers, the upload types and the lenient serde
//! helpers that decode the backend's mixed number/string/null fields into the declared types.
use crate::app_api::react::RequestBody;
use reqwest::header::HeaderValue;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub fn to_json<T: Serialize + ?Sized>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// A destructured parameter (`{ a, b }: Props`): its fields are arguments by their own names.
pub fn flatten<T: Serialize>(args: &mut serde_json::Map<String, Value>, value: T) {
    if let Value::Object(fields) = to_json(&value) {
        args.extend(fields);
    }
}

pub fn raw_bytes(bytes: &[u8]) -> RequestBody {
    RequestBody::Raw {
        content_type: HeaderValue::from_static("application/octet-stream"),
        body: reqwest::blocking::Body::from(bytes.to_vec()),
    }
}

thread_local! {
    /// The files serialised into the arguments of the request being built (see `take_uploads`).
    static UPLOADS: std::cell::RefCell<Vec<Upload>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The files that `to_json` met since the last call, in order; `{"__upload": n}` in the arguments is the n-th.
pub fn take_uploads() -> Vec<Upload> {
    UPLOADS.with(|uploads| std::mem::take(&mut *uploads.borrow_mut()))
}

/// A file (`File`, `Blob`) to upload. In the arguments it is `{"__upload": n, "file_name": ...}`; the bytes
/// travel in the registry and become a part of the multipart body.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Upload {
    pub file_name: String,
    pub content_type: String,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

impl Serialize for Upload {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let index = UPLOADS.with(|uploads| {
            let mut uploads = uploads.borrow_mut();
            uploads.push(self.clone());
            uploads.len() - 1
        });
        serde_json::json!({
            "__upload": index, "file_name": self.file_name, "content_type": self.content_type,
            // React expressions read these File properties when creating upload sessions.
            "name": self.file_name, "type": self.content_type, "size": self.bytes.len(),
        })
        .serialize(serializer)
    }
}

impl Upload {
    pub fn new(file_name: impl Into<String>, content_type: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self {
            file_name: file_name.into(),
            content_type: content_type.into(),
            bytes,
        }
    }

    /// The file as the whole request body.
    pub fn body(&self) -> RequestBody {
        let content_type = HeaderValue::from_str(&self.content_type)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
        RequestBody::Raw {
            content_type,
            body: reqwest::blocking::Body::from(self.bytes.clone()),
        }
    }
}

/// A `FormData` body: text fields and files.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Multipart {
    #[serde(skip)]
    fields: Vec<(String, String)>,
    #[serde(skip)]
    files: Vec<(String, Upload)>,
}

impl Multipart {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.fields.push((name.into(), value.into()));
        self
    }

    pub fn file(mut self, name: impl Into<String>, file: Upload) -> Self {
        self.files.push((name.into(), file));
        self
    }

    pub fn optional_text<T: ToString>(self, name: impl Into<String>, value: Option<T>) -> Self {
        match value {
            Some(value) => self.text(name, value.to_string()),
            None => self,
        }
    }

    pub fn optional_file(self, name: impl Into<String>, value: Option<&Upload>) -> Self {
        match value {
            Some(value) => self.file(name, value.clone()),
            None => self,
        }
    }

    pub fn json<T: Serialize>(self, name: &str, value: &T) -> Result<Self, crate::api::ApiError> {
        serde_json::to_string(value)
            .map(|value| self.text(name, value))
            .map_err(|error| crate::api::ApiError::local(error.to_string()))
    }

    /// Encode a typed form DTO. Structured fields are JSON strings; Upload fields
    /// remain binary parts. Used by endpoints whose React code loops over its DTO.
    pub fn from_fields<T: Serialize>(fields: &T) -> Result<Self, crate::api::ApiError> {
        let encoded = serde_json::to_value(fields);
        let uploads = take_uploads();
        let encoded = encoded.map_err(|error| crate::api::ApiError::local(error.to_string()))?;
        let fields = encoded
            .as_object()
            .ok_or_else(|| crate::api::ApiError::local("expected form fields"))?;
        let mut form = Self::new();
        for (name, value) in fields {
            if value.is_null() {
                continue;
            }
            if let Some(index) = value.get("__upload").and_then(Value::as_u64) {
                let file = uploads
                    .get(index as usize)
                    .ok_or_else(|| crate::api::ApiError::local("missing form upload"))?;
                form = form.file(name, file.clone());
            } else {
                form = form.text(
                    name,
                    value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string()),
                );
            }
        }
        Ok(form)
    }

    /// The encoded body with its `multipart/form-data; boundary=...` content type.
    pub fn body(&self) -> RequestBody {
        let boundary = format!("----jubbio{:016x}", rand::random::<u64>());
        let mut bytes: Vec<u8> = Vec::new();
        for (name, value) in &self.fields {
            bytes.extend(
                format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                    .into_bytes(),
            );
        }
        for (name, file) in &self.files {
            bytes.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n", file.file_name, file.content_type).into_bytes());
            bytes.extend(&file.bytes);
            bytes.extend(b"\r\n");
        }
        bytes.extend(format!("--{boundary}--\r\n").into_bytes());
        let content_type = HeaderValue::from_str(&format!("multipart/form-data; boundary={boundary}"))
            .unwrap_or_else(|_| HeaderValue::from_static("multipart/form-data"));
        RequestBody::Raw {
            content_type,
            body: reqwest::blocking::Body::from(bytes),
        }
    }
}

/// Field decoders: the backend sends numbers as strings (ids), null for empty lists and so on.
pub mod lenient {
    use serde::{Deserialize, Deserializer};
    use serde_json::Value;

    fn int_of(value: &Value) -> Option<i64> {
        match value {
            Value::Number(number) => number.as_i64(),
            Value::String(text) => text.trim().parse::<i64>().ok(),
            _ => None,
        }
    }

    fn float_of(value: &Value) -> Option<f64> {
        match value {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => text.trim().parse::<f64>().ok().filter(|number| number.is_finite()),
            _ => None,
        }
    }

    fn bool_of(value: &Value) -> Option<bool> {
        match value {
            Value::Bool(flag) => Some(*flag),
            Value::Number(number) => number.as_f64().map(|float| float != 0.0),
            Value::String(text) => match text.as_str() {
                "true" | "1" | "yes" => Some(true),
                "false" | "0" | "no" | "" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    fn string_of(value: &Value) -> Option<String> {
        match value {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    }

    pub fn int<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        int_of(&Value::deserialize(d)?).ok_or_else(|| serde::de::Error::custom("expected an i64 or an integer string"))
    }
    pub fn float<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        float_of(&Value::deserialize(d)?)
            .ok_or_else(|| serde::de::Error::custom("expected a finite number or numeric string"))
    }
    pub fn bool<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        bool_of(&Value::deserialize(d)?).ok_or_else(|| serde::de::Error::custom("expected a boolean"))
    }
    pub fn string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        string_of(&Value::deserialize(d)?)
            .ok_or_else(|| serde::de::Error::custom("expected a string or numeric identity"))
    }
    /// Like [`string`], but a missing / null value is an empty string (a cursor of the last page is `null`).
    pub fn string_or_empty<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_null() {
            return Ok(String::new());
        }
        string_of(&value).ok_or_else(|| serde::de::Error::custom("expected a string, numeric identity or null"))
    }
    /// Like [`int`], but a missing / null value is zero.
    pub fn int_or_zero<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_null() {
            return Ok(0);
        }
        int_of(&value).ok_or_else(|| serde::de::Error::custom("expected an i64, integer string or null"))
    }
    pub fn opt_int<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_null() {
            return Ok(None);
        }
        int_of(&value)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("expected an i64, integer string or null"))
    }
    /// Any finite number, truncated to whole units: Tenor sends GIF `duration` in fractional
    /// seconds (`3.6`), which `int`/`opt_int` reject and thereby fail the whole response.
    fn number_of(value: &Value) -> Option<i64> {
        match value {
            Value::Number(number) => number.as_i64().or_else(|| {
                number.as_f64().filter(|n| n.is_finite() && n.abs() < 9.0e15).map(|n| n as i64)
            }),
            Value::String(text) => int_of(value).or_else(|| {
                text.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && n.abs() < 9.0e15)
                    .map(|n| n as i64)
            }),
            _ => None,
        }
    }
    pub fn number<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        number_of(&Value::deserialize(d)?)
            .ok_or_else(|| serde::de::Error::custom("expected a number or numeric string"))
    }
    pub fn opt_number<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_null() {
            return Ok(None);
        }
        number_of(&value)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("expected a number, numeric string or null"))
    }
    /// Like [`opt_int`], but a whole number written as a float (`86400.0`, how the gateway
    /// serialises durations) is accepted too.
    pub fn opt_whole<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_null() {
            return Ok(None);
        }
        if let Some(number) = value.as_f64().filter(|n| n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15) {
            return Ok(Some(number as i64));
        }
        int_of(&value)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("expected a whole number or null"))
    }
    pub fn opt_float<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_null() {
            return Ok(None);
        }
        float_of(&value)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("expected a finite number, numeric string or null"))
    }
    pub fn opt_bool<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_null() {
            return Ok(None);
        }
        bool_of(&value)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("expected a boolean or null"))
    }
    pub fn opt_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
        let value = Value::deserialize(d)?;
        if value.is_null() {
            return Ok(None);
        }
        string_of(&value)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("expected a string, numeric identity or null"))
    }
    /// null becomes the default (an empty list, an empty struct).
    pub fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
        Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
    }
}

/// What auth-service's `sendSuccess` answers when it has no data of its own: `{ success, message }`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ack {
    #[serde(deserialize_with = "lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "lenient::string")]
    pub message: String,
}

/// The app platform's answer wrapper: `{ success: true, data }` (the web client reads `response.data.data`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Data<T> {
    #[serde(deserialize_with = "lenient::bool")]
    pub success: bool,
    pub data: T,
}
