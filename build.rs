use std::process::Command;
fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    let obj = format!("{out}/app.res.o");
    let st = Command::new("x86_64-w64-mingw32-windres")
        .args(["app.rc", "-O", "coff", "-o", &obj])
        .status()
        .expect("windres");
    assert!(st.success());
    println!("cargo:rustc-link-arg-bins={obj}");
    // a roomy stack for the window thread (8 MB instead of 1 MB)
    println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
}
