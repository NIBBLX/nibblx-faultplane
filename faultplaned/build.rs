use std::env;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let engine_lib_dir = manifest_dir
        .parent()
        .expect("faultplaned must live inside faultplane workspace")
        .join("engine-io")
        .join("build");

    println!("cargo:rustc-link-search=native={}", engine_lib_dir.display());
    println!("cargo:rustc-link-lib=static=faultplane_io");
    println!("cargo:rustc-link-lib=dylib=stdc++");
    println!("cargo:rerun-if-changed=../engine-io/build/libfaultplane_io.a");
}
