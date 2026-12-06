use std::env;
use std::path::Path;

#[path = "src/convert_mainline_beta_namespace_config.rs"]
mod convert;

fn main() {
    let json_path = String::from("../aconfig/config/mainline_beta_namespaces.json");
    println!("cargo:rerun-if-changed={}", json_path);
    println!("cargo:rerun-if-changed=templates/mainline_beta_namespace_config.rs.template");

    let out_dir = env::var_os("OUT_DIR").unwrap();
    let dest_path = Path::new(&out_dir).join("mainline_beta_namespace_config.rs");
    let dest_path_str = dest_path.to_string_lossy().to_string();

    let config = convert::Config::from_json_file(&json_path).expect("Failed to parse json");
    config.to_rust_file(&dest_path_str, true).expect("Failed to write rust file");
}
