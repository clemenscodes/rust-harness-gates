fn main() { println!("cargo::rustc-env=CRANES={}", harbor::crane_count()); }
