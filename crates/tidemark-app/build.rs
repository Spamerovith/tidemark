// Rebuild when the CI build number changes (it is part of the shown version).
fn main() {
    println!("cargo:rerun-if-env-changed=TIDEMARK_VERSION_CODE");
}
