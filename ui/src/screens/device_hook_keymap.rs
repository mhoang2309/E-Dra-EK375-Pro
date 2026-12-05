//! Hook + local storage of screen 02 (Custom Key). `submit` queues the `0x11` + `0x27` tables on
//! the device service (dry-run unless `EK375_DRY_RUN=0`). Profiles are JSON files under
//! `%APPDATA%\ek375\keymaps\<name>.json` (export copies to `export\`, import reads `import\`).
use ek375::keymap_table::{self, Profile, Request};
use std::fs;
use std::path::{Path, PathBuf};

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

fn file_in(root: &Path, name: &str) -> PathBuf {
    root.join(format!("{}.json", clean(name)))
}

fn file(name: &str) -> PathBuf {
    file_in(&root(), name)
}

fn list_in(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    v.sort();
    v
}

pub fn list() -> Vec<String> {
    list_in(&root())
}

pub fn load(name: &str) -> Option<Profile> {
    keymap_table::parse(&fs::read_to_string(file(name)).ok()?)
}

fn save_in(root: &Path, p: &Profile) {
    let _ = fs::create_dir_all(root);
    let mut p = p.clone();
    p.name = clean(&p.name);
    if let Err(e) = fs::write(file_in(root, &p.name), keymap_table::serialize(&p)) {
        eprintln!("[keymap] save {}: {e}", p.name);
    }
}

pub fn save(p: &Profile) {
    save_in(&root(), p)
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
    let word = if crate::strings::language() == crate::strings::VIETNAMESE { "Cấu hình" } else { "Profile" };
    (1..).map(|n| format!("{word} {n}")).find(|n| !have.contains(n)).unwrap()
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

/// Writes `serialize(p)` to `path`, creating the parent directory when there is one.
pub fn export_to(p: &Profile, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
    }
    fs::write(path, keymap_table::serialize(p)).map_err(|e| format!("{}: {e}", path.display()))
}

fn import_into(root: &Path, paths: &[PathBuf]) -> (Vec<String>, Vec<String>) {
    let mut imported = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        let label = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        match fs::read_to_string(path).ok().and_then(|t| keymap_table::parse(&t)) {
            Some(mut p) => {
                let have = list_in(root);
                let base = clean(&p.name);
                let mut n = base.clone();
                let mut k = 2;
                while have.contains(&n) {
                    n = format!("{base} ({k})");
                    k += 1;
                }
                p.name = n.clone();
                save_in(root, &p);
                imported.push(n);
            }
            None => errors.push(format!("{label}: không đọc được")),
        }
    }
    (imported, errors)
}

/// Imports the given files, saving valid profiles and reporting unreadable/invalid ones.
pub fn import_from(paths: &[PathBuf]) -> (Vec<String>, Vec<String>) {
    import_into(&root(), paths)
}

/// Imports every valid `*.json` of `import\` (invalid files are skipped, never half-loaded).
pub fn import_all() -> Vec<String> {
    let dir = root().join("import");
    let paths: Vec<PathBuf> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    import_into(&root(), &paths).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("ek375_keymap_{tag}_{}_{nanos}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn profile(name: &str) -> Profile {
        Profile {
            name: name.to_owned(),
            mode: 0,
            base: keymap_table::KeyMap::default(),
            fn_layer: keymap_table::KeyMap::default(),
        }
    }

    #[test]
    fn export_then_import_twice_suffixes_second() {
        let work = temp_root("export_import");
        let exported = work.join("picked").join("custom.json");
        export_to(&profile("Test"), &exported).unwrap();
        assert!(exported.exists());

        let profiles = work.join("profiles");
        let (first, errors1) = import_into(&profiles, std::slice::from_ref(&exported));
        assert!(errors1.is_empty());
        assert_eq!(first, vec!["Test".to_owned()]);

        let (second, errors2) = import_into(&profiles, std::slice::from_ref(&exported));
        assert!(errors2.is_empty());
        assert_eq!(second, vec!["Test (2)".to_owned()]);
        assert_eq!(list_in(&profiles), vec!["Test".to_owned(), "Test (2)".to_owned()]);
    }

    #[test]
    fn invalid_json_is_reported_and_not_saved() {
        let work = temp_root("invalid");
        let bad = work.join("bad.json");
        fs::write(&bad, "{ this is not a profile").unwrap();

        let profiles = work.join("profiles");
        let (imported, errors) = import_into(&profiles, std::slice::from_ref(&bad));
        assert!(imported.is_empty());
        assert_eq!(errors, vec!["bad.json: không đọc được".to_owned()]);
        assert!(list_in(&profiles).is_empty());
    }
}
