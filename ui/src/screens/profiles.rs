//! Local-only colour profiles of the custom lighting screens, stored as small JSON files under
//! `%APPDATA%\ek375\profiles\<kind>\<name>.json`:
//! `{"name":"Profile 1","keys":["ff0000",null,...]}` (81 entries in `PHYSICAL_KEYS` order).
//! Export copies the file to `<kind>\export\`, import reads every `*.json` in `<kind>\import\`
//! (no native file dialog available).
use ek375::perkey::{KeyColors, KEY_COUNT};
use std::fs;
use std::path::PathBuf;

fn root(kind: &str) -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("ek375").join("profiles").join(kind)
}

fn clean(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\' | '/' | ':' | '*' | '?' | '<' | '>' | '|')).collect();
    let n = n.trim().to_owned();
    if n.is_empty() { "Profile".to_owned() } else { n }
}

fn file(kind: &str, name: &str) -> PathBuf {
    root(kind).join(format!("{}.json", clean(name)))
}

pub fn serialize(name: &str, colors: &KeyColors) -> String {
    let keys: Vec<String> = colors
        .iter()
        .map(|c| match c {
            Some([r, g, b]) => format!("\"{r:02x}{g:02x}{b:02x}\""),
            None => "null".to_owned(),
        })
        .collect();
    format!("{{\"name\":\"{}\",\"keys\":[{}]}}\n", clean(name), keys.join(","))
}

pub fn parse(text: &str) -> Option<(String, KeyColors)> {
    let n0 = text.find("\"name\":\"")? + 8;
    let name = text[n0..n0 + text[n0..].find('"')?].to_owned();
    let k0 = text.find("\"keys\":[")? + 8;
    let body = &text[k0..k0 + text[k0..].find(']')?];
    let mut colors: KeyColors = [None; KEY_COUNT];
    for (i, item) in body.split(',').enumerate().take(KEY_COUNT) {
        let t = item.trim().trim_matches('"');
        if t.len() == 6 {
            let v = u32::from_str_radix(t, 16).ok()?;
            colors[i] = Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
    }
    Some((name, colors))
}

/// Profile names of `kind`, sorted.
pub fn list(kind: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(root(kind))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    v.sort();
    v
}

pub fn load(kind: &str, name: &str) -> Option<KeyColors> {
    parse(&fs::read_to_string(file(kind, name)).ok()?).map(|(_, c)| c)
}

pub fn save(kind: &str, name: &str, colors: &KeyColors) {
    let _ = fs::create_dir_all(root(kind));
    if let Err(e) = fs::write(file(kind, name), serialize(name, colors)) {
        eprintln!("[profiles] save {name}: {e}");
    }
}

pub fn delete(kind: &str, name: &str) {
    let _ = fs::remove_file(file(kind, name));
}

/// Rename; returns the stored (cleaned) new name, or `None` if the target exists or I/O failed.
pub fn rename(kind: &str, old: &str, new: &str) -> Option<String> {
    let new = clean(new);
    if new == old {
        return Some(new);
    }
    if file(kind, &new).exists() {
        return None;
    }
    let colors = load(kind, old)?;
    save(kind, &new, &colors);
    delete(kind, old);
    Some(new)
}

/// Unused name "Cấu hình N" ("Profile N" in English).
pub fn fresh_name(kind: &str) -> String {
    let have = list(kind);
    let word = if crate::strings::language() == crate::strings::VIETNAMESE { "Cấu hình" } else { "Profile" };
    (1..).map(|n| format!("{word} {n}")).find(|n| !have.contains(n)).unwrap()
}

pub fn export(kind: &str, name: &str, colors: &KeyColors) -> PathBuf {
    let dir = root(kind).join("export");
    let _ = fs::create_dir_all(&dir);
    let p = dir.join(format!("{}.json", clean(name)));
    if let Err(e) = fs::write(&p, serialize(name, colors)) {
        eprintln!("[profiles] export {name}: {e}");
    }
    p
}

/// Import every `*.json` of `<kind>\import\`; returns the imported names (existing ones are
/// kept and the import gets a " (2)" style suffix).
pub fn import_all(kind: &str) -> Vec<String> {
    let mut out = Vec::new();
    for e in fs::read_dir(root(kind).join("import")).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x == "json") {
            if let Some((name, colors)) = fs::read_to_string(e.path()).ok().and_then(|t| parse(&t)) {
                let have = list(kind);
                let mut n = clean(&name);
                let mut k = 2;
                while have.contains(&n) {
                    n = format!("{} ({k})", clean(&name));
                    k += 1;
                }
                save(kind, &n, &colors);
                out.push(n);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let mut c: KeyColors = [None; KEY_COUNT];
        c[0] = Some([255, 0, 16]);
        c[80] = Some([1, 2, 3]);
        let (n, back) = parse(&serialize("My: prof", &c)).unwrap();
        assert_eq!(n, "My prof");
        assert_eq!(back, c);
    }
}
