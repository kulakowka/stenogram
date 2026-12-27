//! Links the static TDLib and OpenSSL that scripts/build-tdlib.sh produces.

use std::{env, path::PathBuf};

/// Dependents first: the GNU linker reads static archives in order.
const TDLIB: &[&str] = &[
    "tdjson_static",
    "tdjson_private",
    "tdclient",
    "tdcore",
    "tdcore_part1",
    "tdcore_part2",
    "tdapi",
    "tdmtproto",
    "tde2e",
    "tddb",
    "tdsqlite",
    "tdnet",
    "tdactor",
    "tdutils",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=TDLIB_DIR");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_TDLIB");
    if env::var_os("CARGO_FEATURE_TDLIB").is_none() {
        return;
    }

    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let lib = env::var_os("TDLIB_DIR")
        .map_or_else(|| root.join("vendor/tdlib"), PathBuf::from)
        .join("lib");
    if !lib.join("libtdjson_static.a").exists() {
        eprintln!(
            "TDLib not found in {}. Run scripts/build-tdlib.sh first, \
             or build with --no-default-features.",
            lib.display()
        );
        std::process::exit(1);
    }
    println!("cargo:rerun-if-changed={}", lib.display());
    println!("cargo:rustc-link-search=native={}", lib.display());

    // tdcore and its parts refer to each other, so they are listed twice.
    for name in TDLIB.iter().chain(&["tdcore", "tdcore_part1", "tdcore_part2"]) {
        if lib.join(format!("lib{name}.a")).exists() {
            println!("cargo:rustc-link-lib=static={name}");
        }
    }
    println!("cargo:rustc-link-lib=static=ssl");
    println!("cargo:rustc-link-lib=static=crypto");
    println!("cargo:rustc-link-lib=dylib=z");
    let macos = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    println!("cargo:rustc-link-lib=dylib={}", if macos { "c++" } else { "stdc++" });
}
