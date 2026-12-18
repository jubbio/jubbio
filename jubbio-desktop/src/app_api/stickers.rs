use super::{ApiError, AppApi};
use crate::rest::Multipart;
use reqwest::Method;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Sticker {
    pub id: String,
    #[serde(skip_serializing)]
    pub source_id: String,
    #[serde(skip_serializing)]
    pub allow_pack_copy: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pack_link: String,
    pub creator_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_guild_id: Option<String>,
    pub guild_id: Option<String>,
    pub guild_name: String,
    pub name: String,
    pub emoji: String,
    pub description: String,
    pub image_url: String,
    #[serde(skip_serializing)]
    pub preview_url: String,
    #[serde(skip)]
    pub search_query: String,
    pub sound_url: Option<String>,
    pub standard: bool,
    #[serde(skip_serializing)]
    pub nexus_only: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pack_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pack_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack_version: Option<u32>,
    pub animated: bool,
    pub available: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UserPack {
    pub id: String,
    pub name: String,
    pub owned: bool,
    pub installed: bool,
    pub installed_count: Option<usize>,
    pub install_limit: Option<usize>,
    pub count: usize,
    pub version: u32,
    pub items: Vec<Sticker>,
    pub share_key: String,
}

pub enum Change {
    Create(Multipart),
    Update(String, serde_json::Value),
    Delete(String),
}

#[derive(Deserialize)]
pub struct KlipyPage {
    pub results: Vec<Sticker>,
    pub next: String,
}

impl AppApi {
    pub fn preview_pack(&self, key: &str) -> Result<UserPack, ApiError> {
        self.run(self.request(Method::GET, &format!("/api/v1/stickers/packs/preview/{key}")))
    }

    pub fn change_pack(&self, id: &str, body: serde_json::Value) -> Result<UserPack, ApiError> {
        let base = "/api/v1/stickers/packs";
        let req = if id.is_empty() {
            self.request(Method::POST, base)
        } else {
            self.request(Method::PUT, &format!("{base}/{id}"))
        };
        self.run(req.json(&body))
    }

    pub fn klipy_stickers(&self, q: &str, pos: &str) -> Result<KlipyPage, ApiError> {
        let action = if q.is_empty() { "featured" } else { "search" };
        self.run(
            self.request(Method::GET, &format!("/api/v1/stickers/klipy/{action}"))
                .query(&[("q", q), ("pos", pos), ("locale", crate::i18n::language())]),
        )
    }

    pub fn recent_klipy_stickers(&self, ids: &str) -> Result<KlipyPage, ApiError> {
        self.run(
            self.request(Method::GET, "/api/v1/stickers/klipy/posts")
                .query(&[("ids", ids)]),
        )
    }

    pub fn register_sticker_share(&self, id: &str, q: &str) -> Result<(), ApiError> {
        self.run_unit(
            self.request(Method::GET, "/api/v1/stickers/klipy/registershare")
                .query(&[("id", id), ("q", q), ("locale", crate::i18n::language())]),
        )
    }

    pub fn favorite_stickers(&self) -> Result<Vec<Sticker>, ApiError> {
        self.run(self.request(Method::GET, "/api/v1/stickers/favorites"))
    }

    pub fn set_favorite_sticker(&self, item: &Sticker, add: bool) -> Result<(), ApiError> {
        let path = format!("/api/v1/stickers/favorites/{}", item.id);
        let req = if add {
            self.request(Method::PUT, &path)
                .json(&serde_json::json!({"image_url": item.image_url}))
        } else {
            self.request(Method::DELETE, &path)
        };
        self.run_unit(req)
    }

    pub fn sticker_pack_copy(&self, guild: &str, value: Option<bool>) -> Result<bool, ApiError> {
        #[derive(Deserialize)]
        struct Settings {
            allow_pack_copy: bool,
        }
        let path = format!("/api/v1/guilds/{guild}/stickers/settings");
        let req = match value {
            Some(allow) => self
                .request(Method::PUT, &path)
                .json(&serde_json::json!({"allow_pack_copy": allow})),
            None => self.request(Method::GET, &path),
        };
        let result: Settings = self.run(req)?;
        Ok(result.allow_pack_copy)
    }

    pub fn stickers(&self) -> Result<(Vec<Sticker>, Vec<UserPack>, std::collections::HashSet<String>), ApiError> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Catalog {
            Grouped {
                items: Vec<Sticker>,
                packs: Vec<UserPack>,
                #[serde(default)]
                favorite_packs: std::collections::HashSet<String>,
            },
            Flat(Vec<Sticker>),
        }
        let response = self.run(self.request(Method::GET, "/api/v1/stickers?include_packs=1"))?;
        Ok(match response {
            Catalog::Grouped { items, packs, favorite_packs } => (items, packs, favorite_packs),
            Catalog::Flat(items) => (items, Vec::new(), Default::default()),
        })
    }

    pub fn change_sticker(&self, guild: Option<&str>, change: Change) -> Result<(), ApiError> {
        let base = guild.map_or_else(
            || "/api/v1/stickers".to_owned(),
            |id| format!("/api/v1/guilds/{id}/stickers"),
        );
        let req = match change {
            Change::Create(form) => {
                let super::react::RequestBody::Raw { content_type, body } = form.body() else {
                    unreachable!()
                };
                self.request(Method::POST, &base)
                    .header(reqwest::header::CONTENT_TYPE, content_type)
                    .body(body)
            }
            Change::Update(id, fields) => self.request(Method::PATCH, &format!("{base}/{id}")).json(&fields),
            Change::Delete(id) => self.request(Method::DELETE, &format!("{base}/{id}")),
        };
        self.run_unit(req)
    }
}
