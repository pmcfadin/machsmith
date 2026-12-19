#[path = "../../../r4_bump.rs"]
mod r4_bump;
#[path = "../stress.rs"]
mod stress;
#[global_allocator]
static A: r4_bump::Bump = r4_bump::Bump;
fn main() {
    println!("{}", stress::run());
}
