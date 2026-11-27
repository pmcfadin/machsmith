//! Test fixture: a binary that never mentions the probe. Like a Criterion bench, its `main`
//! simply returns. Usage: probed_bin [return|exit|none]
fn main() {
    let how = std::env::args().nth(1).unwrap_or_else(|| "return".to_string());
    if how != "none" {
        std::hint::black_box(probed_lib::work(4, 250_000));
    }
    if how == "exit" {
        std::process::exit(0);
    }
}
