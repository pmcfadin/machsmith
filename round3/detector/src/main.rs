use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: machsmith-detector <root> [--package NAME]... [--out FILE]

Lists default-hasher std HashMap/HashSet declarations and their access sites under <root>
(a crate or workspace directory) as one JSON document on stdout, or in FILE.
Give <root> as a relative path: it is echoed in the output.";

fn main() -> ExitCode {
    let mut root: Option<String> = None;
    let mut packages = Vec::new();
    let mut out: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-p" | "--package" => match args.next() {
                Some(p) => packages.push(p),
                None => return usage("--package needs a name"),
            },
            "--out" => match args.next() {
                Some(p) => out = Some(p),
                None => return usage("--out needs a file"),
            },
            _ if a.starts_with('-') => return usage(&format!("unknown option {a}")),
            _ if root.is_none() => root = Some(a),
            _ => return usage("more than one root"),
        }
    }
    let Some(root) = root else { return usage("missing <root>") };
    match machsmith_detector::run(Path::new(&root), &root, &packages) {
        Ok(text) => {
            let written = match &out {
                Some(f) => std::fs::write(f, &text).map_err(|e| format!("cannot write {f}: {e}")),
                None => {
                    use std::io::Write;
                    std::io::stdout().write_all(text.as_bytes()).map_err(|e| format!("cannot write stdout: {e}"))
                }
            };
            match written {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("machsmith-detector: {e}");
                    ExitCode::from(1)
                }
            }
        }
        Err(e) => {
            eprintln!("machsmith-detector: {e}");
            ExitCode::from(1)
        }
    }
}

fn usage(msg: &str) -> ExitCode {
    eprintln!("machsmith-detector: {msg}\n{USAGE}");
    ExitCode::from(2)
}
