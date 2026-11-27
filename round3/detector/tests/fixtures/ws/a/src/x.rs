// `x.rs` must sort before `x/y.rs` in every list.
use std::collections::HashMap;

pub mod y;

pub fn in_x(m: &HashMap<u8, u8>) -> bool { //~ map
    m.contains_key(&1) //~ site
}
