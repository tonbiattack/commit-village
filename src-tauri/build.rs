fn main() {
    tauri_build::build();

    // The MVP links against the SQLite that ships with Windows (winsqlite3.dll).
    // It is a supported system component on Windows 10/11, keeps the installer
    // small, and avoids compiling a bundled copy of SQLite.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Some(dir) = windows_sdk_sqlite_lib_dir() {
            println!("cargo:rustc-link-search=native={}", dir.display());
        }
        println!("cargo:rustc-link-lib=dylib=winsqlite3");
    }
}

/// Find the Windows SDK directory that contains `winsqlite3.lib`.
fn windows_sdk_sqlite_lib_dir() -> Option<std::path::PathBuf> {
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };

    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("WindowsSdkDir") {
        roots.push(dir.into());
    }
    if let Ok(pf) = std::env::var("ProgramFiles(x86)") {
        roots.push(std::path::Path::new(&pf).join("Windows Kits").join("10"));
    }

    for root in roots {
        let lib_root = root.join("Lib");
        let Ok(entries) = std::fs::read_dir(&lib_root) else {
            continue;
        };
        let mut versions: Vec<std::path::PathBuf> =
            entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        versions.sort();
        for version in versions.iter().rev() {
            let candidate = version.join("um").join(arch);
            if candidate.join("winsqlite3.lib").exists() {
                return Some(candidate);
            }
        }
    }
    None
}
