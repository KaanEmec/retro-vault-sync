fn main() {
    // Without this, Cargo doesn't notice a new or changed file in the embedded folder.
    println!("cargo:rerun-if-changed=../../data/rules");
}
