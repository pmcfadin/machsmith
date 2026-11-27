use std::collections::HashSet;
use std::sync::Mutex;

pub struct Seen {
    ids: HashSet<u64>, //~ map
}

impl Seen {
    pub fn mark(&mut self, id: u64) -> bool {
        if self.ids.contains(&id) { //~ site
            return false;
        }
        self.ids.insert(id) //~ site
    }

    pub fn fetch(&self, id: u64) -> Option<&u64> {
        self.ids.get(&id) //~ site
    }
}

pub static GLOBAL: Mutex<Option<HashSet<String>>> = Mutex::new(None); //~ map

pub fn global_add(s: String) -> bool {
    let mut guard = GLOBAL.lock().unwrap();
    guard.get_or_insert_with(HashSet::new).insert(s) //~ site
}
