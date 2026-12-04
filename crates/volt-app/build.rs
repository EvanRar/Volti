use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let cand = dir.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        let base = Path::new(root);
        let Ok(entries) = std::fs::read_dir(base) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        for dir in versions.into_iter().rev() {
            let cand = dir.join("x64").join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn find_sdk_include_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\Include",
        r"C:\Program Files\Windows Kits\10\Include",
    ] {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            for sub in ["um", "shared", "ucrt"] {
                let p = latest.join(sub);
                if p.is_dir() {
                    dirs.push(p);
                }
            }
            break;
        }
    }
    dirs
}

fn main() {
    println!("cargo:rerun-if-changed=volti.rc");
    println!("cargo:rerun-if-changed=volti.manifest");
    println!("cargo:rerun-if-changed=../../assets/volti.ico");

    let Some(rc) = find_rc_exe() else {
        println!("cargo:warning=rc.exe not found; skipping Windows icon/version resource");
        return;
    };

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("volti.res");

    let mut cmd = Command::new(&rc);
    cmd.arg("/nologo");
    for inc in find_sdk_include_dirs() {
        cmd.arg("/I").arg(inc);
    }
    cmd.arg("/fo").arg(&res_path).arg("volti.rc");

    let status = cmd.status().expect("failed to execute rc.exe");
    assert!(status.success(), "rc.exe failed to compile volti.rc");

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}
