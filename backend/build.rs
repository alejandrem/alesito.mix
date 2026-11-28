use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let migrations_dir = manifest_dir.join("migrations");
    println!("cargo:rerun-if-changed={}", migrations_dir.display());

    let mut entries: Vec<PathBuf> = fs::read_dir(&migrations_dir)
        .expect("leer migrations/")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("sql"))
        .collect();
    entries.sort();

    let mut out = String::from("const MIGRATIONS: &[(&str, &str)] = &[\n");
    for path in entries {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("nombre migration");
        let full = path.to_string_lossy().replace('\\', "/");
        out.push_str(&format!("    (\"{name}\", include_str!(\"{full}\")),\n"));
        println!("cargo:rerun-if-changed={}", path.display());
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("migrations.rs"), out).expect("escribir migrations.rs");
}
