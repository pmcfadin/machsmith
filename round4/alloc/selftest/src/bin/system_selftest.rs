#[path = "../stress.rs"]
mod stress;
fn main() {
    println!("{}", stress::run());
}
