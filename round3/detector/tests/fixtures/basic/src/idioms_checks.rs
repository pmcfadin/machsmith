// Declared from idioms.rs with `#[path]` under `#[cfg(test)]`: this file is the module
// `idioms::checks`, and everything in it is test code.
use super::*;

#[test]
fn header_fields() {
    let h = parse(true).unwrap();
    assert!(!h.fields.contains_key("a")); //~ site
    let mut local = HashMap::new(); //~ map
    local.insert(1u8, 1u8); //~ site
}
