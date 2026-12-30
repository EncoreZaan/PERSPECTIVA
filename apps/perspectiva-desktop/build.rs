//! The icon and the version Windows shows for the program.

fn main() {
    println!("cargo:rerun-if-changed=assets/perspectiva.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/perspectiva.ico")
        .set("ProductName", "PERSPECTIVA")
        .set("FileDescription", "PERSPECTIVA")
        .set("LegalCopyright", "PERSPECTIVA");
    // Without the Windows SDK the program is the same, with a plain icon.
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
