//! Writes the website's wiki from the game's data.
//!
//! Usage: `wiki <output dir>` (the site build passes `client/dist/wiki`).

use std::path::PathBuf;

fn main() {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: wiki <output dir>");
        std::process::exit(2);
    };
    let wiki = tools::wiki::Wiki::build();
    if let Err(error) = wiki.write_to(&dir) {
        eprintln!("could not write the wiki to {}: {error}", dir.display());
        std::process::exit(1);
    }
    println!("wrote {} wiki pages to {}", wiki.pages.len(), dir.display());
}
