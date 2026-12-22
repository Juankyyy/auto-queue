#[cfg(windows)]
#[path = "../src/ui/instance.rs"]
mod instance;

#[cfg(windows)]
#[path = "probe/window.rs"]
mod window;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    window::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The FastFrame desktop probe requires Windows.");
}
