fn main() {
    println!("cargo:rerun-if-changed=LoLAutoQueue.manifest");
    if std::env::var("TARGET").is_ok_and(|target| target.ends_with("-windows-msvc")) {
        let root = std::env::var("CARGO_MANIFEST_DIR").expect("Cargo package path");
        println!("cargo:rustc-link-arg-bin=LoLAutoQueue=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=LoLAutoQueue=/MANIFESTINPUT:{root}/LoLAutoQueue.manifest"
        );
        println!("cargo:rustc-link-arg-examples=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-examples=/MANIFESTINPUT:{root}/LoLAutoQueue.manifest");
    }
}
