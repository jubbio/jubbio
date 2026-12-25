//! Web/desktop soundboard wire protocol. Only the server can send entrances.
//! Never accept a network URL from a participant.
use crate::rest::types::soundboard::GuildSound;
use serde_json::{json, Value};

pub(super) const TOPIC: &str = "jubbio.soundboard.v1";
pub(super) const ENTRANCE: &str = "jubbio.soundboard.entrance.v1";
pub(super) const CDN: &str = "https://cdn.jubbio.com/soundboard/";

macro_rules! recordings {
    ($(($key:literal,$emoji:literal,$ms:literal)),+) => {
        pub(super) fn recordings() -> Vec<GuildSound> {
            vec![$(GuildSound {
                id: concat!("jb:",$key).into(), name: crate::i18n::tr(concat!("soundboard.effects.",$key)).into(),
                emoji: $emoji.into(), duration_ms: $ms, volume: 1., available: true, ..Default::default()
            }),+]
        }
        pub(super) fn bytes(id: &str) -> Option<&'static [u8]> {
            match id {
                $(concat!("jb:",$key) => Some(include_bytes!(concat!("../../assets/sounds/soundboard/",$key,".mp3")))),+,
                _ => None,
            }
        }
    };
}
recordings!(
    ("boing", "🌀", 1010),
    ("meow", "🐈", 1436),
    ("airhorn", "📣", 1600),
    ("desk-bell", "🛎️", 1580),
    ("applause", "👏", 2155),
    ("wah-wah", "📯", 2955)
);

pub(super) fn numeric(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn valid_name(name: &str) -> bool {
    (2..=32).contains(&name.chars().count())
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-'))
}

pub(super) fn permitted(metadata: &str) -> bool {
    let value = serde_json::from_str::<Value>(metadata).unwrap_or_default();
    value["server_muted"] != true && value["server_deaf"] != true && value["can_speak"] != false
}

pub(super) fn encode(guild: &str, s: &GuildSound) -> Option<Vec<u8>> {
    if !s.available {
        return None;
    }
    let id = &s.id;
    let value = if bytes(id).is_some() {
        json!({"guild":guild,"v":1,"id":id})
    } else {
        if !numeric(id) {
            return None;
        }
        let audio = ["mp3", "wav", "ogg"]
            .into_iter()
            .find(|ext| s.sound_url == format!("{CDN}{id}.{ext}"))?;
        let image = ["png", "jpg", "webp", "gif"]
            .into_iter()
            .find(|ext| s.image_url == format!("{CDN}{id}_img.{ext}"));
        let mut clip = json!({"name":s.name,"volume":s.volume,"emoji":s.emoji,"audio":audio});
        // Web resolveClip treats a null image as an invalid extension.
        if let Some(ext) = image {
            clip["image"] = json!(ext);
        }
        json!({"guild":guild,"v":2,"id":id,"clip":clip})
    };
    let data = serde_json::to_vec(&value).ok()?;
    (data.len() <= 1024).then_some(data)
}

#[derive(Clone, Debug)]
pub(super) struct Event {
    pub nonce: u64,
    pub who: String,
    pub sid: Option<String>,
    pub id: String,
    pub clip: Option<GuildSound>,
    pub at: std::time::Instant,
}

pub(super) fn parse(topic: &str, data: &[u8], guild: &str, sender: Option<String>, nonce: u64) -> Option<Event> {
    if data.len() > 1024 {
        return None;
    }
    let v = serde_json::from_slice::<Value>(data).ok()?;
    if v["guild"].as_str()? != guild {
        return None;
    }
    let (who, sid) = match topic {
        ENTRANCE if sender.is_none() => (v["identity"].as_str()?.to_owned(), Some(v["sid"].as_str()?.to_owned())),
        TOPIC if v["entrance"].is_null() && (v["v"] == 1 || v["v"] == 2) => (sender?, None),
        _ => return None,
    };
    if !numeric(&who) || sid.as_deref() == Some("") {
        return None;
    }
    let id = v["id"].as_str()?;
    let clip = if bytes(id).is_some() {
        recordings().into_iter().find(|s| s.id == id)
    } else if !numeric(id) {
        return None;
    } else if v["v"] == 1 && sid.is_none() {
        None
    } else {
        let c = &v["clip"];
        let audio = c["audio"].as_str()?;
        let name = c["name"].as_str()?;
        let volume = c["volume"].as_f64()?;
        let emoji = c["emoji"].as_str().unwrap_or("");
        if !matches!(audio, "mp3" | "ogg" | "wav")
            || !(0.0..=1.0).contains(&volume)
            || !valid_name(name)
            || emoji.chars().count() > 16
        {
            return None;
        }
        let image_url = c["image"]
            .as_str()
            .filter(|ext| matches!(*ext, "png" | "jpg" | "gif" | "webp"))
            .map(|ext| format!("{CDN}{id}_img.{ext}"))
            .unwrap_or_default();
        Some(GuildSound {
            id: id.into(),
            name: name.into(),
            volume,
            emoji: emoji.into(),
            image_url,
            sound_url: format!("{CDN}{id}.{audio}"),
            available: true,
            ..Default::default()
        })
    };
    Some(Event {
        nonce,
        who,
        sid,
        id: id.into(),
        clip,
        at: std::time::Instant::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn soundboard_wire_roundtrips_and_does_not_accept_participant_entrances() {
        for s in recordings() {
            let data = encode("55", &s).unwrap();
            assert_eq!(
                parse(TOPIC, &data, "55", Some("3".into()), 1).unwrap().clip.unwrap().id,
                s.id
            );
            assert!(parse(TOPIC, &data, "88", Some("3".into()), 1).is_none());
            let duration = super::super::soundboard::duration_ms(bytes(&s.id).unwrap()).unwrap();
            assert!((duration - s.duration_ms).abs() < 100);
        }
        let enter = br#"{"guild":"55","identity":"3","sid":"PA_test","id":"jb:boing"}"#;
        assert!(parse(ENTRANCE, enter, "55", Some("3".into()), 2).is_none());
        assert!(parse(ENTRANCE, enter, "55", None, 2).is_some());
        assert!(bytes("jb:pop").is_none());
        let mut s = GuildSound {
            id: "90".into(),
            guild_id: "77".into(),
            name: "clip".into(),
            volume: 0.5,
            available: true,
            sound_url: format!("{CDN}90.wav"),
            emoji: "🎉".into(),
            ..Default::default()
        };
        let data = encode("55", &s).unwrap();
        assert!(serde_json::from_slice::<Value>(&data).unwrap()["clip"]
            .get("image")
            .is_none());
        assert!(!String::from_utf8_lossy(&data).contains("https"));
        assert_eq!(
            parse(TOPIC, &data, "55", Some("3".into()), 1)
                .unwrap()
                .clip
                .unwrap()
                .sound_url,
            s.sound_url
        );
        s.sound_url = "https://example.org/90.wav".into();
        assert!(encode("55", &s).is_none());
    }
}
