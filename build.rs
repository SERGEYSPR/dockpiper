use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/docker/volume_reader.c");
    println!("cargo:rerun-if-env-changed=CC");
    let reader = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("volume-reader");
    let status = Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args([
            "-static",
            "-Os",
            "-s",
            "-Wall",
            "-Wextra",
            "src/docker/volume_reader.c",
            "-o",
        ])
        .arg(reader)
        .status()
        .expect("install a C compiler and static libc to build the volume reader");
    assert!(status.success(), "failed to compile volume reader");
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
