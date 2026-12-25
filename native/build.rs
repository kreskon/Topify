//! Windows only: the exe's icon (packaging/windows/topify-native.rc). Without it the window and the
//! taskbar show Windows' blank one.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=packaging/windows/topify-native.rc");
        println!("cargo:rerun-if-changed=../assets/icons/icon.ico");
        embed_resource::compile(
            "packaging/windows/topify-native.rc",
            embed_resource::ParamsIncludeDirs(["../assets/icons"]),
        )
        .manifest_optional()
        .unwrap();
    }
}
