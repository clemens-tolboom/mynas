use std::path::Path;

fn main() {
    if std::env::var_os("CARGO_FEATURE_LIBRCLONE").is_none() {
        return;
    }
    let host = match std::env::var("TARGET").unwrap().as_str() {
        "aarch64-apple-darwin" => "darwin-arm64",
        "x86_64-unknown-linux-gnu" => "linux-amd64",
        target => panic!("unsupported librclone target: {target}"),
    };
    let version = include_str!("librclone.version").trim();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scratch/rust")
        .join(version)
        .join(host);
    let archive = dir.join("librclone.a");
    let hook = dir.join("logging.go");
    assert!(
        archive.is_file()
            && std::fs::read(&hook).is_ok_and(|src| src == include_bytes!("librclone/logging.go")),
        "run `pixi run build-librclone` first"
    );
    println!("cargo::rerun-if-changed=librclone/logging.go");
    println!("cargo::rerun-if-changed={}", hook.display());
    println!("cargo::rerun-if-changed=librclone.version");
    println!("cargo::rerun-if-changed={}", archive.display());
    println!("cargo::rustc-link-search=native={}", dir.display());
    println!("cargo::rustc-link-lib=static=rclone");
    if host == "darwin-arm64" {
        println!("cargo::rustc-link-lib=framework=CoreFoundation");
        println!("cargo::rustc-link-lib=framework=Security");
        println!("cargo::rustc-link-lib=resolv");
    }
}
