# Stenogram

Даёт [Claude Code](https://claude.com/claude-code) читать твой личный Telegram и писать от твоего имени: только в тех чатах, которые ты откроешь, и только с твоего одобрения. Это одна программа для macOS, написанная на Rust поверх [TDLib](https://github.com/tdlib/td), официальной клиентской библиотеки Telegram.

Stenogram это независимый проект, он не связан с Telegram и Anthropic.

[In English](README.md)

## Сначала прочитай это

**Правила Telegram.** [Условия API](https://core.telegram.org/api/terms) (п. 1.5) и [условия о контенте](https://telegram.org/tos/content-licensing) запрещают использовать данные Telegram с ИИ без явного согласия всех, кого они касаются. Исключения для личного использования там нет. Аккаунт, который нарушает условия, Telegram может ограничить или заблокировать. Пользоваться Stenogram или нет, решаешь ты, и риск тоже твой.

**Переписка уходит в Claude.** Всё, что Claude прочитал, становится частью твоей сессии, включая то, что тебе писали другие люди.

## Установка

Нужен macOS 13 или новее. Для Mac с процессором Intel замени `arm64` на `x86_64`.

```bash
cd "$(mktemp -d)"
curl -fsSLO https://github.com/kulakowka/stenogram/releases/latest/download/stenogram-macos-arm64.tar.gz
curl -fsSLO https://github.com/kulakowka/stenogram/releases/latest/download/stenogram-macos-arm64.tar.gz.sha256
shasum -a 256 -c stenogram-macos-arm64.tar.gz.sha256 && tar -xzf stenogram-macos-arm64.tar.gz
sudo mkdir -p /usr/local/bin && sudo install -m 755 stenogram-macos-arm64/stenogram /usr/local/bin/
mkdir -p ~/.claude/skills && cp -R stenogram-macos-arm64/skills/stenogram ~/.claude/skills/
```

Скачивай через `curl`, а не браузером: подписи Apple Developer у программы пока нет, и macOS блокирует такие программы, если браузер пометил их как скачанные.

Обновление ставится теми же командами. После него macOS один раз спросит пароль, потому что для Keychain новая версия это новая программа. Запусти `stenogram status` в терминале и выбери «Разрешать всегда».

## Настройка

1. Возьми свои `api_id` и `api_hash` на [my.telegram.org](https://my.telegram.org) → API development tools.
2. Запусти `stenogram login` в терминале. Программа спросит их и покажет QR-код. На телефоне: Telegram → Настройки → Устройства → Подключить устройство. После нового входа все чаты снова закрыты.
3. Открой чаты, с которыми Claude может работать:

   ```bash
   stenogram allow "Алиса" --send      # читать и писать
   stenogram allow "Команда проекта"   # только читать
   ```

4. Добавь правила в `~/.claude/settings.json`, чтобы Claude Code читал без вопросов, а перед отправкой всегда спрашивал:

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

Теперь спроси Claude: «Что мне сегодня писала Алиса?» Все команды покажет `stenogram help`.

## Кто одобряет отправку

**`window`, по умолчанию.** Перед каждым сообщением Stenogram сам открывает окно macOS с чатом и полным текстом. Пока ты не нажмёшь «Отправить», ничего не уйдёт. Это не зависит ни от Claude Code, ни от его настроек, ни от того, что кто-то написал в чате. Вместе с правилом `ask` вопросов будет два. В этом режиме `Bash(stenogram send *)` можно перенести из `ask` в `allow`.

**`claude-code`, для работы с телефона** через Remote Control, когда до окна на Mac не дотянуться. Включается на самом Mac: `stenogram confirm claude-code`. Остаётся только вопрос Claude Code, поэтому правило `ask` обязательно. Это слабее: правило сопоставляет текст команды, а проверить, что тебя спросили, Stenogram не может.

## Как защищён аккаунт

- **По умолчанию закрыто всё.** Claude не видит ни сообщений, ни названий чатов, пока ты не откроешь чат. Для этого нужно нажать кнопку в окне macOS.
- **Секреты лежат в Keychain:** `api_hash`, ключ локальной базы и список открытых чатов. Прежде чем отдать их другой программе, macOS спросит у тебя пароль. В вывод и логи они не попадают.
- **Локальная база зашифрована** и лежит в `~/Library/Application Support/Stenogram`.
- **Чужой текст помечен как данные,** а управляющие символы в нём видны, поэтому сообщение не может притвориться другим.
- **Одобренное сообщение уходит сразу или не уходит совсем.** Если связь пропала или команду остановили, Stenogram отзывает его, а не оставляет в очереди.
- **Чаты остаются непрочитанными,** и в сети ты не появляешься: ведь сам ты в чат не смотрел.

От чего это не защищает: от вредоносной программы, которая уже работает под твоим пользователем, и от того, что Claude сделает с уже прочитанным текстом.

Чтобы отключиться, запусти `stenogram logout` или заверши сеанс «Stenogram CLI» в Telegram → Настройки → Устройства.

## Сборка из исходников и лицензия

Команды сборки есть в [английской версии](README.md#build-from-source). Лицензия: [MIT](LICENSE).
