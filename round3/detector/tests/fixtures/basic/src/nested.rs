pub mod prelude {
    pub use std::collections::HashMap as Map;
}

pub mod outer {
    use super::prelude::Map;

    pub struct Deep {
        pub table: Map<u16, u16>, //~ map
    }

    pub mod inner {
        use super::*;

        pub fn probe(d: &Deep) -> bool {
            d.table.contains_key(&1) //~ site
        }

        pub fn fresh() -> Map<u8, u8> { //~ map
            Map::new()
        }
    }

    pub mod globbed {
        use std::collections::*;

        pub fn g() -> bool {
            let mut s = HashSet::new(); //~ map
            s.insert(1u8) //~ site
        }
    }
}

pub fn full_path() -> bool {
    let mut m: std::collections::HashMap<u8, u8> = std::collections::HashMap::new(); //~ map
    m.insert(1, 1); //~ site
    let mut h = std::collections::hash_map::HashMap::new(); //~ map
    h.insert(1u8, 1u8).is_none() //~ site
}
