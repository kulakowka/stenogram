//! The real TDLib, up to the point where it would ask who is logging in.
//! No account is involved and no login is attempted.
#![cfg(feature = "tdlib")]

use stenogram::error::Kind;
use stenogram::td::{Client, ffi::TdJson, kind};
use stenogram::telegram::Telegram;
use stenogram::vault::Vault;

fn client() -> Client {
    Client::new(Box::new(TdJson::new()))
}

/// One test, because TDLib allows only one receiving thread per process.
#[test]
fn opens_an_encrypted_database_and_waits_for_login() {
    let directory = std::env::temp_dir().join(format!("stenogram-tdlib-{}", std::process::id()));
    // Not real keys: they are only checked when somebody logs in.
    let vault = Vault::new(1, "0".repeat(32)).unwrap();

    for attempt in ["new database", "same database again"] {
        let (mut telegram, state) = Telegram::open(client(), &vault, &directory).unwrap();
        assert_eq!(kind(&state), "authorizationStateWaitPhoneNumber", "{attempt}");
        // TDLib checks the shape of a request before it checks the login, so 401 means that
        // it understood each of these.
        let codes = [
            telegram.me().err(),
            telegram.chat(1, None).err(),
            telegram.public_chat("test").err(),
            telegram.all_chats().err(),
            telegram.history(1, 10, Some(5)).err(),
            telegram.search(1, "test", 10).err(),
            telegram.message(1, 1).err(),
            telegram.send(1, "test", Some(1)).err(),
        ]
        .map(|e| e.expect("nobody is logged in").code);
        assert_eq!(codes, [Some(401); 8]);
        telegram.client.close();
    }

    // Only the login session: TDLib keeps messages, chats and names in db.sqlite.
    let files: Vec<_> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|f| f.unwrap())
        .filter(|f| f.file_type().unwrap().is_file())
        .map(|f| f.file_name().into_string().unwrap())
        .collect();
    assert_eq!(files, ["td.binlog"]);

    let another_key = Vault::new(1, "0".repeat(32)).unwrap();
    let error = Telegram::open(client(), &another_key, &directory).err().expect("the wrong key");
    assert_eq!(error.kind, Kind::NotLoggedIn);

    std::fs::remove_dir_all(directory).unwrap();
}
