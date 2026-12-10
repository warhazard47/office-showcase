use sc_schema::{default_catalog_2026_11, generate_json_schemas, validate_manifest_str, Catalog};
use std::env;
use std::fs;
use std::path::Path;
use std::process;

fn print_usage() {
    eprintln!(
        "sc-cli — Showcase Platform v1.1 Validator & Schema CLI\n\
         \n\
         Penggunaan:\n\
           sc-cli validate <manifest.json> [--catalog <catalog.json>]\n\
           sc-cli schema <output_dir>\n\
           sc-cli catalog\n"
    );
}

fn cmd_validate(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Error: path file manifest harus diberikan.");
        print_usage();
        return 2;
    }

    let manifest_path = &args[0];
    let mut catalog_path: Option<&str> = None;

    let mut i = 1;
    while i < args.len() {
        if args[i] == "--catalog" && i + 1 < args.len() {
            catalog_path = Some(&args[i + 1]);
            i += 2;
        } else {
            eprintln!("Error: argumen tidak dikenal '{}'", args[i]);
            return 2;
        }
    }

    let catalog: Catalog = match catalog_path {
        Some(path) => {
            let raw = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Gagal membaca catalog '{}': {}", path, e);
                    return 1;
                }
            };
            match serde_json::from_str(&raw) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("Catalog '{}' tidak valid: {}", path, e);
                    return 1;
                }
            }
        }
        None => default_catalog_2026_11(),
    };

    let raw_manifest = match fs::read_to_string(manifest_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Gagal membaca manifest '{}': {}", manifest_path, e);
            return 1;
        }
    };

    match validate_manifest_str(&raw_manifest, &catalog) {
        Ok(m) => {
            println!(
                "VALID: '{}' (id='{}', kind={:?}, ports={}, catalog='{}')",
                manifest_path,
                m.id,
                m.kind,
                m.ports.len(),
                m.catalog
            );
            0
        }
        Err(errs) => {
            eprintln!("INVALID: '{}' gagal validasi ({} error):", manifest_path, errs.len());
            for err in errs {
                eprintln!("  - {}", err);
            }
            1
        }
    }
}

fn cmd_schema(args: &[String]) -> i32 {
    let out_dir = args.first().map(String::as_str).unwrap_or("schemas");
    if let Err(e) = fs::create_dir_all(out_dir) {
        eprintln!("Gagal membuat direktori '{}': {}", out_dir, e);
        return 1;
    }

    let (manifest_s, catalog_s, scene_s) = match generate_json_schemas() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Gagal generate JSON schema: {}", e);
            return 1;
        }
    };

    let files = [
        ("manifest.schema.json", manifest_s),
        ("catalog.schema.json", catalog_s),
        ("scene.schema.json", scene_s),
    ];

    for (name, content) in files {
        let p = Path::new(out_dir).join(name);
        if let Err(e) = fs::write(&p, content) {
            eprintln!("Gagal menulis '{}': {}", p.display(), e);
            return 1;
        }
        println!("Generated {}", p.display());
    }
    0
}

fn cmd_catalog() -> i32 {
    let cat = default_catalog_2026_11();
    match serde_json::to_string_pretty(&cat) {
        Ok(s) => {
            println!("{}", s);
            0
        }
        Err(e) => {
            eprintln!("Gagal serialize catalog: {}", e);
            1
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        process::exit(2);
    }

    let code = match args[0].as_str() {
        "validate" => cmd_validate(&args[1..]),
        "schema" => cmd_schema(&args[1..]),
        "catalog" => cmd_catalog(),
        "-h" | "--help" | "help" => {
            print_usage();
            0
        }
        other => {
            eprintln!("Subcommand tidak dikenal: '{}'", other);
            print_usage();
            2
        }
    };
    process::exit(code);
}
