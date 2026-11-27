use std::collections::HashMap;

pub type Registry = HashMap<String, u32>; //~ map
pub type Shared<V> = std::sync::Arc<std::sync::Mutex<HashMap<u64, V>>>; //~ map
pub type ById<K> = HashMap<K, String>; //~ map

pub struct Holder {
    reg: Registry, //~ map
    shared: Shared<u8>, //~ map
    by: ById<u16>, //~ map
}

impl Holder {
    pub fn f(&self) -> bool {
        self.reg.contains_key("a") //~ site
            && self.shared.lock().unwrap().contains_key(&1) //~ site
            && self.by.get(&1).is_some() //~ site
    }
}

pub fn make() -> Registry { //~ map
    Registry::new()
}
