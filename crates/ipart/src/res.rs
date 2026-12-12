use crate::car::{Catalog, Pixels};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

pub struct Resources {
    pub catalog: Catalog,
    pub symbols: Option<PathBuf>,
    pub info: HashMap<String, String>,
}

static RESOURCES: OnceLock<Resources> = OnceLock::new();
static MISSING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static CACHE: OnceLock<Mutex<HashMap<(String, u32), Option<Arc<Pixels>>>>> = OnceLock::new();

pub fn init(catalog: Catalog, symbols: Option<PathBuf>, info: HashMap<String, String>) {
    let _ = RESOURCES.set(Resources { catalog, symbols, info });
}

pub fn info_all() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = RESOURCES.get().map(|r| r.info.iter().map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default();
    v.sort();
    v
}

pub fn info(key: &str) -> Option<String> {
    RESOURCES.get().and_then(|r| r.info.get(key).cloned())
}

pub fn missing(kind: &str, name: &str) {
    let key = format!("{kind} {name}");
    let mut set = MISSING.lock().unwrap_or_else(|e| e.into_inner());
    if set.insert(key.clone()) {
        eprintln!("[manque] {key}");
    }
}

pub fn safe_symbol_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

fn cached(key: (String, u32), make: impl FnOnce() -> Option<Pixels>) -> Option<Arc<Pixels>> {
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return v.clone();
    }
    let v = make().map(Arc::new);
    cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, v.clone());
    v
}

const PLACEHOLDER_SYMBOL: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><g id=\"Regular-M\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"><rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"4\"/></g></svg>";

pub fn symbol(name: &str, px: u32) -> Option<Arc<Pixels>> {
    if !safe_symbol_name(name) {
        missing("symbole", name);
        return None;
    }
    let provided = RESOURCES.get().and_then(|r| r.symbols.as_ref()).and_then(|dir| {
        cached((format!("s:{name}"), px), || {
            let svg = std::fs::read(dir.join(format!("{name}.svg"))).ok()?;
            crate::car::render_svg(&svg, Some("Regular-M"), px as f32, px as f32)
        })
    });
    if provided.is_some() {
        return provided;
    }
    if let Some((_, svg)) = crate::symboles_libres::SYMBOLES.iter().find(|(n, _)| *n == name) {
        return cached((format!("e:{name}"), px), || crate::car::render_svg(svg.as_bytes(), Some("Regular-M"), px as f32, px as f32));
    }
    missing("symbole", name);
    cached(("placeholder".to_string(), px), || crate::car::render_svg(PLACEHOLDER_SYMBOL.as_bytes(), Some("Regular-M"), px as f32, px as f32))
}

pub fn asset(name: &str, px: u32) -> Option<Arc<Pixels>> {
    let found = RESOURCES.get().and_then(|r| {
        let item = r.catalog.find(name)?;
        cached((format!("a:{name}"), px), || crate::car::render_item(item, px as f32, px as f32))
    });
    if found.is_none() {
        missing("image", name);
    }
    found
}

pub fn asset_size(name: &str) -> Option<(f32, f32)> {
    RESOURCES.get().and_then(|r| r.catalog.find(name)).and_then(crate::car::intrinsic_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_names_cannot_escape_the_provider_directory() {
        assert!(safe_symbol_name("qrcode.viewfinder"));
        assert!(safe_symbol_name("gamecontroller.fill"));
        assert!(!safe_symbol_name("../secret"));
        assert!(!safe_symbol_name("a/b"));
        assert!(!safe_symbol_name(".hidden"));
        assert!(!safe_symbol_name(""));
    }

    #[test]
    fn missing_symbols_are_recorded_once() {
        missing("symbole", "test.unique.name");
        missing("symbole", "test.unique.name");
        let set = MISSING.lock().unwrap();
        assert_eq!(set.iter().filter(|k| k.as_str() == "symbole test.unique.name").count(), 1);
    }

    #[test]
    fn every_embedded_substitute_symbol_renders() {
        for (name, _) in crate::symboles_libres::SYMBOLES {
            assert!(symbol(name, 24).is_some_and(|p| p.width > 0), "{name}");
        }
    }

    #[test]
    fn an_unknown_symbol_gets_the_generic_glyph_and_is_recorded() {
        assert!(symbol("no.such.symbol.anywhere", 24).is_some());
        assert!(MISSING.lock().unwrap().contains("symbole no.such.symbol.anywhere"));
    }

    #[test]
    fn substitute_symbols_are_not_recorded_as_missing() {
        assert!(symbol("house.fill", 24).is_some());
        assert!(!MISSING.lock().unwrap().contains("symbole house.fill"));
    }
}
