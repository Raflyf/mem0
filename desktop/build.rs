use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=../packaging/assets/mem0.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let pkg_version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION is set by Cargo");
    let mut parts: Vec<u16> = pkg_version
        .split('.')
        .map(|p| p.parse::<u16>().unwrap_or(0))
        .collect();
    while parts.len() < 4 {
        parts.push(0);
    }
    let version_csv = format!("{},{},{},{}", parts[0], parts[1], parts[2], parts[3]);
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon = manifest_dir
        .join("..")
        .join("packaging")
        .join("assets")
        .join("mem0.ico")
        .canonicalize()
        .expect("packaging/assets/mem0.ico must exist (run packaging/assets/make_icon.py)");
    let icon_path = icon
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");

    // The build script embeds the icon and version block so Explorer, Task
    // Manager and Add/Remove Programs read the branded icon from the binary.
    let rc = format!(
        r#"LANGUAGE 9, 1
1 ICON "{icon}"

1 VERSIONINFO
 FILEVERSION {ver}
 PRODUCTVERSION {ver}
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE 0x1L
 FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "Raflyf"
            VALUE "FileDescription", "Mem0 Monitor"
            VALUE "FileVersion", "{pkg}"
            VALUE "InternalName", "mem0-monitor"
            VALUE "LegalCopyright", "Copyright (C) 2026 Raflyf"
            VALUE "OriginalFilename", "mem0-monitor.exe"
            VALUE "ProductName", "Mem0 Monitor"
            VALUE "ProductVersion", "{pkg}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#,
        icon = icon_path,
        ver = version_csv,
        pkg = pkg_version,
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("mem0.rc");
    fs::write(&rc_path, rc).expect("write generated resource script");
    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_optional()
        .expect("compile Windows icon/version resource");
}
