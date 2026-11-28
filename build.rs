use std::env;
use std::fs;
use std::path::PathBuf;

const ICON: &str = "assets/icon/ohvolumemixer.ico";

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("out dir"));
    let version = env::var("CARGO_PKG_VERSION").expect("version");
    let numbers: Vec<String> = version
        .split('.')
        .map(|part| part.parse::<u16>().unwrap_or(0).to_string())
        .chain(std::iter::repeat("0".to_string()))
        .take(4)
        .collect();
    let numeric = numbers.join(",");
    let icon = manifest
        .join(ICON)
        .display()
        .to_string()
        .replace('\\', "\\\\");

    let script = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "OhVolumeMixer"
      VALUE "ProductName", "OhVolumeMixer"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "InternalName", "ohvolumemixer"
      VALUE "OriginalFilename", "ohvolumemixer.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = out.join("app.rc");
    fs::write(&path, script).expect("write resource script");
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_optional()
        .expect("compile resources");
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=build.rs");
}
