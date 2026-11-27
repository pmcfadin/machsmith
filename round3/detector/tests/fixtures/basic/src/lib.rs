// Fixture crate for the detector. Markers at the end of a line state what the detector must
// report for that line: `//~ map` (a declaration), `//~ site` (an attributed access),
// `//~ unattr` (an unattributed access). A marker word may repeat. Lines with no marker must
// produce nothing. This crate compiles with std only.
pub mod alias_type;
pub mod aliased;
pub mod explicit;
pub mod fields;
pub mod idioms;
pub mod macros;
pub mod nested;
pub mod returned;
pub mod review;
pub mod scoped;
pub mod sets;
pub mod unresolved;
pub mod wrappers;
