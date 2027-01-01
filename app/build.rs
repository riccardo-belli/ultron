fn main() {
    // Lo schermo si conta in pixel veri, anche quando la sua scala cambia mentre Ultron è acceso. Il resto è
    // quello che Tauri mette da solo.
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("ultron.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("le risorse dell'app");
    println!("cargo:rerun-if-changed=ultron.manifest");
}
