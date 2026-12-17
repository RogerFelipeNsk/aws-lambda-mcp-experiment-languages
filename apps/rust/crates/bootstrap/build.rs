// Captura a versão do rustc e do rmcp (do Cargo.lock) para `runtime_info`.
use std::process::Command;

fn main() {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let v = Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.split_whitespace().nth(1).map(str::to_owned))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=RUSTC_VERSION=rustc{v}");

    let lock = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock");
    println!("cargo:rerun-if-changed={lock}");
    let rmcp = std::fs::read_to_string(lock)
        .ok()
        .and_then(|s| {
            let mut it = s.lines();
            while let Some(l) = it.next() {
                if l.trim() == "name = \"rmcp\"" {
                    return it
                        .next()
                        .and_then(|v| v.split('"').nth(1).map(str::to_owned));
                }
            }
            None
        })
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=RMCP_VERSION={rmcp}");
}
