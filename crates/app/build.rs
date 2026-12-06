//! Release executables carry the verified compressed model so first launch also
//! works offline. Assemble the bytes directly to keep them out of LLVM's IR.
use sha2::{Digest, Sha256};
use std::{env, fs, io, path::PathBuf, process::Command};

mod asset {
    include!("src/model_asset.rs");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/model_asset.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let binding = out.join("bundled_model.rs");
    if env::var("PROFILE")? != "release" {
        fs::write(binding, "pub const BUNDLED: &[u8] = &[];")?;
        return Ok(());
    }
    let archive = out.join("parakeet.tar.gz");
    if !archive.exists() {
        let tmp = out.join("download.tmp");
        let status = Command::new("curl")
            .args([
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--retry",
                "3",
                "--output",
            ])
            .arg(&tmp)
            .arg(asset::URL)
            .status()?;
        if !status.success() {
            return Err("cannot download bundled Parakeet model".into());
        }
        fs::rename(tmp, &archive)?;
    }
    let mut sha = Sha256::new();
    let size = io::copy(&mut fs::File::open(&archive)?, &mut sha)?;
    if format!("{:x}", sha.finalize()) != asset::HASH {
        fs::remove_file(archive)?;
        return Err("bundled Parakeet checksum mismatch".into());
    }
    let mac = env::var("CARGO_CFG_TARGET_OS")? == "macos";
    let (section, symbol) = if mac {
        (".section __TEXT,__const", "_cantrip_model_archive")
    } else {
        (".section .rodata", "cantrip_model_archive")
    };
    let asm = out.join("model.S");
    fs::write(
        &asm,
        format!("{section}\n.global {symbol}\n{symbol}:\n.incbin \"parakeet.tar.gz\"\n"),
    )?;
    cc::Build::new()
        .file(asm)
        .include(&out)
        .compile("cantrip_model");
    fs::write(binding,format!("unsafe extern \"C\" {{static cantrip_model_archive: [u8; {size}];}}\n// SAFETY: the verified immutable assembly object contains exactly {size} bytes.\npub static BUNDLED: &[u8] = unsafe {{ &cantrip_model_archive }};"))?;
    Ok(())
}
