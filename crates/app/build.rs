//! Link what the statically linked ONNX Runtime needs beyond what `ort-sys`
//! declares. `ort`'s prebuilt macOS archive (pyke `download-binaries`)
//! carries the CoreML execution provider, and the objects `OrtGetApiBase`
//! pulls in reference `MLModel`, `MLMultiArray` …, while `ort-sys` links only
//! `Foundation` for `*-apple-darwin`. CoreML is a system framework on every
//! macOS, so this adds no file to the app bundle and no rpath.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-lib=framework=CoreML");
    }
}
