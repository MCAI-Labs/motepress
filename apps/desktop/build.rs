fn main() {
    slint_build::compile("ui.slint").expect("compile desktop UI");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let obj = format!("{out}/notifications.o");
    let target = std::env::var("TARGET").unwrap();
    println!("cargo:rerun-if-changed=macos/notifications.m");
    assert!(
        std::process::Command::new("clang")
            .args([
                "-target",
                &target,
                "-fobjc-arc",
                "-fblocks",
                "-c",
                "macos/notifications.m",
                "-o",
                &obj
            ])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={obj}");
    println!("cargo:rustc-link-lib=framework=UserNotifications");
    println!("cargo:rustc-link-lib=framework=Foundation");
}
