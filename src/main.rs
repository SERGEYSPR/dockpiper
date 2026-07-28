#![forbid(unsafe_code)]

#[cfg(feature = "ui")]
fn main() {
    native_docker_desktop::app::run();
}

#[cfg(not(feature = "ui"))]
fn main() {
    eprintln!("The desktop UI requires GTK4 and libadwaita. Run: cargo run --features ui");
}
