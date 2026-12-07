use std::fs;
use std::path::Path;

fn main() {
    let env_path = Path::new("../.env");
    println!("cargo:rerun-if-changed=../.env");
    println!("cargo:rerun-if-env-changed=HERMIT_SUPABASE_URL");
    println!("cargo:rerun-if-env-changed=HERMIT_SUPABASE_ANON_KEY");

    if let Ok(contents) = fs::read_to_string(env_path) {
        for raw_line in contents.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, val)) = line.split_once('=') {
                let key = key.trim();
                let val = val.trim().trim_matches('"').trim_matches('\'');
                if matches!(key, "HERMIT_SUPABASE_URL" | "HERMIT_SUPABASE_ANON_KEY")
                    && std::env::var_os(key).is_none()
                    && !val.is_empty()
                {
                    println!("cargo:rustc-env={key}={val}");
                }
            }
        }
    }
}
