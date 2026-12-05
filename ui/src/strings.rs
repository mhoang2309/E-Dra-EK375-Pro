//! Localized strings loaded from the vendor language tables exported as JSON
//! (`ui/assets/lang/<LCID>.json`, see `assets/lang/README.md`).
//!
//! Ids repeat across the two sections (`MAIN.DIALOG`, `KB.DIALOG`), so lookups
//! go through [`main`] and [`kb`]. Vietnamese (1066) is the default; ids missing
//! from the active language fall back to English (1033) for the same section.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;

pub const VIETNAMESE: u32 = 1066;
pub const ENGLISH: u32 = 1033;

/// (LCID, native name) of every bundled language (only Vietnamese and English are shipped).
pub const LANGUAGES: [(u32, &str); 2] = [(1066, "Tiếng Việt"), (1033, "English")];

static ACTIVE: AtomicU32 = AtomicU32::new(VIETNAMESE);

type Section = HashMap<u32, String>;
struct Table {
    main: Section,
    kb: Section,
}

fn tables() -> &'static HashMap<u32, Table> {
    static T: OnceLock<HashMap<u32, Table>> = OnceLock::new();
    T.get_or_init(|| {
        // Vendor text (generated, unchanged) with our corrections laid over it: `<LCID>_fixes.json`
        // fixes mistranslations, inconsistent terms and lengths that overflow the layout.
        let src: [(u32, &str, &str); 2] = [
            (1033, include_str!("../assets/lang/1033.json"), include_str!("../assets/lang/1033_fixes.json")),
            (1066, include_str!("../assets/lang/1066.json"), include_str!("../assets/lang/1066_fixes.json")),
        ];
        src.iter()
            .map(|&(id, json, fixes)| {
                let mut t = parse_table(json);
                let f = parse_table(fixes);
                t.main.extend(f.main);
                t.kb.extend(f.kb);
                (id, t)
            })
            .collect()
    })
}

/// [`kb`] in a given language (used by the layout tests to check both languages).
pub fn kb_in(lang: u32, id: u32) -> String {
    let t = tables();
    for l in [lang, ENGLISH] {
        if let Some(s) = t.get(&l).and_then(|t| t.kb.get(&id)) {
            return s.clone();
        }
    }
    format!("#{id}")
}

/// Switch the UI language (LCID). Unknown ids are ignored.
pub fn set_language(lcid: u32) {
    if LANGUAGES.iter().any(|&(id, _)| id == lcid) {
        ACTIVE.store(lcid, Ordering::Relaxed);
    }
}

pub fn language() -> u32 {
    ACTIVE.load(Ordering::Relaxed)
}

fn lookup(id: u32, pick: fn(&Table) -> &Section) -> String {
    let t = tables();
    for lang in [language(), ENGLISH] {
        if let Some(s) = t.get(&lang).and_then(|t| pick(t).get(&id)) {
            return s.clone();
        }
    }
    format!("#{id}")
}

/// `[MAIN.DIALOG]` string.
pub fn main(id: u32) -> String {
    lookup(id, |t| &t.main)
}

/// `[KB.DIALOG]` string.
pub fn kb(id: u32) -> String {
    lookup(id, |t| &t.kb)
}

/// Window / start-screen title (MAIN.DIALOG 1; the vendor Vietnamese "...quản lý lái xe" means
/// "vehicle driver management" and is corrected in `1066_fixes.json`).
pub fn app_title() -> String {
    main(1)
}

/// Footer strings of the start screen. The version is the project's, set once in the root
/// `Cargo.toml` (see `build.rs`).
pub const VERSION: &str = concat!("ver: ", env!("EK375_VERSION"));
pub const COPYRIGHT: &str = "COPYRIGHT © 2026 HOANGNGUYEN · MIT LICENSE";

// ---------------------------------------------------------------- JSON ----
// Minimal parser for `{ "SECTION": { "id": "text", ... }, ... }` (strings only).

fn parse_table(json: &str) -> Table {
    let mut p = Parser { s: json.as_bytes(), i: 0 };
    let mut main = Section::new();
    let mut kb = Section::new();
    p.expect(b'{');
    loop {
        p.ws();
        if p.peek() == b'}' {
            break;
        }
        let name = p.string();
        p.expect(b':');
        p.expect(b'{');
        let target = if name == "MAIN.DIALOG" { Some(&mut main) } else if name == "KB.DIALOG" { Some(&mut kb) } else { None };
        let mut local = Section::new();
        let sec = target.unwrap_or(&mut local);
        loop {
            p.ws();
            if p.peek() == b'}' {
                p.i += 1;
                break;
            }
            let k = p.string();
            p.expect(b':');
            let v = p.string();
            if let Ok(id) = k.parse() {
                sec.insert(id, v);
            }
            p.ws();
            if p.peek() == b',' {
                p.i += 1;
            }
        }
        p.ws();
        if p.peek() == b',' {
            p.i += 1;
        }
    }
    Table { main, kb }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> u8 {
        *self.s.get(self.i).unwrap_or(&b'}')
    }
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn expect(&mut self, c: u8) {
        self.ws();
        debug_assert_eq!(self.peek(), c);
        self.i += 1;
    }
    fn string(&mut self) -> String {
        self.expect(b'"');
        let mut out: Vec<u8> = Vec::new();
        let mut units: Vec<u16> = Vec::new();
        let flush = |units: &mut Vec<u16>, out: &mut Vec<u8>| {
            if !units.is_empty() {
                out.extend(String::from_utf16_lossy(units).bytes());
                units.clear();
            }
        };
        while self.i < self.s.len() {
            let c = self.s[self.i];
            self.i += 1;
            if !(c == b'\\' && self.s.get(self.i) == Some(&b'u')) {
                flush(&mut units, &mut out);
            }
            match c {
                b'"' => break,
                b'\\' => {
                    let e = self.s[self.i];
                    self.i += 1;
                    match e {
                        b'u' => {
                            let h = std::str::from_utf8(&self.s[self.i..self.i + 4]).unwrap_or("0");
                            units.push(u16::from_str_radix(h, 16).unwrap_or(0xFFFD));
                            self.i += 4;
                            continue;
                        }
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        other => out.push(other),
                    }
                }
                _ => out.push(c),
            }
        }
        flush(&mut units, &mut out);
        String::from_utf8_lossy(&out).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_default_with_fallback() {
        set_language(VIETNAMESE);
        assert_eq!(kb(20), "Tập tin cấu hình");
        assert_eq!(app_title(), "Phần mềm quản lý bàn phím");
        assert_eq!(kb_in(ENGLISH, 20), "Configuration File");
        // Ids without a Vietnamese text fall back to English.
        assert_eq!(kb_in(VIETNAMESE, 999_999), "#999999");
    }

    #[test]
    fn fixes_override_the_vendor_text() {
        // Vendor 183 / 184 swap "+" and "-" and say "Khối lượng" (mass) for volume.
        assert_eq!(kb_in(VIETNAMESE, 183), "Tăng âm lượng");
        assert_eq!(kb_in(VIETNAMESE, 184), "Giảm âm lượng");
        assert_eq!(kb_in(VIETNAMESE, 60), "Áp dụng");
        assert_eq!(kb_in(VIETNAMESE, 155), "Không thể gán phím này.");
        assert_eq!(kb_in(ENGLISH, 827), "Time Sync");
        // Only Vietnamese and English are bundled.
        assert_eq!(LANGUAGES.len(), 2);
        set_language(2052);
        assert!(LANGUAGES.iter().any(|&(id, _)| id == language()));
    }

    #[test]
    fn every_vietnamese_fix_has_an_english_original() {
        let t = tables();
        let (vi, en) = (&t[&VIETNAMESE], &t[&ENGLISH]);
        for id in vi.kb.keys() {
            assert!(en.kb.contains_key(id), "KB {id} has no English text");
        }
        for id in vi.main.keys() {
            assert!(en.main.contains_key(id), "MAIN {id} has no English text");
        }
    }
}
