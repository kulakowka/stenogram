//! Talking to the person in their terminal during login.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, IsTerminal, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd;

use qrcodegen::{QrCode, QrCodeEcc};

use crate::error::{Error, Result};

pub trait Terminal {
    /// Whether a person is looking at this terminal.
    fn is_interactive(&self) -> bool;
    fn say(&mut self, text: &str) -> Result<()>;
    fn ask(&mut self, prompt: &str) -> Result<String>;
    /// Like `ask`, but nothing typed appears on the screen.
    fn ask_secret(&mut self, prompt: &str) -> Result<String>;
    /// Replaces the screen with a QR code.
    fn show_qr(&mut self, content: &str, caption: &str) -> Result<()>;
}

/// `/dev/tty`, so that nothing here can end up in a pipe or a file.
pub struct Tty;

impl Tty {
    fn open() -> Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/tty")
            .map_err(|_| Error::usage("this command needs a terminal"))
    }
}

impl Terminal for Tty {
    fn is_interactive(&self) -> bool {
        io::stdin().is_terminal() && io::stdout().is_terminal() && Self::open().is_ok()
    }

    fn say(&mut self, text: &str) -> Result<()> {
        writeln!(Self::open()?, "{text}")?;
        Ok(())
    }

    fn ask(&mut self, prompt: &str) -> Result<String> {
        let mut tty = Self::open()?;
        write!(tty, "{prompt}")?;
        let mut answer = String::new();
        BufReader::new(tty).read_line(&mut answer)?;
        Ok(answer.trim().to_owned())
    }

    fn ask_secret(&mut self, prompt: &str) -> Result<String> {
        let mut tty = Self::open()?;
        write!(tty, "{prompt}")?;
        let answer = {
            let _hidden = HiddenInput::start(&tty)?;
            read_hidden_line(&mut tty)
        };
        writeln!(tty)?;
        answer
    }

    fn show_qr(&mut self, content: &str, caption: &str) -> Result<()> {
        let mut tty = Self::open()?;
        write!(tty, "\x1b[2J\x1b[H{}\n{caption}\n", qr(content)?)?;
        Ok(())
    }
}

/// Turns echo off, and back on when dropped. Ctrl-C arrives as a character
/// meanwhile, so it cannot leave the terminal without echo.
struct HiddenInput {
    fd: i32,
    before: libc::termios,
}

impl HiddenInput {
    fn start(tty: &File) -> Result<Self> {
        let fd = tty.as_raw_fd();
        let mut before = MaybeUninit::uninit();
        // SAFETY: an open descriptor and a place for the result, which is read only
        // after tcgetattr reports success.
        let before = unsafe {
            if libc::tcgetattr(fd, before.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error().into());
            }
            before.assume_init()
        };
        let mut hidden = before;
        hidden.c_lflag &= !(libc::ECHO | libc::ICANON | libc::ISIG);
        hidden.c_cc[libc::VMIN] = 1;
        hidden.c_cc[libc::VTIME] = 0;
        // SAFETY: an open descriptor and a complete termios structure.
        if unsafe { libc::tcsetattr(fd, libc::TCSAFLUSH, &hidden) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Self { fd, before })
    }
}

impl Drop for HiddenInput {
    fn drop(&mut self) {
        // SAFETY: the descriptor outlives this guard, and `before` came from tcgetattr.
        unsafe { libc::tcsetattr(self.fd, libc::TCSAFLUSH, &self.before) };
    }
}

fn read_hidden_line(input: &mut impl Read) -> Result<String> {
    let mut line = Vec::new();
    let mut byte = [0];
    loop {
        if input.read(&mut byte)? == 0 {
            return Err(Error::failed("cancelled"));
        }
        match byte[0] {
            b'\r' | b'\n' => break,
            // Ctrl-C, Ctrl-D
            3 | 4 => return Err(Error::failed("cancelled")),
            // Backspace removes a whole UTF-8 character.
            8 | 127 => while line.pop().is_some_and(|b: u8| b & 0xc0 == 0x80) {},
            // Ctrl-U
            21 => line.clear(),
            other => line.push(other),
        }
    }
    String::from_utf8(line).map_err(|_| Error::failed("the input is not valid UTF-8"))
}

/// Two modules per character cell, dark on light whatever the terminal theme.
fn qr(content: &str) -> Result<String> {
    const MARGIN: i32 = 2;
    let code = QrCode::encode_text(content, QrCodeEcc::Low)
        .map_err(|_| Error::failed("the login link is too long for a QR code"))?;
    let range = -MARGIN..code.size() + MARGIN;
    let mut out = String::new();
    for y in range.clone().step_by(2) {
        out += "\x1b[30;107m";
        for x in range.clone() {
            out.push(match (code.get_module(x, y), code.get_module(x, y + 1)) {
                (false, false) => ' ',
                (true, false) => '▀',
                (false, true) => '▄',
                (true, true) => '█',
            });
        }
        out += "\x1b[0m\n";
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_input_is_editable() {
        let read = |bytes: &[u8]| read_hidden_line(&mut &bytes[..]);
        assert_eq!(read("пароль\r".as_bytes()).unwrap(), "пароль");
        assert_eq!(read("паy\u{7f}\u{7f}\u{7f}ok\n".as_bytes()).unwrap(), "ok");
        assert_eq!(read(b"wrong\x15right\n").unwrap(), "right");
        assert!(read(b"abc\x03").is_err());
        assert!(read(b"abc").is_err());
    }

    #[test]
    fn qr_code_is_square_and_has_a_margin() {
        let text = qr("tg://login?token=example").unwrap();
        let rows: Vec<&str> = text.lines().collect();
        let width =
            rows[0].trim_start_matches("\x1b[30;107m").trim_end_matches("\x1b[0m").chars().count();
        assert_eq!(rows.len(), width.div_ceil(2));
        assert!(rows[0].contains(&" ".repeat(width)));
    }
}
