//! Everything Stenogram must keep secret or tamper-proof, stored as one item.
//!
//! On macOS that item lives in the Keychain and belongs to this program, so
//! other programs can neither read the keys nor add a chat to the allow list
//! without the person's password.

use serde_json::{Value, json};

use crate::error::{Error, Result};

/// Where the item is kept.
pub trait VaultStore {
    fn load(&self) -> Result<Option<String>>;
    fn save(&self, content: &str) -> Result<()>;
    fn delete(&self) -> Result<()>;
}

/// Who approves an outgoing message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    /// Stenogram shows a system window on this computer.
    Window,
    /// Claude Code asks, by its own permission rules. Stenogram cannot verify that.
    ClaudeCode,
}

impl Confirm {
    pub fn name(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::ClaudeCode => "claude-code",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Window, Self::ClaudeCode].into_iter().find(|c| c.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedChat {
    pub id: i64,
    /// The title at the moment the person allowed the chat. Names are matched
    /// against this one, so renaming a chat cannot redirect a message.
    pub title: String,
    pub send: bool,
    /// For a public chat that was opened by its username, the way to find it again even
    /// if it is not in the chat list.
    pub username: Option<String>,
}

/// Deliberately has no `Debug`: it holds secrets.
pub struct Vault {
    pub api_id: i64,
    pub api_hash: String,
    /// Base64 of 32 random bytes, the way TDLib takes it.
    pub database_key: String,
    pub confirm: Confirm,
    pub chats: Vec<AllowedChat>,
}

impl Vault {
    pub fn new(api_id: i64, api_hash: String) -> Result<Self> {
        let mut key = [0u8; 32];
        std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut key)?;
        Ok(Self {
            api_id,
            api_hash,
            database_key: base64(&key),
            confirm: Confirm::Window,
            chats: Vec::new(),
        })
    }

    pub fn load(store: &dyn VaultStore) -> Result<Option<Self>> {
        store.load()?.map(|text| Self::parse(&text)).transpose()
    }

    pub fn save(&self, store: &dyn VaultStore) -> Result<()> {
        let chats: Vec<Value> = self
            .chats
            .iter()
            .map(|c| json!({"id": c.id, "title": c.title, "send": c.send, "username": c.username}))
            .collect();
        store.save(
            &json!({
                "version": 1,
                "api_id": self.api_id,
                "api_hash": self.api_hash,
                "database_key": self.database_key,
                "confirm": self.confirm.name(),
                "chats": chats,
            })
            .to_string(),
        )
    }

    fn parse(text: &str) -> Result<Self> {
        // The message never quotes the content: it is secret.
        let broken = || Error::failed("the saved Stenogram settings are damaged; log in again");
        let v: Value = serde_json::from_str(text).map_err(|_| broken())?;
        if v["version"] != 1 {
            return Err(Error::failed(
                "the saved Stenogram settings were written by a newer version; update Stenogram",
            ));
        }
        let string = |key: &str| v[key].as_str().map(str::to_owned).ok_or_else(broken);
        let chats = v["chats"].as_array().ok_or_else(broken)?;
        Ok(Self {
            api_id: v["api_id"].as_i64().ok_or_else(broken)?,
            api_hash: string("api_hash")?,
            database_key: string("database_key")?,
            confirm: Confirm::parse(&string("confirm")?).ok_or_else(broken)?,
            chats: chats
                .iter()
                .map(|c| {
                    Some(AllowedChat {
                        id: c["id"].as_i64()?,
                        title: c["title"].as_str()?.to_owned(),
                        send: c["send"].as_bool()?,
                        username: c["username"].as_str().map(str::to_owned),
                    })
                })
                .collect::<Option<_>>()
                .ok_or_else(broken)?,
        })
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let group = (0..3).fold(0u32, |g, i| g << 8 | u32::from(*chunk.get(i).unwrap_or(&0)));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(ALPHABET[(group >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_rfc_4648_vectors() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(plain.as_bytes()), encoded);
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }

    #[test]
    fn every_vault_gets_its_own_key() {
        let key = || Vault::new(1, String::new()).ok().unwrap().database_key;
        assert_eq!(key().len(), 44);
        assert_ne!(key(), key());
    }

    #[test]
    fn a_damaged_vault_is_an_error_that_does_not_quote_it() {
        for text in ["{\"api_hash\":\"s3cret\"", "{\"version\":1,\"api_hash\":\"s3cret\"}"] {
            let error = Vault::parse(text).err().unwrap();
            assert!(!error.message.contains("s3cret"));
        }
    }
}
