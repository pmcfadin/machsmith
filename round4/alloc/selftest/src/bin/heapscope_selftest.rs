#[path = "../../../r4_heapscope.rs"]
mod r4_heapscope;
#[path = "../stress.rs"]
mod stress;
#[global_allocator]
static A: r4_heapscope::HeapScope = r4_heapscope::HeapScope;
fn main() {
    println!("{}", stress::run());
}
