//! Hook + local storage of screen 02 (Custom Key). `submit` queues the `0x11` + `0x27` tables on
//! the device service (dry-run unless `EK375_DRY_RUN=0`). Profiles are JSON files under
//! `%APPDATA%\ek375\keymaps\<name>.json` (export copies to `export\`, import reads `import\`).
use ek375::keymap_table::{self, Profile, Request};
use std::fs;
use std::path::PathBuf;

pub fn submit(req: &Request) {
    if crate::live::send(crate::live::DeviceCmd::KeyMap(req.clone())).is_none() {
        eprintln!("[keymap] no device service: UI only");
    }
}

fn root() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("ek375").join("keymaps")
}

pub fn clean(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\' | '/' | ':' | '*' | '?' | '<' | '>' | '|')).collect();
    let n = n.trim().to_owned();
    if n.is_empty() { "Profile".to_owned() } else { n }
}

fn file(name: &str) -> PathBuf {
    root().join(format!("{}.json", clean(name)))
}

pub fn list() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(root())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    v.sort();
    v
}

pub fn load(name: &str) -> Option<Profile> {
    keymap_table::parse(&fs::read_to_string(file(name)).ok()?)
}

pub fn save(p: &Profile) {
    let _ = fs::create_dir_all(root());
    let mut p = p.clone();
    p.name = clean(&p.name);
    if let Err(e) = fs::write(file(&p.name), keymap_table::serialize(&p)) {
        eprintln!("[keymap] save {}: {e}", p.name);
    }
}

pub fn delete(name: &str) {
    let _ = fs::remove_file(file(name));
}

/// Rename; `None` if the target exists or the old file cannot be read.
pub fn rename(old: &str, new: &str) -> Option<String> {
    let new = clean(new);
    if new == old {
        return Some(new);
    }
    if file(&new).exists() {
        return None;
    }
    let mut p = load(old)?;
    p.name = new.clone();
    save(&p);
    delete(old);
    Some(new)
}

pub fn fresh_name() -> String {
    let have = list();
    (1..).map(|n| format!("Profile {n}")).find(|n| !have.contains(n)).unwrap()
}

pub fn export(p: &Profile) -> PathBuf {
    let dir = root().join("export");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.json", clean(&p.name)));
    if let Err(e) = fs::write(&path, keymap_table::serialize(p)) {
        eprintln!("[keymap] export {}: {e}", p.name);
    }
    path
}

/// Imports every valid `*.json` of `import\` (invalid files are skipped, never half-loaded).
pub fn import_all() -> Vec<String> {
    let mut out = Vec::new();
    for e in fs::read_dir(root().join("import")).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x == "json") {
            if let Some(mut p) = fs::read_to_string(e.path()).ok().and_then(|t| keymap_table::parse(&t)) {
                let have = list();
                let base = clean(&p.name);
                let mut n = base.clone();
                let mut k = 2;
                while have.contains(&n) {
                    n = format!("{base} ({k})");
                    k += 1;
                }
                p.name = n.clone();
                save(&p);
                out.push(n);
            }
        }
    }
    out
}
