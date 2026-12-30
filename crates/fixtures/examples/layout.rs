//! Writes an invented library into a folder, for trying the built app by hand or from a script:
//! `cargo run -p fixtures --example layout -- a <empty folder>`.

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [layout, folder] = args.as_slice() else {
        eprintln!("usage: layout a|b <folder>");
        std::process::exit(2);
    };
    let root = Path::new(folder);
    match layout.as_str() {
        "a" => fixtures::layout_a(root),
        "b" => fixtures::layout_b(root),
        _ => {
            eprintln!("unknown layout {layout}, use a or b");
            std::process::exit(2);
        }
    }
}
