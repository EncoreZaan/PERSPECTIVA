//! The icon, the version and the rights Windows shows for the installer.

fn main() {
    println!("cargo:rerun-if-changed=../perspectiva-desktop/assets/perspectiva.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../perspectiva-desktop/assets/perspectiva.ico")
        .set("ProductName", "PERSPECTIVA")
        .set("FileDescription", "Installation de PERSPECTIVA")
        .set("LegalCopyright", "PERSPECTIVA")
        // Everything goes in the person's own folders: Windows must not ask for an administrator.
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings><longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware></windowsSettings>
  </application>
</assembly>"#,
        );
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
