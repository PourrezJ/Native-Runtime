fn main() {
    // The probe must leave the mapped exe's preferred base free, as the program does.
    // The same base said in each linker's own words: link.exe's, or GNU ld's when the
    // Windows executable is built with MinGW (on Linux, to run under Wine or Proton).
    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let base = if gnu { "-Wl,--image-base,0x7FF500000000" } else { "/BASE:0x7FF500000000" };
    println!("cargo:rustc-link-arg-bin=probe={base}");
}
