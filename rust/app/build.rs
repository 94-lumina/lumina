fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    // Overlay programs leave alone an exe that exports this (lumina-overlay).
    println!("cargo:rustc-link-arg-bins=/EXPORT:RTSSHooksCompatibility,DATA");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("icons/icon.ico")
        .set("ProductName", "Lumina")
        .set("FileDescription", "Lumina")
        .set_manifest(MANIFEST);
    if let Err(error) = resource.compile() {
        panic!("the icon and manifest: {error}");
    }
}

/// The newer common controls, which the tray menu needs, and sharp text on scaled screens.
const MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;
