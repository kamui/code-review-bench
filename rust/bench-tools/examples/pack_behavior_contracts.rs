//! `cargo run --locked --example pack_behavior_contracts -- pack|unpack [DIRECTORY]` converts each behavior-contract
//! corpus between `<name>.json` and `<name>.json.gz`, in `tools/behavior_contracts` unless a directory is given.
//! Each conversion is read back before the source file is removed.

#[path = "../tests/behavior_contracts/packed.rs"]
mod packed;
#[path = "../tests/behavior_contracts/packer.rs"]
mod packer;

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::File::create_new(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => format!(
                "{} already exists. Move it aside before retrying",
                path.display()
            ),
            _ => format!("{}: {error}", path.display()),
        })
}

fn convert(plain: &Path, pack: bool) -> Result<(), String> {
    let gz = packed::packed_path(plain);
    let io = |error: std::io::Error| format!("{}: {error}", plain.display());
    if pack {
        let text = std::fs::read_to_string(plain).map_err(io)?;
        let payload = packer::pack(&text)?;
        if packed::expand(&payload)? != text {
            return Err(format!("{}: does not read back", plain.display()));
        }
        write_new(&gz, &packer::gzip(&payload)?)?;
        if packed::read_packed(&gz).map_err(io)? != text {
            return Err(format!("{}: does not read back", gz.display()));
        }
        std::fs::remove_file(plain).map_err(io)
    } else {
        let text = packed::read_packed(&gz).map_err(io)?;
        write_new(plain, text.as_bytes())?;
        std::fs::remove_file(&gz).map_err(io)
    }
}

fn run(pack: bool, directory: &Path) -> Result<(), String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    for name in names {
        let plain = if pack {
            Some(name.as_str())
        } else {
            name.strip_suffix(".gz")
        };
        if let Some(plain) = plain.filter(|plain| packer::packable(plain)) {
            convert(&directory.join(plain), pack)?;
            println!("{plain}");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let directory = args.get(1).map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/behavior_contracts"),
        PathBuf::from,
    );
    let pack = match args.first().map(String::as_str) {
        Some("pack") => true,
        Some("unpack") => false,
        _ => {
            eprintln!("usage: pack_behavior_contracts pack|unpack [DIRECTORY]");
            return ExitCode::from(2);
        }
    };
    match run(pack, &directory) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pack_behavior_contracts: {error}");
            ExitCode::FAILURE
        }
    }
}

#[test]
fn collisions_preserve_both_fixtures() {
    let dir = nix::unistd::mkdtemp(&std::env::temp_dir().join("pack-contracts-XXXXXX")).unwrap();
    let plain = dir.join("usage.v1.json");
    let gz = packed::packed_path(&plain);
    std::fs::write(&plain, "{}").unwrap();
    convert(&plain, true).unwrap();
    let original = std::fs::read(&gz).unwrap();
    let edited = br#"{"edited":true}"#;
    std::fs::write(&plain, edited).unwrap();

    for (pack, destination) in [(false, &plain), (true, &gz)] {
        let error = convert(&plain, pack).unwrap_err();
        assert!(error.contains(&format!("{} already exists", destination.display())));
        assert_eq!(std::fs::read(&plain).unwrap(), edited);
        assert_eq!(std::fs::read(&gz).unwrap(), original);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
