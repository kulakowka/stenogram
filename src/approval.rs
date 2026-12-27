//! Questions that only the person at the computer can answer.

use crate::error::Result;
use crate::text::{line, visible};

/// Longest text that the system window shows in full on a small screen (1024 by 768).
/// Measured on macOS 15, where a row takes about 60 letters and 36 rows would still fit.
pub const WINDOW_MAX_CHARS: usize = 1500;
const WINDOW_MAX_ROWS: usize = 32;
const ROW_CHARS: usize = 50;

pub fn fits_in_window(text: &str) -> bool {
    let rows: usize = text.lines().map(|l| l.chars().count().div_ceil(ROW_CHARS).max(1)).sum();
    text.chars().count() <= WINDOW_MAX_CHARS && rows <= WINDOW_MAX_ROWS
}

/// A yes-or-no question. The answer that changes nothing is always the default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    pub details: String,
    pub yes: &'static str,
    pub no: &'static str,
}

pub trait Approver {
    /// `Ok(true)` only after an explicit press of the "yes" button.
    fn ask(&self, question: &Question) -> Result<bool>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Ru,
}

impl Lang {
    pub fn from_locale(locale: &str) -> Self {
        if locale.starts_with("ru") { Self::Ru } else { Self::En }
    }

    pub fn pick<'a>(self, en: &'a str, ru: &'a str) -> &'a str {
        match self {
            Self::En => en,
            Self::Ru => ru,
        }
    }

    pub fn send(self, chat: &str, reply_to: Option<&str>, text: &str) -> Question {
        let mut details = String::new();
        if let Some(original) = reply_to {
            details += &format!("{}: {original}\n\n", self.pick("In reply to", "В ответ на"));
        }
        details += &visible(text);
        Question {
            title: format!(
                "{} {}",
                self.pick("Send as you to:", "Отправить от твоего имени:"),
                line(chat)
            ),
            details,
            yes: self.pick("Send", "Отправить"),
            no: self.pick("Don't send", "Не отправлять"),
        }
    }

    pub fn allow(self, chat: &str, send: bool) -> Question {
        Question {
            title: self.pick("Open this chat to Claude?", "Открыть этот чат для Claude?").into(),
            details: format!(
                "{}\n\n{}",
                line(chat),
                if send {
                    self.pick(
                        "Any program you run, Claude included, will be able to read its history and ask to send messages there.",
                        "Любая запущенная тобой программа, включая Claude, сможет читать его историю и просить об отправке сообщений туда.",
                    )
                } else {
                    self.pick(
                        "Any program you run, Claude included, will be able to read its history.",
                        "Любая запущенная тобой программа, включая Claude, сможет читать его историю.",
                    )
                }
            ),
            yes: self.pick("Allow", "Открыть"),
            no: self.cancel(),
        }
    }

    /// Not a question: tells the person why a name could not be used. The program that
    /// ran the command learns nothing from it.
    pub fn unclear_name(self, name: &str, found: &[String]) -> Question {
        let details = if found.is_empty() {
            self.pick("No chat has this name.", "Чата с таким названием нет.").to_owned()
        } else {
            let mut list = found.iter().take(12).cloned().collect::<Vec<_>>().join("\n");
            if found.len() > 12 {
                list += "\n…";
            }
            let hint = self.pick("Several chats fit. Use the id:", "Подходит несколько. Укажи id:");
            format!("{hint}\n\n{list}")
        };
        Question {
            title: format!("{} {}", self.pick("Which chat is this?", "Какой это чат?"), line(name)),
            details,
            yes: self.pick("Close", "Закрыть"),
            no: "OK",
        }
    }

    pub fn list_all(self) -> Question {
        Question {
            title: self.pick("Show the names of all your chats?", "Показать названия всех твоих чатов?").into(),
            details: self.pick(
                "The program that ran `stenogram chats --all` will see them. Messages stay closed.",
                "Их увидит программа, которая запустила `stenogram chats --all`. Сами сообщения останутся закрыты.",
            ).into(),
            yes: self.pick("Show", "Показать"),
            no: self.cancel(),
        }
    }

    pub fn trust_claude_code(self) -> Question {
        Question {
            title: self.pick("Send without this window?", "Отправлять без этого окна?").into(),
            details: self.pick(
                "Stenogram will stop asking before each message. The only question left will be Claude Code's own, and Stenogram cannot check that it was asked. Set up the `ask` rule from the README first.\n\nTo go back: stenogram confirm window",
                "Stenogram перестанет спрашивать перед каждым сообщением. Останется только вопрос самого Claude Code, и проверить, что он был, Stenogram не может. Сначала добавь правило `ask` из README.\n\nВернуть окно: stenogram confirm window",
            ).into(),
            yes: self.pick("Send without window", "Отправлять без окна"),
            no: self.cancel(),
        }
    }

    pub fn logout(self) -> Question {
        Question {
            title: self.pick("Log out of Telegram in Stenogram?", "Выйти из Telegram в Stenogram?").into(),
            details: self.pick(
                "The local database, the keys and the list of allowed chats will be deleted from this computer. Your messages in Telegram stay.",
                "С этого компьютера удалятся локальная база, ключи и список разрешённых чатов. Сообщения в Telegram останутся.",
            ).into(),
            yes: self.pick("Log out", "Выйти"),
            no: self.cancel(),
        }
    }

    fn cancel(self) -> &'static str {
        match self {
            Self::En => "Cancel",
            Self::Ru => "Отмена",
        }
    }
}
