#[cfg(target_os = "macos")]
fn main() {
    use stenogram::approval::{Approver, Lang};
    use stenogram::macos::{AlertWindow, Keychain};
    use stenogram::vault::VaultStore;
    let mode = std::env::args().nth(1).unwrap();
    let text = match mode.as_str() {
        "keychain-save" => return Keychain::new("window-check").save("s3cret").unwrap(),
        "keychain-load" => return println!("{:?}", Keychain::new("window-check").load()),
        "short" => "Буду в 7, купи хлеба".to_owned(),
        "lines" => (1..=25).map(|n| format!("Строка номер {n}")).collect::<Vec<_>>().join("\n"),
        _ => "Это длинное сообщение, которое должно быть видно целиком. ".repeat(26).chars().take(1494).collect::<String>() + "КОНЕЦ.",
    };
    let window = AlertWindow { timeout_seconds: 8.0 };
    println!("{:?}", window.ask(&Lang::Ru.send("Команда проекта", None, &text)));
}
#[cfg(not(target_os = "macos"))]
fn main() {}
