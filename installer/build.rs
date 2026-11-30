fn main() {
    println!("cargo:rerun-if-env-changed=ZANRYO_PACKAGE_MANIFEST");
    let manifest = std::env::var("ZANRYO_PACKAGE_MANIFEST")
        .map(|path| {
            println!("cargo:rerun-if-changed={path}");
            std::fs::read_to_string(path).expect("read distribution manifest")
        })
        .unwrap_or_else(|_| "null".into());
    std::fs::write(
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("package.json"),
        manifest,
    )
    .unwrap();
}
