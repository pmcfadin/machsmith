use std::collections::HashMap;

pub fn build() -> HashMap<String, usize> { //~ map
    let mut m = HashMap::with_capacity(4); //~ map
    m.insert("a".to_string(), 1); //~ site
    m
}

pub fn build_default() -> HashMap<String, usize> { //~ map
    HashMap::default()
}

pub fn collected(v: &[(u32, u32)]) -> usize {
    let a: HashMap<_, _> = v.iter().cloned().collect(); //~ map
    let b = v.iter().cloned().collect::<HashMap<u32, u32>>(); //~ map
    let c = HashMap::<u32, u32>::from_iter(v.iter().cloned()); //~ map
    a.contains_key(&1) as usize + b.get(&1).map_or(0, |_| 1) + c.len() //~ site site
}

pub struct Owner;

impl Owner {
    pub fn table(&self) -> HashMap<u8, u8> { //~ map
        HashMap::new()
    }
}

pub fn use_returned(o: &Owner) -> bool {
    let m = build();
    let t = o.table();
    m.contains_key("a") && t.contains_key(&1) && build().get("a").is_some() //~ site site site
}
