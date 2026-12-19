#[path = "../stress.rs"]
mod stress;
fn main() {
    println!("{}", stress::run());
    if std::env::args().any(|a| a == "--cross") {
        println!("cross {}", stress::cross_thread(2_000_000));
    }
}
