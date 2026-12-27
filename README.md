# Stenogram

Lets [Claude Code](https://claude.com/claude-code) read your own Telegram and write in your name, one chat at a time and only with your approval. A single program for macOS, written in Rust on top of [TDLib](https://github.com/tdlib/td), Telegram's official client library.

Stenogram is an independent project, not affiliated with Telegram or Anthropic.

[На русском](README.ru.md)

```
$ stenogram read "Alice" --last 2
[2026-12-27 12:30 #41] Alice: Are you coming tonight?
[2026-12-27 12:31 #42 mine] me: Yes, at seven
$ stenogram send "Alice" "Running ten minutes late"
```

## Read this first

**Telegram's rules.** The [API terms](https://core.telegram.org/api/terms) (section 1.5) and the [content licensing terms](https://telegram.org/tos/content-licensing) prohibit using data from Telegram with AI unless everyone it concerns has given explicit consent. They state no exception for personal use. Telegram may limit or ban an account that breaks its terms. Using Stenogram is your decision and your risk.

**Your chats go to Claude.** Whatever Claude reads becomes part of your Claude session, including what other people wrote to you.

## Install

Needs macOS 13 or newer. For an Intel Mac, replace `arm64` with `x86_64`.

```bash
cd "$(mktemp -d)"
curl -fsSLO https://github.com/kulakowka/stenogram/releases/latest/download/stenogram-macos-arm64.tar.gz
curl -fsSLO https://github.com/kulakowka/stenogram/releases/latest/download/stenogram-macos-arm64.tar.gz.sha256
shasum -a 256 -c stenogram-macos-arm64.tar.gz.sha256 && tar -xzf stenogram-macos-arm64.tar.gz
sudo mkdir -p /usr/local/bin && sudo install -m 755 stenogram-macos-arm64/stenogram /usr/local/bin/
mkdir -p ~/.claude/skills && cp -R stenogram-macos-arm64/skills/stenogram ~/.claude/skills/
```

Download with `curl`, not with a browser: the program has no Apple Developer signature yet, and macOS blocks such programs when a browser marked them as downloaded.

To update, run the same commands. macOS will then ask for your password once, because to the Keychain the new version is a new program. Run `stenogram status` yourself after an update and choose "Always Allow".

## Set up

1. Get your own `api_id` and `api_hash` at [my.telegram.org](https://my.telegram.org) → API development tools.
2. Run `stenogram login` in a terminal. It asks for both, then shows a QR code. On your phone: Telegram → Settings → Devices → Link Desktop Device. A new login always starts with no open chats.
3. Open the chats that Claude may use:

   ```bash
   stenogram allow "Alice" --send     # read and write
   stenogram allow "Project team"     # read only
   ```

4. Add the rules to `~/.claude/settings.json`, so that Claude Code reads without asking and always asks before sending:

   ```json
   {
     "permissions": {
       "allow": [
         "Bash(stenogram status *)",
         "Bash(stenogram chats *)",
         "Bash(stenogram read *)",
         "Bash(stenogram search *)"
       ],
       "ask": ["Bash(stenogram send *)", "Bash(/usr/local/bin/stenogram send *)"]
     }
   }
   ```

Then ask Claude: "What did Alice write today?" `stenogram help` lists all commands.

## Who approves a message

**`window`, the default.** Before every message Stenogram itself opens a macOS window with the chat and the full text. Nothing is sent unless you press Send. This does not depend on Claude Code, its settings or what someone wrote in a chat. Together with the `ask` rule you are asked twice; in this mode you may move `Bash(stenogram send *)` from `ask` to `allow`.

**`claude-code`, for working from your phone** through Remote Control, where you cannot reach a window on your Mac. Turn it on at the Mac with `stenogram confirm claude-code`. The only question left is Claude Code's, so keep the `ask` rule. This is weaker: the rule matches the text of a command, and Stenogram cannot check that anyone was asked.

## How it protects your account

- **Closed by default.** Claude sees no messages and no chat names until you open a chat. Opening one takes a click in a macOS window.
- **Secrets stay in the Keychain:** `api_hash`, the key of the saved login and the list of open chats. macOS asks for your password before another program can read them. They never appear in output or logs.
- **No messages on your disk.** Every command takes them from Telegram's servers and keeps no copy: no messages, chat names or contacts. Only the login session stays, encrypted, in `~/Library/Application Support/Stenogram`, so that you do not have to scan a code every time. Nothing runs in the background.
- **Other people's text is marked as data,** and its control characters are made visible, so a message cannot fake another one.
- **An approved message goes out now or never.** There is no queue: if the connection breaks or the command is stopped, the message cannot leave later by itself.
- **Reading leaves chats unread,** and Stenogram does not show you as online, because you have not looked at the chat yourself.

What it does not protect against: malware that already runs as your user, and anything Claude does with text it has already read.

To disconnect, run `stenogram logout`, or end the "Stenogram CLI" session in Telegram → Settings → Devices.

## Build from source

```bash
xcode-select --install; brew install cmake jq    # and Rust from rustup.rs
scripts/build-tdlib.sh                           # once per TDLib version, takes a while
cargo test
scripts/package.sh                               # dist/stenogram-macos-<arch>.tar.gz
```

`cargo test --no-default-features` runs everything that needs neither TDLib nor macOS.

A release is made by pushing a tag that matches the version in `Cargo.toml`, such as `v0.1.0`.

## License

[MIT](LICENSE). Release archives contain TDLib (Boost Software License 1.0), OpenSSL (Apache License 2.0) and a few Rust crates; their licenses are in the `licenses` folder.
