//! `niscoa`: the Niscoa command line.
#![forbid(unsafe_code)]

fn main() {
    println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
}
