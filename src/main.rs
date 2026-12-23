#![forbid(unsafe_code)]
use std::io::{self, Read};
fn main() {
    let op = match std::env::args().nth(1).as_deref() {
        Some("program") => 1,
        Some("identify") => 2,
        _ => {
            eprintln!("paperlean-kernel program|identify < request.json");
            std::process::exit(1)
        }
    };
    let mut input = Vec::new();
    if io::stdin()
        .take(paperlean_kernel::LIMIT as u64 + 1)
        .read_to_end(&mut input)
        .is_err()
    {
        std::process::exit(1)
    }
    let response = paperlean_kernel::dispatch(op, &input);
    println!("{}", response);
    if response["ok"] != true {
        std::process::exit(2)
    }
}
