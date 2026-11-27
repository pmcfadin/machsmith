use std::collections::HashMap;
use std::sync::Arc;

pub struct IndexData {
    pub key_lookup: HashMap<Arc<[u8]>, usize>, //~ map
    pub names: Vec<String>,
}

pub struct Reader {
    data: IndexData,
    cell: std::sync::OnceLock<IndexData>,
}

impl Reader {
    pub fn lookup(&self, key: &[u8]) -> Option<&usize> {
        self.data.key_lookup.get(key) //~ site
    }

    pub fn lookup_lazy(&self, key: &[u8]) -> Option<usize> {
        let d = self.cell.get()?;
        d.key_lookup
            .get(key) //~ site
            .copied()
    }

    pub fn name(&self, i: usize) -> Option<&String> {
        self.data.names.get(i)
    }

    pub fn has(&self, n: &String) -> bool {
        self.data.names.contains(n)
    }
}

impl IndexData {
    pub fn new() -> Self {
        Self {
            key_lookup: HashMap::new(),
            names: Vec::new(),
        }
    }

    pub fn add(&mut self, k: Arc<[u8]>, v: usize) {
        self.key_lookup.insert(k, v); //~ site
        *self.key_lookup.entry(Arc::from(&b"x"[..])).or_insert(0) += 1; //~ site
    }

    pub fn destructure(&self, k: &[u8]) -> bool {
        let IndexData { key_lookup, .. } = self;
        key_lookup.contains_key(k) //~ site
    }
}
