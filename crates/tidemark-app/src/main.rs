//! Desktop runner for development: `cargo run -p tidemark-app`
//! or `cargo run -p tidemark-app -- --screenshots <dir>`.

#[cfg(not(target_os = "android"))]
fn main() {
    tidemark::desktop_main();
}

#[cfg(target_os = "android")]
fn main() {}
