//! Reads an IGC file, or each `.igc` and `.igc.gz` file in a folder and its
//! subfolders, and prints the line errors and a summary.
//!
//! The summary counts the line errors by record type and kind. A line that
//! starts with a byte other than a record letter, `A` to `N` or `X`, counts as
//! `other`, and a blank line counts as `blank`. The example reads the files
//! with `Policy::lenient()`, or with `Policy::strict()` when the arguments
//! include `--strict`.
//!
//! ```text
//! cargo run --release --example parse -- [--strict] [--quiet] PATH
//! ```

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{fs, io};

use clap::Parser;
use flate2::read::GzDecoder;
use igcfile::{Policy, Reader};

/// Parses IGC files and prints their line errors.
#[derive(Debug, Parser)]
#[command(about)]
struct Options {
    /// Read with `Policy::strict()` instead of `Policy::lenient()`
    #[arg(long)]
    strict: bool,

    /// Print only the summary
    #[arg(long)]
    quiet: bool,

    /// An IGC file, or a folder to search for `.igc` and `.igc.gz` files
    path: PathBuf,
}

fn main() -> ExitCode {
    let options = Options::parse();
    let policy = if options.strict {
        Policy::strict()
    } else {
        Policy::lenient()
    };
    let mut paths = Vec::new();
    if let Err(error) = collect_paths(&options.path, &mut paths) {
        eprintln!("{}: {error}", options.path.display());
        return ExitCode::FAILURE;
    }
    let mut summary = BTreeMap::new();
    let (mut files_with_errors, mut lines) = (0, 0);
    for path in &paths {
        let bytes = match read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("{}: {error}", path.display());
                continue;
            }
        };
        let mut has_errors = false;
        for line in Reader::new(bytes, policy) {
            lines += 1;
            let Err(error) = line else { continue };
            has_errors = true;
            let record_type = match error.record_type {
                Some(letter @ (b'A'..=b'N' | b'X')) => char::from(letter).to_string(),
                Some(_) => "other".into(),
                None => "blank".into(),
            };
            *summary
                .entry((record_type, error.kind.to_string()))
                .or_insert(0) += 1;
            if !options.quiet {
                println!("{}:{}: {}", path.display(), error.line_number, error.kind);
            }
        }
        files_with_errors += usize::from(has_errors);
    }
    println!(
        "{} files, {files_with_errors} with errors, {lines} lines",
        paths.len()
    );
    for ((record_type, kind), count) in summary {
        println!("{count:>9} {record_type:<5} {kind}");
    }
    ExitCode::SUCCESS
}

/// Adds `path` when it isn't a folder.
///
/// Otherwise adds the IGC files in the folder and its subfolders, sorted by
/// path.
fn collect_paths(path: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    if !path.is_dir() {
        paths.push(path.to_owned());
        return Ok(());
    }
    let mut entries = fs::read_dir(path)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            collect_paths(&entry, paths)?;
        } else if is_igc_file(&entry) {
            paths.push(entry);
        }
    }
    Ok(())
}

/// Whether the name ends with `.igc` or `.igc.gz`, in upper or lower case.
fn is_igc_file(path: &Path) -> bool {
    let name = path.to_string_lossy().to_ascii_lowercase();
    name.ends_with(".igc") || name.ends_with(".igc.gz")
}

/// The bytes of the file, decompressed with gzip when its name ends with
/// `.gz` in upper or lower case.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    if !path.to_string_lossy().to_ascii_lowercase().ends_with(".gz") {
        return Ok(bytes);
    }
    let mut decompressed = Vec::new();
    GzDecoder::new(&bytes[..]).read_to_end(&mut decompressed)?;
    Ok(decompressed)
}
