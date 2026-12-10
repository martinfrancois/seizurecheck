//! Read the test memory budget without building the workspace maintenance tools.

#[allow(
    dead_code,
    reason = "the full xtask also schedules simultaneous footage checks"
)]
#[path = "../xtask/src/test_memory.rs"]
mod test_memory;

fn main() {
    let (megabytes, basis) = test_memory::of_this_machine();
    eprintln!("{}={megabytes} ({basis})", test_memory::VARIABLE);
    println!("{megabytes}");
}
