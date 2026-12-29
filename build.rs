// The manifest is required: without the Windows 8+ `supportedOS` entries the
// system refuses per-pixel transparency for child windows (our taskbar widget).
const MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
  </windowsSettings></application>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
</assembly>"#;

/// `name` from [package.metadata], or the version itself.
fn shown_version() -> String {
    let manifest = std::fs::read_to_string("Cargo.toml").unwrap();
    let metadata = manifest.split("[package.metadata]").nth(1).unwrap_or("");
    let section = metadata.split("\n[").next().unwrap_or("");
    let name = section.lines().find_map(|l| l.strip_prefix("name = ")).map(|v| v.trim().trim_matches('"'));
    name.map_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap(), str::to_string)
}

fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    let shown = shown_version();
    println!("cargo:rustc-env=SVITLO_NAME={shown}");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/svitlo.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/svitlo.ico")
        .set_manifest(MANIFEST)
        .set("FileDescription", "Svitlo")
        .set("ProductName", "Svitlo")
        .set("FileVersion", &shown)
        .set("ProductVersion", &shown)
        .compile()
        .expect("embedding the icon and manifest failed");

    // Some MinGW builds link a default manifest of their own, and Windows would pick
    // that one. An empty COFF object found first by gcc (-B) takes its place.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let dir = std::env::var("OUT_DIR").unwrap();
        let mut empty = [0u8; 20];
        empty[..2].copy_from_slice(&0x8664u16.to_le_bytes());
        std::fs::write(format!("{dir}/default-manifest.o"), empty).unwrap();
        println!("cargo:rustc-link-arg=-B{dir}");
    }
}
