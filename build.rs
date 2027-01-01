//! Embeds the Windows icon and version resource into the executables with
//! windres from the GNU toolchain (no MSVC, no admin). Without this the
//! GNU-linked exe has no resource section and Explorer / the taskbar show the
//! generic application icon.

use std::path::{Path, PathBuf};
use std::process::Command;

fn find_windres() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("WINDRES") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let exe = if cfg!(windows) { "windres.exe" } else { "windres" };
    let ok = Command::new(exe)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        return Some(PathBuf::from(exe));
    }
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(tmp) = std::env::var("TEMP") {
        cands.push(Path::new(&tmp).join("opencode").join("msys_bu").join("mingw64").join("bin").join("windres.exe"));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        cands.push(Path::new(&profile).join(".cargo").join("bin").join("windres.exe"));
    }
    if let Ok(rustc) = std::env::var("RUSTC") {
        if let Some(tc) = PathBuf::from(rustc).parent().and_then(|p| p.parent()).map(|p| p.to_path_buf()) {
            let gnu = tc.join("lib").join("rustlib").join("x86_64-pc-windows-gnu").join("bin");
            cands.push(gnu.join("windres.exe"));
            cands.push(gnu.join("self-contained").join("windres.exe"));
            cands.push(tc.join("bin").join("windres.exe"));
        }
    }
    cands.into_iter().find(|c| c.is_file())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // windres output is linked through the GNU driver; MSVC builds are skipped.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        return;
    }
    let Some(windres) = find_windres() else {
        println!("cargo:warning=windres nao encontrado; o exe ficara sem icone embutido");
        return;
    };
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_src = manifest.join("assets").join("icon.ico");
    let ico_dst = out.join("fedra_icon.ico");
    if let Err(e) = std::fs::copy(&ico_src, &ico_dst) {
        println!("cargo:warning=falha ao copiar icon.ico: {e}");
        return;
    }
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let nums: Vec<u32> = ver
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    let a = nums.first().copied().unwrap_or(0);
    let b = nums.get(1).copied().unwrap_or(0);
    let c = nums.get(2).copied().unwrap_or(0);
    let d = nums.get(3).copied().unwrap_or(0);
    let rc = format!(
        "1 ICON \"fedra_icon.ico\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {a},{b},{c},{d}\n\
         PRODUCTVERSION {a},{b},{c},{d}\n\
         FILEFLAGSMASK 0x3fL\n\
         FILEFLAGS 0x0L\n\
         FILEOS 0x40004L\n\
         FILETYPE 0x1L\n\
         FILESUBTYPE 0x0L\n\
         BEGIN\n\
         \x20 BLOCK \"StringFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   BLOCK \"040904b0\"\n\
         \x20   BEGIN\n\
         \x20     VALUE \"CompanyName\", \"escautis\"\n\
         \x20     VALUE \"FileDescription\", \"Fedra Music\"\n\
         \x20     VALUE \"FileVersion\", \"{ver}\"\n\
         \x20     VALUE \"InternalName\", \"FedraMusic\"\n\
         \x20     VALUE \"LegalCopyright\", \"MIT License\"\n\
         \x20     VALUE \"OriginalFilename\", \"FedraMusic.exe\"\n\
         \x20     VALUE \"ProductName\", \"Fedra Music\"\n\
         \x20     VALUE \"ProductVersion\", \"{ver}\"\n\
         \x20   END\n\
         \x20 END\n\
         \x20 BLOCK \"VarFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   VALUE \"Translation\", 0x0409, 1200\n\
         \x20 END\n\
         END\n"
    );
    std::fs::write(out.join("fedra_icon.rc"), rc).expect("write rc");
    // windres shells out to a C preprocessor ("gcc") that this GNU toolchain
    // does not ship. The RC above has no macros, so a tiny Rust helper that
    // echoes the file to stdout is enough; compile it with the active rustc.
    let pre_rs = out.join("rc_pre.rs");
    let pre_exe = out.join("rc_pre.exe");
    const PRE_SRC: &str = r#"use std::io::Write;
fn main() {
    let mut file = None;
    for a in std::env::args().skip(1) {
        if !a.starts_with('-') && std::path::Path::new(&a).is_file() {
            file = Some(a);
        }
    }
    let Some(f) = file else { std::process::exit(2) };
    let data = std::fs::read(&f).unwrap_or_default();
    let _ = std::io::stdout().write_all(&data);
}
"#;
    std::fs::write(&pre_rs, PRE_SRC).expect("write rc_pre.rs");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let compiled = Command::new(&rustc)
        .args(["--edition=2021", "-O", "--crate-name", "rc_pre", "--crate-type", "bin"])
        .arg(&pre_rs)
        .arg("-o")
        .arg(&pre_exe)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let obj = out.join("fedra_icon.o");
    let status = match compiled {
        Ok(s) if s.success() => Command::new(&windres)
            .current_dir(&out)
            .arg("--preprocessor")
            .arg(&pre_exe)
            .args(["-O", "coff", "-i", "fedra_icon.rc", "-o", "fedra_icon.o"])
            .status(),
        Ok(s) => panic!("nao foi possivel compilar o preprocessador de icone ({s})"),
        Err(e) => panic!("nao foi possivel executar rustc ({rustc}): {e}"),
    };
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", obj.display());
        }
        Ok(s) => panic!("windres falhou ao compilar o recurso de icone ({s})"),
        Err(e) => panic!("nao foi possivel executar windres ({}): {e}", windres.display()),
    }
}
