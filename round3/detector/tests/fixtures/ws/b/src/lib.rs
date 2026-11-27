use ws_a::Table;

pub fn find(t: &Table, k: u64) -> Option<&String> {
    t.rows.get(&k) //~ site
}
