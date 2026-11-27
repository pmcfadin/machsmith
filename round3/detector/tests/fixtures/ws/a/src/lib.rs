use std::collections::HashMap;

pub mod x;

pub struct Table {
    pub rows: HashMap<u64, String>, //~ map
}

impl Table {
    pub fn has(&self, k: u64) -> bool {
        self.rows.contains_key(&k) //~ site
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t() {
        let mut seen = HashMap::new(); //~ map
        seen.insert(1u8, 1u8); //~ site
    }
}
