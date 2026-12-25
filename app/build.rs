use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/brand/exoalight.ico");
    println!("cargo:rerun-if-changed=windows.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let object = out.join(if msvc { "icon.res" } else { "icon.o" });
    let status = if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&object)
            .arg("windows.rc")
            .status()
    } else {
        let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
        let tool = if cfg!(windows) {
            "windres".into()
        } else {
            format!("{arch}-w64-mingw32-windres")
        };
        Command::new(tool)
            .args(["-i", "windows.rc", "-O", "coff", "-o"])
            .arg(&object)
            .status()
    };
    assert!(status
        .expect("Windows resource compiler required. Use a VS Developer shell or MinGW.")
        .success());
    println!("cargo:rustc-link-arg-bin=exoalight={}", object.display());
}
