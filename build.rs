use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var_os("CARGO_FEATURE_UI").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=data/icons");
    println!("cargo:rerun-if-changed=data/icons.gresource.xml");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icons.gresource");
    let status = Command::new("glib-compile-resources")
        .args(["--sourcedir=data", "data/icons.gresource.xml", "--target"])
        .arg(output)
        .status()
        .expect("install GLib development tools to compile GTK icons");
    assert!(status.success(), "failed to compile GTK icons");
}
