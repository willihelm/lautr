//! The icon of the program on Windows. Without a resource compiler (`llvm-rc` on a Mac) it is built without one.
fn main() {
    println!("cargo:rerun-if-changed=windows");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Err(e) = embed_resource::compile("windows/app.rc", embed_resource::NONE).manifest_optional()
    {
        println!("cargo:warning=no icon: {e}");
    }
}
