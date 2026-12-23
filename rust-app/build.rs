use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    const VERSION: &str = "../version.txt";
    for source in [
        VERSION,
        "LoLAutoQueue.manifest",
        "LoLAutoQueue.rc",
        "../assets/icons/app_icon.ico",
    ] {
        println!("cargo:rerun-if-changed={source}");
    }
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo package path"));
    let raw_version = fs::read_to_string(root.join(VERSION)).expect("read version.txt");
    let version = raw_version.trim();
    let parts = number_parts::<3>(version).expect("version.txt must have three u16 components");
    println!("cargo:rustc-env=LOLAQ_VERSION={version}");
    if env::var("TARGET").as_deref() != Ok("x86_64-pc-windows-msvc") {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo build output directory"));
    let [major, minor, patch] = parts;
    fs::write(
        out.join("version.h"),
        format!(
            "#define APP_VERSION_TEXT \"{version}\"\n#define APP_VERSION_NUM {major},{minor},{patch},0\n"
        ),
    )
    .expect("write PE version header");

    let resource = out.join("LoLAutoQueue.res");
    let status = Command::new(resource_compiler())
        .current_dir(&root)
        .arg("/nologo")
        .arg("/I")
        .arg(&out)
        .arg("/fo")
        .arg(&resource)
        .arg("LoLAutoQueue.rc")
        .status()
        .expect("run the Windows SDK resource compiler (rc.exe)");
    assert!(status.success(), "rc.exe failed: {status}");
    println!(
        "cargo:rustc-link-arg-bin=LoLAutoQueue={}",
        resource.display()
    );

    let manifest = root.join("LoLAutoQueue.manifest");
    println!("cargo:rustc-link-arg-bin=LoLAutoQueue=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=LoLAutoQueue=/MANIFESTINPUT:{}",
        manifest.display()
    );
    println!("cargo:rustc-link-arg-examples=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-examples=/MANIFESTINPUT:{}",
        manifest.display()
    );
}

fn number_parts<const N: usize>(text: &str) -> Option<[u16; N]> {
    let parts: Vec<_> = text
        .split('.')
        .map(|part| {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            part.parse().ok()
        })
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn resource_compiler() -> PathBuf {
    for key in ["WindowsSdkDir", "WindowsSDKVersion", "ProgramFiles(x86)"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    if let Some(sdk) = env::var_os("WindowsSdkDir") {
        let bin = Path::new(&sdk).join("bin");
        if let Some(version) = env::var_os("WindowsSDKVersion") {
            let compiler = bin.join(version).join("x64").join("rc.exe");
            if compiler.is_file() {
                return compiler;
            }
        }
        if let Some(compiler) = newest_compiler(&bin) {
            return compiler;
        }
    }
    env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .and_then(|programs| newest_compiler(&programs.join("Windows Kits").join("10").join("bin")))
        .unwrap_or_else(|| PathBuf::from("rc.exe"))
}

fn newest_compiler(bin: &Path) -> Option<PathBuf> {
    fs::read_dir(bin)
        .ok()?
        .filter_map(|directory| {
            let directory = directory.ok()?;
            let version = number_parts::<4>(directory.file_name().to_str()?)?;
            let compiler = directory.path().join("x64").join("rc.exe");
            compiler.is_file().then_some((version, compiler))
        })
        .max_by_key(|(version, _)| *version)
        .map(|(_, compiler)| compiler)
}
