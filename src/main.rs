#![forbid(unsafe_code)]

#[cfg(feature = "ui")]
fn main() {
    dockpiper::app::run();
}

#[cfg(not(feature = "ui"))]
fn main() {
    eprintln!("The desktop UI requires GTK4 and libadwaita. Run: cargo run --features ui");
}
