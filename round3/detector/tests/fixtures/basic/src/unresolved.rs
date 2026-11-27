use std::collections::HashMap;

pub struct Routes {
    pub routes: HashMap<String, u32>, //~ map
    pub other: u8,
}

pub trait Lookup {
    fn get(&self, i: u8) -> bool;
}

pub fn generic<T: AsRef<Routes>>(t: &T, items: &[Routes]) -> bool {
    // `t` has a generic type: the receiver cannot be resolved. Its name equals a reported map's
    // name, so the call is listed as unattributed.
    let routes = &t.as_ref().routes;
    let hit = routes.contains_key("a"); //~ unattr
    // The closure parameter has no written type.
    let n = items.iter().filter(|r| r.routes.get("a").is_some()).count(); //~ unattr
    hit && n > 0
}

pub fn not_listed(lookup_object: &dyn Lookup) -> bool {
    // Unresolved receiver whose name matches no reported map: listed in `unresolved`.
    lookup_object.get(1) //~ unres
}
