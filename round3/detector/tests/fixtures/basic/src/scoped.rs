use std::collections::HashMap;

pub fn scoped_other() -> bool {
    // `Map` is a BTreeMap in this body only.
    use std::collections::BTreeMap as Map;
    let mut m: Map<u8, u8> = Map::new();
    m.insert(1, 1).is_none()
}

pub fn scoped_std() -> bool {
    use std::collections::HashMap as Map;
    let mut m: Map<u8, u8> = Map::new(); //~ map
    m.insert(1, 1).is_none() //~ site
}

pub fn local_type() -> usize {
    // A type defined in a function body hides the module's import in this body only.
    struct HashMap;
    let x: HashMap = HashMap;
    let v: Vec<HashMap> = vec![x];
    v.len()
}

pub fn after_local_type(m: &HashMap<u8, u8>) -> bool { //~ map
    m.contains_key(&1) //~ site
}

pub fn nested_fn() -> bool {
    use std::collections::HashSet as Bag;
    fn inner(b: &Bag<u8>) -> bool { //~ map
        b.contains(&1) //~ site
    }
    let bag = Bag::new(); //~ map
    inner(&bag)
}
