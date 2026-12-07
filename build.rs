//! Bettet unter Windows das VisiCutR-Symbol in die Programmdatei ein; der
//! Explorer und die Taskleiste zeigen es dann.

fn main() {
    let icon = "resources/icon/VisiCutR.ico";
    println!("cargo:rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Der Hauptthread hat unter Windows nur 1 MB Stack (Linux und macOS
        // 8 MB). usvg geht <use>-Ketten rekursiv durch, bis zu seinem
        // Knotenlimit; schon 300 Glieder brauchen mehr als 1 MB. Gerendert
        // wird auch im Hauptthread (Öffnen, Import). Geprüft in
        // tests/windows_stack.rs.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:16777216");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,16777216");
        }
        #[cfg(windows)]
        {
            let mut resource = winresource::WindowsResource::new();
            resource.set_icon(icon);
            resource.set("ProductName", "VisiCutR");
            resource.set("FileDescription", "VisiCutR");
            resource
                .compile()
                .expect("Windows-Ressourcen (VisiCut.ico) nicht eingebettet");
        }
    }
}
