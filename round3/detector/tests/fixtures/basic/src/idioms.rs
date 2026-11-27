use std::collections::HashMap;
use std::sync::RwLock as SharedLock;

pub type Result<T> = std::result::Result<T, String>;

pub struct Header {
    pub fields: HashMap<String, u64>, //~ map
}

pub struct Store {
    tables: SharedLock<HashMap<u32, String>>, //~ map
    entries: HashMap<u32, HashMap<u64, u64>>, //~ map map
}

pub fn parse(ok: bool) -> Result<Header> {
    if ok {
        Ok(Header { fields: HashMap::new() })
    } else {
        Err(String::new())
    }
}

pub fn through_generic_alias() -> Result<u64> {
    // `Result<T>` is a generic alias: `T` is replaced by `Header`.
    let header = parse(true)?;
    match parse(false) {
        Ok(h) => Ok(h.fields.get("a").copied().unwrap_or(0)), //~ site
        Err(_) => Ok(*header.fields.get("b").unwrap_or(&0)), //~ site
    }
}

impl Store {
    pub fn renamed_lock(&self, k: u32) -> bool {
        // The lock type is imported under another name.
        self.tables.read().unwrap().contains_key(&k) //~ site
    }

    pub fn let_match(&self, t: u32, k: u64) -> Option<u64> {
        let table = match self.entries.get(&t) { //~ site
            Some(e) => e,
            None => return None,
        };
        let again = if let Some(e) = self.entries.get(&t) { e } else { return None }; //~ site
        table.get(&k).or(again.get(&k)).copied() //~ site site
    }
}

#[cfg(test)]
#[path = "idioms_checks.rs"]
mod checks;
