//! A small synchronous client on top of TDLib's asynchronous JSON interface.

#[cfg(feature = "tdlib")]
pub mod ffi;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::signals;

/// Moves JSON to and from TDLib. The tests replace it with a fake.
pub trait Transport {
    fn send(&mut self, request: &str);
    /// Waits up to `timeout` for the next response or update.
    fn receive(&mut self, timeout: Duration) -> Option<String>;
}

const CALL_TIMEOUT: Duration = Duration::from_secs(60);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(15);
/// How often a wait looks for signals.
const TICK: Duration = Duration::from_millis(200);

pub struct Client {
    transport: Box<dyn Transport>,
    last_request: u64,
    /// `authorizationState*` object from the latest update not yet looked at.
    auth: VecDeque<Value>,
    /// Results of sending a message, not yet looked at.
    deliveries: VecDeque<Value>,
    online: bool,
    closed: bool,
}

pub fn kind(object: &Value) -> &str {
    object["@type"].as_str().unwrap_or_default()
}

impl Client {
    pub fn new(transport: Box<dyn Transport>) -> Self {
        Self {
            transport,
            last_request: 0,
            auth: VecDeque::new(),
            deliveries: VecDeque::new(),
            online: false,
            closed: false,
        }
    }

    /// Sends a request and waits for its answer.
    pub fn call(&mut self, mut request: Value) -> Result<Value> {
        self.last_request += 1;
        let id = self.last_request;
        request["@extra"] = json!(id);
        self.transport.send(&request.to_string());

        let deadline = Instant::now() + CALL_TIMEOUT;
        while let Some(event) = self.receive(deadline) {
            if event["@extra"].as_u64() != Some(id) {
                self.keep(event);
            } else if kind(&event) == "error" {
                return Err(Error::telegram(
                    event["code"].as_i64().unwrap_or_default(),
                    event["message"].as_str().unwrap_or("unknown error"),
                ));
            } else {
                return Ok(event);
            }
        }
        Err(Error::failed(if self.online {
            "Telegram did not answer in time"
        } else {
            "no connection to Telegram"
        }))
    }

    /// The next change of the login state, or `None` when time is up.
    pub fn next_auth_state(&mut self, timeout: Duration) -> Option<Value> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(state) = self.auth.pop_front() {
                return Some(state);
            }
            let event = self.receive(deadline)?;
            self.keep(event);
        }
    }

    /// The outcome of sending `message_id`: `updateMessageSendSucceeded` or `…Failed`.
    pub fn delivery(&mut self, chat: i64, message_id: i64, timeout: Duration) -> Option<Value> {
        let deadline = Instant::now() + timeout;
        loop {
            while let Some(update) = self.deliveries.pop_front() {
                if update["old_message_id"].as_i64() == Some(message_id)
                    && update["message"]["chat_id"].as_i64() == Some(chat)
                {
                    return Some(update);
                }
            }
            let event = self.receive(deadline)?;
            self.keep(event);
        }
    }

    /// Lets TDLib write its database to disk and stop. Happens on drop at the latest,
    /// because TDLib can crash a process that exits while a client is still open.
    pub fn close(&mut self) {
        if !self.closed && self.call(json!({"@type": "close"})).is_ok() {
            self.wait_closed(CLOSE_TIMEOUT);
        }
        self.closed = true;
    }

    /// Whether TDLib has finished closing or logging out in time.
    pub fn wait_closed(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while !self.closed {
            match self.next_auth_state(deadline.saturating_duration_since(Instant::now())) {
                Some(state) => self.closed = kind(&state) == "authorizationStateClosed",
                None => return false,
            }
        }
        true
    }

    /// Waits until everything that happened while Stenogram was not running has arrived.
    /// Before that, TDLib answers from its database, which may be out of date.
    pub fn wait_online(&mut self, timeout: Duration) -> Result<()> {
        let deadline = Instant::now() + timeout;
        while !self.online {
            // The only change that can come now is the end of the session.
            if self.auth.pop_front().is_some_and(|s| kind(&s) != "authorizationStateReady") {
                return Err(Error::not_logged_in());
            }
            match self.receive(deadline) {
                Some(event) => self.keep(event),
                None => return Err(Error::failed("no connection to Telegram")),
            }
        }
        Ok(())
    }

    fn receive(&mut self, deadline: Instant) -> Option<Value> {
        loop {
            let left = deadline.checked_duration_since(Instant::now())?;
            if signals::take() {
                return None;
            }
            if let Some(text) = self.transport.receive(left.min(TICK))
                && let Ok(event) = serde_json::from_str(&text)
            {
                return Some(event);
            }
        }
    }

    fn keep(&mut self, mut event: Value) {
        match kind(&event) {
            "updateAuthorizationState" => {
                self.auth.push_back(event["authorization_state"].take());
            }
            "updateMessageSendSucceeded" | "updateMessageSendFailed" => {
                self.deliveries.push_back(event);
            }
            "updateConnectionState" => {
                self.online = kind(&event["state"]) == "connectionStateReady";
            }
            // Everything else can be asked for again when it is needed.
            _ => {}
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.close();
    }
}
