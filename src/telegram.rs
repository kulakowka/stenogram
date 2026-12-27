//! The Telegram operations that Stenogram needs, in terms of its own types.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::error::{Error, Kind, Result};
use crate::signals::Deferred;
use crate::td::{Client, kind};
use crate::vault::Vault;

const DELIVERY_TIMEOUT: Duration = Duration::from_secs(60);
const STATE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CHATS: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub id: i64,
    pub title: String,
    pub kind: &'static str,
    pub unread: i64,
    pub last: Option<Message>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub id: i64,
    pub chat_id: i64,
    pub date: i64,
    pub outgoing: bool,
    pub sender: String,
    /// `text`, `photo`, `voice_note` and so on, after TDLib's names.
    pub kind: String,
    pub text: String,
    pub reply_to: Option<i64>,
    pub forwarded: bool,
}

pub struct Telegram {
    pub client: Client,
    names: HashMap<(bool, i64), String>,
}

impl Telegram {
    /// Opens the local database. Returns the login state that follows.
    pub fn open(mut client: Client, vault: &Vault, directory: &Path) -> Result<(Self, Value)> {
        let state = start(&mut client, vault, directory)?;
        Ok((Self { client, names: HashMap::new() }, state))
    }

    pub fn me(&mut self) -> Result<String> {
        let me = self.client.call(json!({"@type": "getMe"}))?;
        Ok(full_name(&me))
    }

    pub fn chat(&mut self, id: i64) -> Result<Chat> {
        let request = json!({"@type": "getChat", "chat_id": id});
        let chat = match self.client.call(request.clone()) {
            // The database does not know the chat yet; the server's chat list does.
            Err(e) if matches!(e.code, Some(400 | 404)) => {
                self.load_chats()?;
                self.client.call(request)?
            }
            other => other?,
        };
        self.read_chat(&chat)
    }

    pub fn public_chat(&mut self, username: &str) -> Result<Chat> {
        let chat = self.client.call(json!({"@type": "searchPublicChat", "username": username}))?;
        self.read_chat(&chat)
    }

    pub fn all_chats(&mut self) -> Result<Vec<Chat>> {
        self.load_chats()?;
        let mut ids = Vec::new();
        for list in ["chatListMain", "chatListArchive"] {
            let chats = self.client.call(json!({
                "@type": "getChats", "chat_list": {"@type": list}, "limit": MAX_CHATS,
            }))?;
            for id in chats["chat_ids"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        ids.into_iter()
            .map(|id| {
                let chat = self.client.call(json!({"@type": "getChat", "chat_id": id}))?;
                Ok(Chat { last: None, ..chat_without_message(&chat) })
            })
            .collect()
    }

    fn load_chats(&mut self) -> Result<()> {
        for list in ["chatListMain", "chatListArchive"] {
            for _ in 0..MAX_CHATS / 100 {
                let request =
                    json!({"@type": "loadChats", "chat_list": {"@type": list}, "limit": 100});
                match self.client.call(request) {
                    Ok(_) => {}
                    Err(e) if e.code == Some(404) => break, // everything is loaded
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(())
    }

    /// The last `count` messages older than `before`, oldest first.
    pub fn history(
        &mut self,
        chat: i64,
        count: usize,
        before: Option<i64>,
    ) -> Result<Vec<Message>> {
        let mut found = BTreeMap::new();
        let mut from = before.unwrap_or(0);
        while found.len() < count {
            // TDLib returns as many as it likes, so ask until nothing new comes.
            let page = self.client.call(json!({
                "@type": "getChatHistory", "chat_id": chat, "from_message_id": from,
                "offset": 0, "limit": (count - found.len() + 1).min(100), "only_local": false,
            }))?;
            let known = found.len();
            for message in page["messages"].as_array().into_iter().flatten() {
                let Some(id) = message["id"].as_i64() else { continue };
                if before.is_none_or(|before| id < before) {
                    found.insert(id, message.clone());
                }
            }
            let Some((&oldest, _)) = found.first_key_value() else { break };
            if found.len() == known {
                break;
            }
            from = oldest;
        }
        let skip = found.len().saturating_sub(count);
        found.values().skip(skip).map(|m| self.read_message(m)).collect()
    }

    /// The newest messages with these words in one chat, newest first.
    pub fn search(&mut self, chat: i64, query: &str, limit: usize) -> Result<Vec<Message>> {
        let mut found = Vec::new();
        let mut from = 0;
        while found.len() < limit {
            let page = self.client.call(json!({
                "@type": "searchChatMessages", "chat_id": chat, "query": query,
                "from_message_id": from, "offset": 0, "limit": (limit - found.len()).min(100),
            }))?;
            for message in page["messages"].as_array().into_iter().flatten() {
                found.push(self.read_message(message)?);
            }
            from = page["next_from_message_id"].as_i64().unwrap_or(0);
            if from == 0 {
                break;
            }
        }
        found.truncate(limit);
        Ok(found)
    }

    pub fn message(&mut self, chat: i64, id: i64) -> Result<Message> {
        let message =
            self.client.call(json!({"@type": "getMessage", "chat_id": chat, "message_id": id}))?;
        self.read_message(&message)
    }

    /// Asks the server for the newest message, which makes TDLib catch up with the chat.
    /// Groups and channels are not part of what it synchronises at the start.
    fn synchronize(&mut self, chat: i64) -> Result<()> {
        self.client
            .call(json!({
                "@type": "searchChatMessages", "chat_id": chat, "query": "",
                "from_message_id": 0, "offset": 0, "limit": 1,
            }))
            .map(|_| ())
    }

    /// The chat as it is on the server now.
    pub fn current_chat(&mut self, id: i64) -> Result<Chat> {
        self.chat(id)?;
        self.synchronize(id)?;
        self.chat(id)
    }

    /// Deletes messages that never reached the server. TDLib would send them by itself
    /// later, long after the person approved them.
    pub fn withdraw_unsent(&mut self, chat: i64) {
        let unsent = self.client.call(json!({
            "@type": "getChatHistory", "chat_id": chat, "from_message_id": 0,
            "offset": 0, "limit": 20, "only_local": true,
        }));
        let ids: Vec<Value> = unsent
            .iter()
            .flat_map(|page| page["messages"].as_array().into_iter().flatten())
            .filter(|m| !m["sending_state"].is_null())
            .map(|m| m["id"].clone())
            .collect();
        if !ids.is_empty() {
            let _ = self.client.call(json!({
                "@type": "deleteMessages", "chat_id": chat, "message_ids": ids, "revoke": true,
            }));
        }
    }

    /// Sends a text and waits until the server has accepted it. Returns its id.
    pub fn send(&mut self, chat: i64, text: &str, reply_to: Option<i64>) -> Result<i64> {
        let _deferred = Deferred::start();
        let result = self.try_send(chat, text, reply_to);
        if result.is_err() {
            self.withdraw_unsent(chat);
        }
        result
    }

    fn try_send(&mut self, chat: i64, text: &str, reply_to: Option<i64>) -> Result<i64> {
        let mut request = json!({
            "@type": "sendMessage", "chat_id": chat,
            "input_message_content": {
                "@type": "inputMessageText",
                "text": {"@type": "formattedText", "text": text},
            },
        });
        if let Some(id) = reply_to {
            request["reply_to"] = json!({"@type": "inputMessageReplyToMessage", "message_id": id});
        }
        let unknown = || {
            Error::new(
                Kind::DeliveryUnknown,
                "Telegram did not confirm the message, so it was withdrawn. It may still have \
                 arrived: check the chat before sending it again",
            )
        };
        let message = self.client.call(request).map_err(|e| match e.code {
            Some(_) => e, // TDLib refused the request, so nothing was sent
            None => unknown(),
        })?;
        let id = message["id"].as_i64().ok_or_else(unknown)?;
        if message["sending_state"].is_null() {
            return Ok(id);
        }
        let update = self.client.delivery(chat, id, DELIVERY_TIMEOUT).ok_or_else(unknown)?;
        if kind(&update) == "updateMessageSendSucceeded" {
            return update["message"]["id"].as_i64().ok_or_else(unknown);
        }
        Err(Error::telegram(
            update["error"]["code"].as_i64().unwrap_or_default(),
            update["error"]["message"].as_str().unwrap_or("the message was not sent"),
        ))
    }

    fn read_chat(&mut self, chat: &Value) -> Result<Chat> {
        let last = &chat["last_message"];
        let last = if last.is_null() { None } else { Some(self.read_message(last)?) };
        Ok(Chat { last, ..chat_without_message(chat) })
    }

    fn read_message(&mut self, message: &Value) -> Result<Message> {
        let outgoing = message["is_outgoing"].as_bool().unwrap_or(false);
        let (kind, text) = if message["self_destruct_type"].is_null() {
            content(&message["content"])
        } else {
            ("self_destructing".into(), String::new())
        };
        let reply = &message["reply_to"];
        Ok(Message {
            id: message["id"].as_i64().unwrap_or_default(),
            chat_id: message["chat_id"].as_i64().unwrap_or_default(),
            date: message["date"].as_i64().unwrap_or_default(),
            outgoing,
            sender: self.sender(&message["sender_id"]),
            kind,
            text,
            reply_to: reply["message_id"].as_i64().filter(|&id| {
                id != 0 && matches!(reply["chat_id"].as_i64(), None | Some(0))
                    || reply["chat_id"] == message["chat_id"]
            }),
            forwarded: !message["forward_info"].is_null(),
        })
    }

    fn sender(&mut self, sender: &Value) -> String {
        let (is_user, id) = match (sender["user_id"].as_i64(), sender["chat_id"].as_i64()) {
            (Some(id), _) => (true, id),
            (None, Some(id)) => (false, id),
            _ => return "unknown".into(),
        };
        if let Some(name) = self.names.get(&(is_user, id)) {
            return name.clone();
        }
        let name = if is_user {
            self.client.call(json!({"@type": "getUser", "user_id": id})).map(|u| full_name(&u))
        } else {
            self.client
                .call(json!({"@type": "getChat", "chat_id": id}))
                .map(|c| c["title"].as_str().unwrap_or_default().to_owned())
        }
        // A missing name must not hide the message.
        .unwrap_or_else(|_| format!("id {id}"));
        self.names.insert((is_user, id), name.clone());
        name
    }
}

fn start(client: &mut Client, vault: &Vault, directory: &Path) -> Result<Value> {
    let mut state = client.call(json!({"@type": "getAuthorizationState"}))?;
    if kind(&state) == "authorizationStateWaitTdlibParameters" {
        let directory = directory
            .to_str()
            .ok_or_else(|| Error::failed("the data folder's path is not valid UTF-8"))?;
        client
                .call(json!({
                    "@type": "setTdlibParameters",
                    "database_directory": directory,
                    "database_encryption_key": vault.database_key,
                    "use_file_database": true,
                    "use_chat_info_database": true,
                    "use_message_database": true,
                    "use_secret_chats": false,
                    "api_id": vault.api_id,
                    "api_hash": vault.api_hash,
                    "system_language_code": "en",
                    "device_model": "Stenogram CLI",
                    "system_version": system_version(),
                    "application_version": env!("CARGO_PKG_VERSION"),
                }))
                .map_err(|e| match e.code {
                    Some(401) => Error::failed(
                        "the local database was made with another key. Delete the data folder and log in again",
                    ),
                    _ => e,
                })?;
        while kind(&state) == "authorizationStateWaitTdlibParameters" {
            state = client
                .next_auth_state(STATE_TIMEOUT)
                .ok_or_else(|| Error::failed("TDLib did not start in time"))?;
        }
    }
    Ok(state)
}

#[cfg(target_os = "macos")]
fn system_version() -> String {
    crate::macos::version().map_or_else(|| "macOS".into(), |v| format!("macOS {v}"))
}

#[cfg(not(target_os = "macos"))]
fn system_version() -> String {
    std::env::consts::OS.into()
}

fn chat_without_message(chat: &Value) -> Chat {
    let kind = &chat["type"];
    Chat {
        id: chat["id"].as_i64().unwrap_or_default(),
        title: chat["title"].as_str().unwrap_or_default().to_owned(),
        kind: match self::kind(kind) {
            "chatTypePrivate" => "private",
            "chatTypeSecret" => "secret",
            "chatTypeSupergroup" if kind["is_channel"] == true => "channel",
            _ => "group",
        },
        unread: chat["unread_count"].as_i64().unwrap_or_default(),
        last: None,
    }
}

fn full_name(user: &Value) -> String {
    let part = |key: &str| user[key].as_str().unwrap_or_default().to_owned();
    let name = format!("{} {}", part("first_name"), part("last_name"));
    match name.trim() {
        "" => "deleted account".into(),
        name => name.into(),
    }
}

/// A short name for the kind of message, and whatever text it has.
fn content(content: &Value) -> (String, String) {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let name = kind(content);
    let body = match name {
        "messageText" => text(&content["text"]["text"]),
        "messageRichMessage" => {
            let mut parts = Vec::new();
            collect_text(&content["message"], &mut parts);
            parts.join("\n")
        }
        "messageAnimatedEmoji" | "messageDice" => text(&content["emoji"]),
        "messageSticker" => text(&content["sticker"]["emoji"]),
        "messageDocument" => join(&content["document"]["file_name"], &content["caption"]["text"]),
        "messageAudio" => join(&content["audio"]["title"], &content["caption"]["text"]),
        "messageVoiceNote" | "messageCall" => {
            let seconds = content["voice_note"]["duration"]
                .as_i64()
                .or(content["duration"].as_i64())
                .unwrap_or_default();
            join(
                &json!(format!("{}:{:02}", seconds / 60, seconds % 60)),
                &content["caption"]["text"],
            )
        }
        "messagePoll" => {
            let mut lines = vec![text(&content["poll"]["question"]["text"])];
            for option in content["poll"]["options"].as_array().into_iter().flatten() {
                lines.push(format!("- {}", text(&option["text"]["text"])));
            }
            lines.join("\n")
        }
        "messageChecklist" => {
            let mut lines = vec![text(&content["list"]["title"]["text"])];
            for task in content["list"]["tasks"].as_array().into_iter().flatten() {
                let done = task["completion_date"].as_i64().unwrap_or_default() != 0;
                let mark = if done { "x" } else { " " };
                lines.push(format!("- [{mark}] {}", text(&task["text"]["text"])));
            }
            lines.join("\n")
        }
        "messageLocation" => {
            format!("{}, {}", content["location"]["latitude"], content["location"]["longitude"])
        }
        "messageVenue" => join(&content["venue"]["title"], &content["venue"]["address"]),
        // The phone number stays out: it belongs to a third person.
        "messageContact" => full_name(&content["contact"]),
        "messageChatChangeTitle" | "messageCustomServiceAction" => {
            join(&content["title"], &content["text"])
        }
        _ => text(&content["caption"]["text"]),
    };
    (snake_case(name.strip_prefix("message").unwrap_or(name)), body)
}

fn join(first: &Value, second: &Value) -> String {
    [first, second]
        .into_iter()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Rich messages are trees of blocks; the words sit in strings called `text`.
fn collect_text(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                match value.as_str() {
                    Some(text) if key == "text" && !text.trim().is_empty() => out.push(text.into()),
                    _ => collect_text(value, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect_text(v, out)),
        _ => {}
    }
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    if out.is_empty() { "unknown".into() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_of_common_messages() {
        for (value, kind, text) in [
            (json!({"@type": "messageText", "text": {"text": "hi"}}), "text", "hi"),
            (json!({"@type": "messagePhoto", "caption": {"text": "sea"}}), "photo", "sea"),
            (
                json!({"@type": "messageVoiceNote", "voice_note": {"duration": 65}, "caption": {"text": ""}}),
                "voice_note",
                "1:05",
            ),
            (json!({"@type": "messageSticker", "sticker": {"emoji": "👍"}}), "sticker", "👍"),
            (
                json!({"@type": "messagePoll", "poll": {"question": {"text": "When?"}, "options": [{"text": {"text": "Now"}}]}}),
                "poll",
                "When?\n- Now",
            ),
            (json!({"@type": "messageSomethingNew", "secret": 1}), "something_new", ""),
            (
                json!({"@type": "messageRichMessage", "message": {"blocks": [{"text": {"@type": "richTextPlain", "text": "a"}}, {"text": {"@type": "richTextPlain", "text": "b"}}]}}),
                "rich_message",
                "a\nb",
            ),
        ] {
            assert_eq!(content(&value), (kind.to_owned(), text.to_owned()));
        }
    }

    #[test]
    fn a_shared_contact_does_not_reveal_the_phone_number() {
        let contact = json!({"@type": "messageContact", "contact": {"first_name": "Ann", "last_name": "", "phone_number": "000"}});
        assert_eq!(content(&contact), ("contact".into(), "Ann".into()));
    }
}
