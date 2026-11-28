//! machsmith-hotsym: the symboliser the hot join uses.
//!
//! `machsmith-hotsym frames <binary>`: reads file addresses (hex, one per line) from stdin and
//! prints, for each, a line `A <hex>` followed by one line per frame, innermost first:
//! `F <function>\t<file>\t<line>`. Inlined frames come first; the last frame is the physical
//! function. `<file>` and `<line>` are empty when the debug info has none. An address with no
//! debug info has no `F` lines.
//!
//! `machsmith-hotsym demangle`: reads symbol names from stdin, prints one demangled name per
//! line (unchanged when it is not a Rust symbol).
//!
//! Function names are demangled without hashes or crate disambiguators.

use object::{Object, ObjectSection};
use std::borrow::Cow;
use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::rc::Rc;

fn demangle(raw: &str) -> String {
    format!("{:#}", rustc_demangle::demangle(raw))
}

fn frames(binary: &str) -> Result<(), String> {
    let data = std::fs::read(binary).map_err(|e| format!("cannot read {binary}: {e}"))?;
    let file = object::File::parse(&*data).map_err(|e| format!("cannot parse {binary}: {e}"))?;
    let endian = if file.is_little_endian() { gimli::RunTimeEndian::Little } else { gimli::RunTimeEndian::Big };
    let load = |id: gimli::SectionId| -> Result<gimli::EndianRcSlice<gimli::RunTimeEndian>, String> {
        let bytes: Cow<[u8]> = match file.section_by_name(id.name()) {
            Some(s) => s.uncompressed_data().map_err(|e| format!("section {}: {e}", id.name()))?,
            None => Cow::Borrowed(&[]),
        };
        Ok(gimli::EndianRcSlice::new(Rc::from(&*bytes), endian))
    };
    let has_info = file.section_by_name(".debug_info").is_some_and(|s| s.size() > 0);
    if !has_info {
        return Err(format!("{binary} has no .debug_info section: no debug info to read"));
    }
    let dwarf = gimli::Dwarf::load(load)?;
    let ctx = addr2line::Context::from_dwarf(dwarf).map_err(|e| format!("debug info of {binary}: {e}"))?;

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let text = line.trim().trim_start_matches("0x");
        if text.is_empty() {
            continue;
        }
        let addr = u64::from_str_radix(text, 16).map_err(|_| format!("not a hex address: {line}"))?;
        writeln!(out, "A {addr:x}").map_err(|e| e.to_string())?;
        // Debug info kept outside the binary (split DWARF) is an error, not an empty answer.
        let mut iter = match ctx.find_frames(addr) {
            addr2line::LookupResult::Output(r) => r.map_err(|e| format!("debug info at {addr:x}: {e}"))?,
            addr2line::LookupResult::Load { .. } => {
                return Err(format!(
                    "{binary} keeps debug info in separate .dwo/.dwp files (split DWARF) at {addr:x}: not supported"
                ));
            }
        };
        loop {
            let frame = match iter.next().map_err(|e| format!("debug info at {addr:x}: {e}"))? {
                Some(f) => f,
                None => break,
            };
            let name = match &frame.function {
                Some(f) => demangle(&f.raw_name().map_err(|e| format!("function name at {addr:x}: {e}"))?),
                None => String::new(),
            };
            let (file, line) = match &frame.location {
                Some(l) => (l.file.unwrap_or(""), l.line.map(|n| n.to_string()).unwrap_or_default()),
                None => ("", String::new()),
            };
            let clean = |s: &str| s.replace(['\t', '\n'], " ");
            writeln!(out, "F {}\t{}\t{}", clean(&name), clean(file), line).map_err(|e| e.to_string())?;
        }
    }
    out.flush().map_err(|e| e.to_string())
}

fn demangle_all() -> Result<(), String> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        writeln!(out, "{}", demangle(line.trim_end())).map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        ["frames", binary] => frames(binary),
        ["demangle"] => demangle_all(),
        _ => {
            eprintln!("usage: machsmith-hotsym frames <binary> < addresses\n       machsmith-hotsym demangle < names");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("machsmith-hotsym: {e}");
            ExitCode::from(1)
        }
    }
}
