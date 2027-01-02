use std::{env, io};

const HAND_CURSORS: &str = r#"
2 CURSOR "assets/hand_grab.cur"
3 CURSOR "assets/hand_grabbing.cur"
"#;

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=i18n.toml");
    println!("cargo::rerun-if-changed=locales");
    println!("cargo::rerun-if-changed=assets/icon.ico");
    println!("cargo::rerun-if-changed=assets/hand_grab.cur");
    println!("cargo::rerun-if-changed=assets/hand_grabbing.cur");
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "Mosa Native")
            .set("FileDescription", "Mosa Native")
            .append_rc_content(HAND_CURSORS)
            .compile()?;
    }
    Ok(())
}
