//! The real Keychain and the real alert window.
#![cfg(target_os = "macos")]

use std::process::{Command, Stdio};
use std::time::Duration;

use stenogram::approval::{Approver, Lang};
use stenogram::error::Kind;
use stenogram::macos::{AlertWindow, Keychain};
use stenogram::vault::VaultStore;

#[test]
fn keychain_item_is_ours_alone() {
    let service = format!("stenogram-test-{}", std::process::id());
    let keychain = Keychain::new(&service);
    assert_eq!(keychain.load().unwrap(), None);
    keychain.save("first").unwrap();
    keychain.save("второй-s3cret").unwrap();
    assert_eq!(keychain.load().unwrap().as_deref(), Some("второй-s3cret"));

    // Another program gets a password prompt instead of the secret. Nobody answers it here.
    let mut other = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-w", "-s", &service])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(5));
    let _ = other.kill();
    let answer = other.wait_with_output().unwrap();
    assert!(answer.stdout.is_empty(), "`security` could read the item without asking");

    keychain.delete().unwrap();
    keychain.delete().unwrap();
    assert_eq!(keychain.load().unwrap(), None);
}

#[test]
fn a_window_that_nobody_answers_is_a_no() {
    let window = AlertWindow { timeout_seconds: 2.0 };
    match window.ask(&Lang::En.send("Test", None, "This is a test")) {
        Ok(approved) => assert!(!approved),
        Err(e) => assert_eq!(e.kind, Kind::Denied),
    }
}
