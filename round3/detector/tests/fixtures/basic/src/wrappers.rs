use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

pub struct Cache {
    shared: Arc<RwLock<HashMap<String, u64>>>, //~ map
    maybe: Option<HashMap<u32, String>>, //~ map
    boxed: Box<HashMap<u8, u8>>, //~ map
    per_shard: Vec<HashMap<u64, u64>>, //~ map
    nested: HashMap<String, HashMap<u32, u32>>, //~ map map
}

impl Cache {
    pub fn read(&self, k: &str) -> Option<u64> {
        self.shared.read().unwrap().get(k).copied() //~ site
    }

    pub fn write(&self, k: String) {
        let mut g = self.shared.write().unwrap();
        g.insert(k, 1); //~ site
    }

    pub fn opt(&self, k: u32) -> bool {
        if let Some(m) = &self.maybe {
            return m.contains_key(&k); //~ site
        }
        match self.maybe.as_ref() {
            Some(m) => m.get(&k).is_some(), //~ site
            None => false,
        }
    }

    pub fn opt_unwrap(&mut self, k: u32) {
        self.maybe.as_mut().unwrap().insert(k, String::new()); //~ site
    }

    pub fn boxed(&self) -> bool {
        self.boxed.contains_key(&1) //~ site
    }

    pub fn shard(&self, i: usize, k: u64) -> Option<&u64> {
        for s in &self.per_shard {
            if s.contains_key(&k) { //~ site
                return None;
            }
        }
        self.per_shard[i].get(&k) //~ site
    }

    pub fn inner(&mut self, a: &str, b: u32) -> Option<&u32> {
        self.nested.entry(a.to_string()).or_default().insert(b, 1); //~ site site
        self.nested.get(a)?.get(&b) //~ site site
    }
}

pub fn by_ref(m: &HashMap<String, i32>, k: &str) -> bool { //~ map
    m.contains_key(k) //~ site
}

pub fn by_mut(m: &mut HashMap<String, i32>) { //~ map
    m.insert(String::new(), 0); //~ site
}

pub fn local_shared() -> usize {
    let shared = Arc::new(Mutex::new(HashMap::new())); //~ map
    shared.lock().unwrap().insert(1u8, 2u8); //~ site
    let n = shared.lock().unwrap().len();
    n
}

pub fn shadowed(m: &HashMap<u8, u8>, v: &Vec<u8>) -> bool { //~ map
    // The closure parameter `m` shadows the map; it is a Vec, so nothing is reported for it.
    let f = |m: &Vec<u8>| m.contains(&1);
    let g = |i: usize| v.get(i).is_some();
    f(v) && g(0) && m.contains_key(&1) //~ site
}
