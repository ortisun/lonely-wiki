//! Puts the scripts of the interpreter inside the program (`src/engine/`). They are built from
//! `packages/engine` by `pnpm bundles` and are not in git, so this says what to run when they
//! are missing. Each is packed with deflate, which makes the three a third of their size.

use std::io::Write as _;
use std::path::Path;

use flate2::Compression;
use flate2::write::DeflateEncoder;

fn main() {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/engine/dist");
    let out = std::env::var("OUT_DIR").unwrap_or_default();
    for name in ["hljs.js", "katex.js", "mermaid.js", "languages.txt"] {
        let file = dist.join(name);
        println!("cargo::rerun-if-changed={}", file.display());
        let Ok(script) = std::fs::read(&file) else {
            println!(
                "cargo::error=The scripts of the interpreter are not built (packages/engine/dist/{name} is missing). Run `pnpm install` and `pnpm bundles` at the root of the repository, then build again."
            );
            return;
        };
        // The list of languages is small and read as it is.
        let packed = if name.ends_with(".js") {
            let mut packed = DeflateEncoder::new(Vec::new(), Compression::best());
            packed.write_all(&script).and_then(|()| packed.finish())
        } else {
            Ok(script)
        };
        let written = packed.and_then(|bytes| std::fs::write(Path::new(&out).join(name), bytes));
        if let Err(error) = written {
            println!("cargo::error=The script {name} was not packed into {out}: {error}");
            return;
        }
    }
}
