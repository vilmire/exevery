use std::{env, fs, path::PathBuf};

// Only files shipped in the source tree may supply download metadata.
// Community scanners have a separate, per-installation execution context.
fn sources(folder: &str, profiles: bool) -> String {
    println!("cargo:rerun-if-changed={folder}");
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder).expect("launcher directory") {
        let entry = entry.expect("launcher entry");
        let path = entry.path();
        let file = if profiles && path.is_dir() {
            path.join("install.luau")
        } else if !profiles && path.extension().is_some_and(|ext| ext == "luau") {
            path.clone()
        } else {
            continue;
        };
        if !file.is_file() {
            continue;
        }
        let id = path.file_stem().unwrap().to_str().unwrap();
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        );
        let file = file.to_str().unwrap();
        entries.push(format!(
            "({id:?},include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/\",{file:?})))"
        ));
    }
    entries.sort();
    format!("&[{}]", entries.join(",\n"))
}

// The script each launcher's recipe carries to list its games.
fn libraries() -> String {
    let mut entries = Vec::new();
    for (folder, profiles) in [
        ("../apps/web-ui/src/community/launchers/library", false),
        ("../profiles", true),
    ] {
        println!("cargo:rerun-if-changed={folder}");
        for entry in fs::read_dir(folder).expect("launcher directory") {
            let path = entry.expect("launcher entry").path();
            let file = if profiles {
                path.join("library.luau")
            } else {
                path.clone()
            };
            if !file.is_file() {
                continue;
            }
            let id = path.file_stem().unwrap().to_str().unwrap();
            let file = file.to_str().unwrap();
            entries.push(format!(
                "({id:?},include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/\",{file:?})))"
            ));
        }
    }
    entries.sort();
    format!("&[{}]", entries.join(",\n"))
}

fn main() {
    let dir = "src/container/launcher_recipes";
    println!("cargo:rerun-if-changed={dir}");
    let mut recipes = String::new();
    for id in fs::read_to_string(format!("{dir}/order.txt"))
        .unwrap()
        .lines()
    {
        let source = fs::read_to_string(format!("{dir}/{id}.luau")).unwrap();
        recipes.push_str(&format!("({id:?},{source:?}),\n"));
    }
    let clients = sources("../apps/web-ui/src/community/launchers", false);
    let profiles = sources("../profiles", true);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("launchers.rs");
    fs::write(
        out,
        format!(
            "pub(crate) const RECIPES:&[(&str,&str)]=&[{recipes}];\nconst SOURCES:&[(&str,&str)]={clients};\nconst PROFILES:&[(&str,&str)]={profiles};\nconst LIBRARIES:&[(&str,&str)]={};",
            libraries()
        ),
    )
    .unwrap();
}
