#[path = "../../../r4_slab.rs"]
mod r4_slab;
#[path = "../stress.rs"]
mod stress;
#[global_allocator]
static A: r4_slab::Slab = r4_slab::Slab;
fn main() {
    println!("{}", stress::run());
    if std::env::args().any(|a| a == "--cross") {
        println!("cross {}", stress::cross_thread(2_000_000));
    }
}
