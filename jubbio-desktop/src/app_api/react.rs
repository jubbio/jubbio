//! Callable HTTP contracts of the web client's API modules.
use super::{http_error, ApiError, AppApi};
use reqwest::blocking::{Body, Client};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT_LANGUAGE, AUTHORIZATION, CONTENT_TYPE, COOKIE};
use reqwest::{Method, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

#[derive(Debug, Deserialize)]
pub struct ReactContract {
    pub requests: Vec<Endpoint>,
    #[serde(default)]
    pub definitions: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub operations: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct Endpoint {
    pub id: String,
    pub file: String,
    pub line: u32,
    pub client: ClientKind,
    pub method: Option<String>,
    pub method_expression: Option<String>,
    pub allowed_methods: Option<Vec<String>>,
    pub default_method: Option<String>,
    pub routes: Vec<Vec<RoutePart>>,
    pub url: String,
    pub parameters: Option<Vec<String>>,
    pub query: Option<String>,
    pub body: Option<String>,
    pub config: Option<String>,
    pub response_type: Option<String>,
    pub returns: Option<String>,
    pub helper: Option<String>,
    #[serde(default)]
    pub request_source: String,
    timeout_ms: Option<u64>,
    static_headers: Option<HashMap<String, String>>,
    headers_template: Option<ValueTemplate>,
    query_template: Option<ValueTemplate>,
    body_template: Option<ValueTemplate>,
}

fn present_json<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    Gateway,
    GatewayFetch,
    Instance,
    FederatedInvite,
    GatewayOrInstance,
    ScopedApp,
    SignedUpload,
    InstanceHealth,
    PublicHttp,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum RoutePart {
    Text(String),
    Binding {
        field: String,
        #[serde(default)]
        encode: bool,
    },
}

#[derive(Clone, Copy, Default)]
pub enum Target<'a> {
    #[default]
    Gateway,
    Instance(&'a str),
    ScopedApp {
        base: &'a str,
        ticket: &'a str,
    },
    External,
}

pub enum RequestBody {
    Json(Value),
    /// Use for multipart, binary, URL-encoded or other source-defined payloads.
    Raw {
        content_type: HeaderValue,
        body: Body,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ValueTemplate {
    Literal {
        value: Value,
    },
    Stringify {
        value: Box<ValueTemplate>,
    },
    Binding {
        field: String,
        #[serde(default)]
        optional: bool,
        #[serde(default, deserialize_with = "present_json")]
        fallback: Option<Value>,
    },
    Object {
        entries: Vec<TemplateEntry>,
    },
}

#[derive(Debug, Deserialize)]
struct TemplateEntry {
    key: Option<String>,
    value: ValueTemplate,
}

impl ValueTemplate {
    /// The source text of every binding in the template.
    fn fields(&self, out: &mut Vec<String>) {
        match self {
            Self::Literal { .. } => {}
            Self::Stringify { value } => value.fields(out),
            Self::Binding { field, .. } => out.push(field.clone()),
            Self::Object { entries } => entries.iter().for_each(|entry| entry.value.fields(out)),
        }
    }

    fn evaluate(&self, values: &[(&str, Option<Value>)]) -> Result<Option<Value>, ApiError> {
        match self {
            Self::Literal { value } => Ok(Some(value.clone())),
            Self::Stringify { value } => Ok(value.evaluate(values)?.map(|value| Value::String(value.to_string()))),
            Self::Binding {
                field,
                optional,
                fallback,
            } => {
                if let Some((_, value)) = values.iter().find(|(key, _)| *key == field) {
                    return Ok(value.clone());
                }
                if *optional || fallback.is_some() {
                    return Ok(fallback.clone());
                }
                Err(ApiError::local(crate::i18n::format(
                    "auth.unexpectedError",
                    &[("field", &(field).to_string())],
                )))
            }
            Self::Object { entries } => {
                let mut object = serde_json::Map::new();
                for entry in entries {
                    let value = entry.value.evaluate(values)?;
                    match (&entry.key, value) {
                        (Some(key), Some(value)) => {
                            object.insert(key.clone(), value);
                        }
                        (Some(key), None) => {
                            object.remove(key);
                        }
                        (None, Some(Value::Object(fields))) => object.extend(fields),
                        (None, None | Some(Value::Null)) => {}
                        (None, _) => return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError"))),
                    }
                }
                Ok(Some(Value::Object(object)))
            }
        }
    }
}

#[derive(Default)]
pub struct Request<'a> {
    pub target: Target<'a>,
    pub route: usize,
    pub bindings: &'a [(&'a str, &'a str)],
    /// Evaluated values for source expressions that appear in the body or query.
    /// None represents JavaScript undefined, distinct from JSON null.
    pub values: &'a [(&'a str, Option<Value>)],
    pub method: Option<Method>,
    pub query: Option<&'a [(&'a str, &'a str)]>,
    pub body: Option<RequestBody>,
    pub headers: HeaderMap,
    pub timeout: Option<Duration>,
    pub feedback: Option<crate::api_feedback::Options>,
}

pub struct Response {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Response {
    /// Checks HTTP success and returns the raw body (downloads).
    pub fn bytes(self) -> Result<Vec<u8>, ApiError> {
        if self.status.is_success() {
            Ok(self.body)
        } else {
            Err(http_error(self.status.as_u16(), &String::from_utf8_lossy(&self.body)))
        }
    }

    /// Checks HTTP success and decodes the complete JSON response as returned by the server.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        if !self.status.is_success() {
            return Err(http_error(self.status.as_u16(), &String::from_utf8_lossy(&self.body)));
        }
        let body = if self.body.is_empty() {
            b"null".as_slice()
        } else {
            &self.body
        };
        serde_json::from_slice(body).map_err(|error| {
            // the shown text is generic: keep the cause where a developer can read it
            eprintln!("[api] response decode failed: {error}");
            ApiError::local(crate::i18n::format(
                "auth.unexpectedError",
                &[("error", &(error).to_string())],
            ))
        })
    }
}

pub fn contract() -> Result<&'static ReactContract, ApiError> {
    static CONTRACT: OnceLock<Result<ReactContract, serde_json::Error>> = OnceLock::new();
    CONTRACT
        .get_or_init(|| serde_json::from_str(include_str!("react_contract.json")))
        .as_ref()
        .map_err(|error| {
            ApiError::local(crate::i18n::format(
                "auth.unexpectedError",
                &[("error", &(error).to_string())],
            ))
        })
}

impl ReactContract {
    pub fn endpoint(&self, id: &str) -> Option<&Endpoint> {
        if id.contains('#') {
            return self.requests.iter().find(|row| row.id == id);
        }
        let mut matching = self
            .requests
            .iter()
            .filter(|row| row.id.rsplit_once('#').is_some_and(|(name, _)| name == id));
        let found = matching.next()?;
        matching.next().is_none().then_some(found)
    }
}

impl Endpoint {
    fn default_timeout(&self) -> Option<Duration> {
        // These multipart routes send the file bytes together with the message.
        // Give them the signed upload budget without extending text-only sends.
        self.timeout_ms.map(Duration::from_millis).or_else(|| match self.client {
            ClientKind::SignedUpload => Some(Duration::from_secs(600)),
            ClientKind::InstanceHealth => Some(Duration::from_secs(5)),
            _ if matches!(self.id.as_str(), "message.sendChannelMessage#2" | "dm.sendDMToChannel#2") => {
                Some(Duration::from_secs(600))
            }
            _ => None,
        })
    }

    pub fn path(&self, variant: usize, bindings: &[(&str, &str)]) -> Result<String, ApiError> {
        let parts = self.routes.get(variant).ok_or_else(|| {
            ApiError::local(crate::i18n::format(
                "auth.unexpectedError",
                &[("value", &(self.id).to_string())],
            ))
        })?;
        let mut path = String::new();
        for part in parts {
            match part {
                RoutePart::Text(text) => path.push_str(text),
                RoutePart::Binding { field, encode } => {
                    let value = bindings
                        .iter()
                        .find(|(key, _)| *key == field)
                        .map(|(_, value)| *value)
                        .ok_or_else(|| {
                            ApiError::local(crate::i18n::format(
                                "auth.unexpectedError",
                                &[("field", &(field).to_string())],
                            ))
                        })?;
                    if *encode {
                        encode_component(&mut path, value);
                    } else {
                        path.push_str(value);
                    }
                }
            }
        }
        Ok(path)
    }

    fn http_method(&self, selected: Option<Method>) -> Result<Method, ApiError> {
        let fixed = self.method.as_deref().map(parse_method).transpose()?;
        if let Some(fixed) = fixed {
            if selected.is_some_and(|method| method != fixed) {
                return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
            }
            return Ok(fixed);
        }
        let method = selected
            .or(self.default_method.as_deref().map(parse_method).transpose()?)
            .ok_or_else(|| ApiError::local(crate::i18n::tr("auth.unexpectedError")))?;
        if self
            .allowed_methods
            .as_ref()
            .is_some_and(|allowed| !allowed.iter().any(|value| value == method.as_str()))
        {
            return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
        }
        Ok(method)
    }
}

impl AppApi {
    pub fn execute_react(&self, id: &str, request: Request<'_>) -> Result<Response, ApiError> {
        let endpoint = contract()?.endpoint(id).ok_or_else(|| {
            ApiError::local(crate::i18n::format(
                "auth.unexpectedError",
                &[("id", &(id).to_string())],
            ))
        })?;
        self.execute_react_endpoint(endpoint, request)
    }

    pub fn execute_react_endpoint(&self, endpoint: &Endpoint, request: Request<'_>) -> Result<Response, ApiError> {
        use ClientKind::*;
        let feedback = if matches!(endpoint.client, Gateway | GatewayFetch | GatewayOrInstance) && matches!(request.target, Target::Gateway)
            && !matches!(endpoint.response_type.as_deref(), Some("blob" | "arraybuffer" | "stream")) {
            request.feedback.unwrap_or_else(|| endpoint.feedback_options(None))
        } else { crate::api_feedback::Options { skip_toast: true, skip_rate_limit: true } };
        let path = endpoint.path(request.route, request.bindings)?;
        let method = endpoint.http_method(request.method)?;
        let url = match (endpoint.client, request.target) {
            (Gateway | GatewayFetch | GatewayOrInstance, Target::Gateway) => join_base(&self.base, &path)?,
            (Instance | FederatedInvite | GatewayOrInstance, Target::Instance(base)) => join_base(base, &path)?,
            (ScopedApp, Target::ScopedApp { base, .. }) => join_base(base, &path)?,
            (InstanceHealth | PublicHttp, Target::External) => http_url(&path)?,
            (SignedUpload, Target::External) => signed_upload_url(&path)?,
            _ => return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError"))),
        };
        let mut headers = HeaderMap::new();
        if let Some(defaults) = &endpoint.static_headers {
            for (name, value) in defaults {
                set_header(&mut headers, name, value)?;
            }
        } else if request.headers.is_empty() && endpoint.client != ScopedApp {
            if let Some(template) = &endpoint.headers_template {
                if let Some(Value::Object(values)) = template.evaluate(request.values)? {
                    for (name, value) in values {
                        match value {
                            Value::Null | Value::Bool(false) => {}
                            Value::String(text) => set_header(&mut headers, &name, &text)?,
                            value => set_header(&mut headers, &name, &value.to_string())?,
                        }
                    }
                }
            }
        }
        headers.extend(request.headers);
        let managed = matches!(endpoint.client, Gateway | Instance | GatewayOrInstance);
        let external = matches!(endpoint.client, SignedUpload | InstanceHealth | PublicHttp);
        let gateway_auth = matches!(request.target, Target::Gateway) && is_public_auth(url.path());
        let session_auth = self.session.is_some()
            && matches!(request.target, Target::Gateway)
            && !gateway_auth
            && (managed || endpoint.client == GatewayFetch)
            && !headers.contains_key(AUTHORIZATION);
        if managed {
            // The React Axios interceptors use CLIENT_TYPE, whose desktop value is "desktop".
            headers
                .entry("x-client-type")
                .or_insert(HeaderValue::from_static("desktop"));
            headers
                .entry(ACCEPT_LANGUAGE)
                .or_insert(HeaderValue::from_static(crate::i18n::language()));
            if matches!(request.target, Target::Gateway)
                && needs_installation_id(url.path())
                && !headers.contains_key("x-installation-id")
            {
                if let Some(id) = crate::store::installation_id().and_then(|id| HeaderValue::from_str(id).ok()) {
                    headers.insert("x-installation-id", id);
                }
            }
        }
        if (managed || matches!(endpoint.client, FederatedInvite | GatewayFetch)) && !session_auth {
            if !gateway_auth && !headers.contains_key(AUTHORIZATION) {
                let token = match &self.session {
                    Some((c, generation)) => crate::session_refresh::access(c, *generation)?.token,
                    None => self.token.clone(),
                };
                if !token.is_empty() {
                    headers.insert(AUTHORIZATION, bearer(&token)?);
                }
            }
        }
        if external || endpoint.client == ScopedApp {
            headers.remove(AUTHORIZATION);
            headers.remove(COOKIE);
            headers.remove("x-installation-id");
        }
        if let Target::ScopedApp { ticket, .. } = request.target {
            headers.insert(AUTHORIZATION, bearer(ticket)?);
            headers
                .entry(CONTENT_TYPE)
                .or_insert(HeaderValue::from_static("application/json"));
        }
        if endpoint.client == SignedUpload {
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
        } else if let Some(RequestBody::Raw { content_type, .. }) = &request.body {
            headers.insert(CONTENT_TYPE, content_type.clone());
        }

        let client = if managed || matches!(endpoint.client, GatewayFetch | FederatedInvite) {
            &self.client
        } else {
            direct_client()?
        };
        let moderation_query = endpoint.helper.as_deref() == Some("moderationRequest") && method == Method::GET;
        let mut builder = client.request(method.clone(), url).headers(headers);
        let query_template = if moderation_query {
            &endpoint.body_template
        } else {
            &endpoint.query_template
        };
        if let Some(query) = request.query {
            builder = builder.query(query);
        } else if let Some(template) = query_template {
            if let Some(value) = template.evaluate(request.values)? {
                builder = builder.query(&query_pairs(value)?);
            }
        }
        let timeout = request.timeout.or_else(|| endpoint.default_timeout());
        if let Some(timeout) = timeout {
            builder = builder.timeout(timeout);
        }
        if !moderation_query && !(endpoint.client == ScopedApp && method == Method::GET) {
            builder = match request.body {
                Some(RequestBody::Json(value)) => builder.json(&value),
                Some(RequestBody::Raw { body, .. }) => builder.body(body),
                None => {
                    let value = endpoint
                        .body_template
                        .as_ref()
                        .map(|body| body.evaluate(request.values))
                        .transpose()?
                        .flatten();
                    match value {
                        Some(Value::String(text)) => builder.body(text),
                        Some(value) if !value.is_null() => builder.json(&value),
                        _ => builder,
                    }
                }
            };
        }
        self.send(builder, session_auth, feedback)
    }
}

impl Endpoint {
    fn feedback_options(&self, args: Option<&Value>) -> crate::api_feedback::Options {
        let config: String = self.config.as_deref().unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect();
        crate::api_feedback::Options {
            skip_toast: config.contains("_skipToast:true") && (!config.contains("options?.silent") || args.and_then(|args| args.pointer("/options/silent")).and_then(Value::as_bool) == Some(true)),
            skip_rate_limit: config.contains("_skip429Handler:true"),
        }
    }
    fn argument_method(&self, args: &Value) -> Result<Option<Method>, ApiError> {
        let Some(expression) = self.method_expression.as_deref() else {
            return Ok(None);
        };
        super::expr::eval(expression, args)
            .map_err(|error| ApiError::local(format!("{}: {expression}: {error}", self.id)))?
            .map(|value| parse_method(&plain_text(&value)))
            .transpose()
    }

    /// Every source expression of the request: route bindings, query, body and header templates.
    pub fn expressions(&self) -> Vec<String> {
        let mut fields = Vec::new();
        for route in &self.routes {
            for part in route {
                if let RoutePart::Binding { field, .. } = part {
                    fields.push(field.clone());
                }
            }
        }
        for template in [&self.query_template, &self.body_template, &self.headers_template]
            .into_iter()
            .flatten()
        {
            template.fields(&mut fields);
        }
        fields.sort();
        fields.dedup();
        fields
    }
}

fn plain_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

impl AppApi {
    /// Runs a request of the contract with the arguments of the web function it came from: `args` is an
    /// object holding them by parameter name. Route variants, bindings, query, body and headers are
    /// evaluated from the contract source expressions (`expr.rs`).
    pub fn execute_args(&self, id: &str, args: &Value, target: Target<'_>) -> Result<Response, ApiError> {
        self.execute_args_body(id, args, target, None)
    }

    /// Like `execute_args`, with a body that is not JSON (an upload, a form).
    pub fn execute_args_body(
        &self,
        id: &str,
        args: &Value,
        target: Target<'_>,
        body: Option<RequestBody>,
    ) -> Result<Response, ApiError> {
        let endpoint = contract()?
            .endpoint(id)
            .ok_or_else(|| ApiError::local(format!("unknown request {id}")))?;
        let failed = |field: &str, error: String| ApiError::local(format!("{id}: {field}: {error}"));
        // The statements the web function runs before the request (variables it builds from its arguments).
        let mut scope = args.clone();
        crate::rest::defaults::apply(&endpoint.id, &mut scope);
        // Always drain files, even if building the request fails in a prelude.
        let uploads = crate::rest::take_uploads();
        if let Some(prelude) = crate::rest::prelude(&endpoint.id) {
            super::expr::run(prelude, &mut scope).map_err(|error| failed("prelude", error))?;
        }
        // a form the prelude built (`new FormData()` + append) is the request body
        let body = match body {
            Some(body) => Some(body),
            None => scope
                .as_object()
                .and_then(|fields| {
                    fields
                        .values()
                        .find_map(|value| value.get("__form").and_then(Value::as_array))
                })
                .map(|pairs| {
                    let mut form = crate::rest::Multipart::new();
                    for pair in pairs {
                        let (Some(name), Some(value)) = (pair.get(0).and_then(Value::as_str), pair.get(1)) else {
                            continue;
                        };
                        match value
                            .get("__upload")
                            .and_then(Value::as_u64)
                            .and_then(|index| uploads.get(index as usize))
                        {
                            Some(file) => form = form.file(name, file.clone()),
                            None => form = form.text(name, value.as_str().unwrap_or_default()),
                        }
                    }
                    form.body()
                }),
        };
        let args = &scope;
        let mut evaluated: Vec<(String, Option<Value>)> = Vec::new();
        for field in endpoint.expressions() {
            let value = super::expr::eval(&field, args).map_err(|error| failed(&field, error))?;
            evaluated.push((field, value));
        }
        let lookup = |field: &str| {
            evaluated
                .iter()
                .find(|(key, _)| key == field)
                .and_then(|(_, value)| value.clone())
        };
        // the first route variant whose bindings are all present
        let route = endpoint
            .routes
            .iter()
            .position(|parts| {
                parts.iter().all(|part| match part {
                    RoutePart::Binding { field, .. } => !matches!(lookup(field), None | Some(Value::Null)),
                    RoutePart::Text(_) => true,
                })
            })
            .unwrap_or(endpoint.routes.len().saturating_sub(1));
        let mut bound: Vec<(String, String)> = Vec::new();
        for part in endpoint.routes.get(route).into_iter().flatten() {
            if let RoutePart::Binding { field, .. } = part {
                let value = lookup(field).ok_or_else(|| failed(field, "missing route value".into()))?;
                // `?${new URLSearchParams({ ... })}`: the interpreter keeps the parameters as an object.
                let text = if value.is_object() {
                    Url::parse_with_params("http://query.invalid", query_pairs(value)?)
                        .ok()
                        .and_then(|url| url.query().map(str::to_owned))
                        .unwrap_or_default()
                } else {
                    plain_text(&value)
                };
                bound.push((field.clone(), text));
            }
        }
        let bindings: Vec<(&str, &str)> = bound
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        let values: Vec<(&str, Option<Value>)> = evaluated
            .iter()
            .map(|(key, value)| (key.as_str(), value.clone()))
            .collect();
        self.execute_react_endpoint(
            endpoint,
            Request {
                target,
                route,
                bindings: &bindings,
                values: &values,
                body,
                method: endpoint.argument_method(args)?,
                feedback: Some(endpoint.feedback_options(Some(args))),
                ..Default::default()
            },
        )
    }
}

fn query_pairs(value: Value) -> Result<Vec<(String, String)>, ApiError> {
    fn append(pairs: &mut Vec<(String, String)>, key: String, value: Value, root: bool) {
        match value {
            Value::Object(fields) => {
                for (field, value) in fields {
                    append(pairs, format!("{key}[{field}]"), value, false);
                }
            }
            Value::Array(items) => {
                let flat = root && items.iter().all(|item| !item.is_object() && !item.is_array());
                for (index, value) in items.into_iter().enumerate() {
                    let key = if flat {
                        format!("{}[]", key.trim_end_matches("[]"))
                    } else {
                        format!("{key}[{index}]")
                    };
                    append(pairs, key, value, false);
                }
            }
            Value::Null => {}
            Value::String(text) => pairs.push((key, text)),
            value => pairs.push((key, value.to_string())),
        }
    }
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Object(fields) => {
            let mut pairs = Vec::new();
            for (key, value) in fields {
                append(&mut pairs, key, value, true);
            }
            Ok(pairs)
        }
        _ => Err(ApiError::local(crate::i18n::tr("auth.unexpectedError"))),
    }
}

fn parse_method(method: &str) -> Result<Method, ApiError> {
    Method::from_bytes(method.to_ascii_uppercase().as_bytes())
        .map_err(|_| ApiError::local(crate::i18n::tr("auth.unexpectedError")))
}

fn set_header(headers: &mut HeaderMap, name: &str, value: &str) -> Result<(), ApiError> {
    let name = HeaderName::try_from(name).map_err(|_| ApiError::local(crate::i18n::tr("auth.unexpectedError")))?;
    let mut value =
        HeaderValue::from_str(value).map_err(|_| ApiError::local(crate::i18n::tr("auth.unexpectedError")))?;
    if name == AUTHORIZATION || name == COOKIE {
        value.set_sensitive(true);
    }
    headers.insert(name, value);
    Ok(())
}

fn bearer(token: &str) -> Result<HeaderValue, ApiError> {
    let mut value = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| ApiError::local(crate::i18n::tr("auth.unexpectedError")))?;
    value.set_sensitive(true);
    Ok(value)
}

fn direct_client() -> Result<&'static Client, ApiError> {
    static CLIENT: OnceLock<Result<Client, reqwest::Error>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .user_agent(crate::api::user_agent())
                .timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::none())
                .build()
        })
        .as_ref()
        .map_err(|_| ApiError::local(crate::i18n::tr("auth.unexpectedError")))
}

fn http_url(value: &str) -> Result<Url, ApiError> {
    let url = Url::parse(value).map_err(|_| ApiError::local(crate::i18n::tr("auth.unexpectedError")))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
    }
    Ok(url)
}

fn join_base(base: &str, path: &str) -> Result<Url, ApiError> {
    if !path.starts_with('/') || path.starts_with("//") || path.contains('\\') {
        return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
    }
    let base = http_url(base)?;
    if base.query().is_some() {
        return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
    }
    let full = http_url(&format!("{}{path}", base.as_str().trim_end_matches('/')))?;
    if full.origin() != base.origin() {
        return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
    }
    Ok(full)
}

fn signed_upload_url(value: &str) -> Result<Url, ApiError> {
    let url = http_url(value)?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url
            .host_str()
            .is_some_and(|host| host.ends_with("-s3.storage.bunnycdn.com"))
    {
        return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
    }
    Ok(url)
}

fn is_public_auth(path: &str) -> bool {
    [
        "/auth/login",
        "/auth/register",
        "/auth/verify/otp",
        "/auth/2fa/verify-login",
        "/auth/forgot-password",
        "/auth/reset-password",
        "/auth/refresh",
    ]
    .iter()
    .any(|fragment| path.contains(fragment))
        || (path.contains("/auth/google") && !path.contains("/auth/google/link"))
}

fn needs_installation_id(path: &str) -> bool {
    path.starts_with("/api/v1/auth/")
}

fn encode_component(output: &mut String, value: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            output.push(char::from(byte));
        } else {
            output.push('%');
            output.push(char::from(HEX[(byte >> 4) as usize]));
            output.push(char::from(HEX[(byte & 15) as usize]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn multipart_messages_use_the_upload_timeout_only_for_inline_files() {
        let contract = contract().unwrap();
        for send in ["message.sendChannelMessage", "dm.sendDMToChannel"] {
            let timeout = |variant| contract.endpoint(&format!("{send}#{variant}")).unwrap().default_timeout();
            assert_eq!(timeout(2), Some(Duration::from_secs(600)));
            assert_eq!(timeout(1), None);
            assert_eq!(timeout(3), None);
        }
    }

    #[test]
    fn slow_inline_attachments_outlive_the_general_client_deadline() {
        use crate::rest::{dm, message, Upload};
        // Scale the 20 s client deadline down so a slow receiver can be
        // exercised on loopback without adding a long sleep to every CI run.
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let client = Client::builder().timeout(Duration::from_millis(100)).build().unwrap();
        let api = AppApi::with_client(client, base, "test".into())
            .with_upload_progress(std::sync::Arc::new(|_| {}));
        let server = std::thread::spawn(move || {
            for path in ["/api/v1/messages/dm/20", "/api/v1/guilds/10/channels/20/messages"] {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&mut socket);
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    assert_ne!(reader.read_line(&mut head).unwrap(), 0);
                }
                assert!(head.starts_with(&format!("POST {path} ")));
                let headers = head.to_ascii_lowercase();
                assert!(headers.contains("multipart/form-data"));
                let size: usize = headers.lines().find_map(|v| v.strip_prefix("content-length: ")).unwrap().parse().unwrap();
                let mut body = vec![0; size];
                assert!(size > 65536);
                for chunk in body.chunks_mut(16384) {
                    std::thread::sleep(Duration::from_millis(40));
                    reader.read_exact(chunk).unwrap();
                }
                write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 12\r\nConnection: close\r\n\r\n{{\"id\":\"123\"}}").unwrap();
            }
        });
        let files = || Some(vec![Upload::new("slow.bin", "application/octet-stream", vec![1; 65536])]);
        let direct = dm::SendDMToChannelPayload { files: files(), ..Default::default() };
        assert_eq!(dm::send_dm_to_channel(&api, "20", &direct).unwrap().id, "123");
        let channel = message::SendMessagePayload { files: files(), ..Default::default() };
        assert_eq!(message::send_channel_message(&api, "10", "20", &channel).unwrap().id, "123");
        server.join().unwrap();
    }

    #[test]
    fn dynamic_http_method_uses_the_argument_and_enforces_allowed_verbs() {
        let endpoint = contract().unwrap().endpoint("moderation.moderationRequest#1").unwrap();
        for (argument, expected) in [("get", Method::GET), ("post", Method::POST), ("patch", Method::PATCH)] {
            let method = endpoint.argument_method(&json!({"method": argument})).unwrap();
            assert_eq!(endpoint.http_method(method).unwrap(), expected);
        }
        let method = endpoint.argument_method(&json!({"method": "delete"})).unwrap();
        assert!(endpoint.http_method(method).is_err());
    }

    #[test]
    fn generated_contract_keeps_distinct_routes_and_client_boundaries() {
        let contract = contract().unwrap();
        let ids: HashSet<_> = contract.requests.iter().map(|endpoint| &endpoint.id).collect();
        assert_eq!(ids.len(), contract.requests.len());
        assert!(contract.requests.iter().all(|endpoint| !endpoint.routes.is_empty()));
        let checkout = contract.endpoint("payments.getCheckoutResult").unwrap();
        assert_eq!(
            checkout.path(0, &[("receipt", "x/y? ö%")]).unwrap(),
            "/api/v1/auth/subscriptions/checkout-result/x%2Fy%3F%20%C3%B6%25"
        );
        let stream = contract.endpoint("streamPreview.streamPreviewAPI.get").unwrap();
        assert_eq!(
            stream
                .path(0, &[("guildId", "1"), ("channelId", "2"), ("userId", "3")])
                .unwrap(),
            "/api/v1/voice/rooms/1/2/stream-preview/3"
        );
        assert_eq!(
            contract.endpoint("invites.getInviteByCode#1").unwrap().client,
            ClientKind::FederatedInvite
        );
        assert_eq!(
            contract
                .endpoint("apps.scopedAppRequest")
                .unwrap()
                .http_method(None)
                .unwrap(),
            Method::POST
        );
        assert!(contract
            .endpoint("moderation.moderationRequest")
            .unwrap()
            .http_method(Some(Method::DELETE))
            .is_err());
        assert!(signed_upload_url("https://fake-s3.storage.bunnycdn.com.evil.test/file").is_err());
        assert!(join_base("https://gateway.example", "//other.example").is_err());
    }

    #[test]
    fn generated_request_preserves_json_keys_and_omits_optional_fields() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line, "POST /api/v1/moderation/reports HTTP/1.1\r\n");
            let mut headers = String::new();
            loop {
                line.clear();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                headers.push_str(&line.to_ascii_lowercase());
            }
            assert!(headers.contains("authorization: bearer test-token"));
            assert!(headers.contains("x-client-type: desktop\r\n"));
            let size = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .unwrap()
                .parse()
                .unwrap();
            let mut body = vec![0; size];
            reader.read_exact(&mut body).unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({
                    "target_type": "message", "target_id": "9007199254740993", "reason": "spam",
                })
            );
            drop(reader);
            let body = r#"{"success":true,"data":{"id":"42"}}"#;
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let api = AppApi::with_base(base, "test-token").unwrap();
        let response =
            crate::rest::moderation::submit_moderation_report(&api, "message", "9007199254740993", "spam", None)
                .unwrap();
        assert_eq!(response.id, "42");
        server.join().unwrap();
    }
}
