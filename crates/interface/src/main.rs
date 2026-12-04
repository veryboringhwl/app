#![allow(
    unused_crate_dependencies,
    reason = "the binary delegates to the interface library, which owns the dependencies"
)]

fn main() {
    interface::entry::run();
}
