//! The shared clone every grading batch of one target mounts read-only at `clone/`: built once per recipe under
//! `<cache-root>/grading-bases/<target>.<head>.<recipe>/` by the provisioner and the command profile's post-clone
//! steps, and reused only while its receipt and clean checkout still verify.
//!
//! The base is built where it stays, because post-clone steps write absolute paths of the clone and its cache into
//! the checkout (links and package-manager shims); the grading sandbox shows it at that path too.

use crate::current_grading::{Failure, R};
use crate::grade::provision::remove_tree;
use crate::pyjson::{self, Dumps, Duplicates, Object, Value};
use crate::sha256;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "linux")]
pub(crate) mod snapshot;

pub const RECEIPT: &str = "base-receipt.json";
const CONTRACT: &str = "grading-base/v2";

/// A verified base: its clone and the SHA-256 of its receipt.
pub struct Base {
    pub clone: PathBuf,
    pub receipt_sha256: String,
}

fn text(value: &str) -> Value {
    Value::Str(value.to_string())
}

fn object(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn field<'v>(value: &'v Value, key: &str) -> &'v Value {
    value
        .as_object()
        .and_then(|object| object.get(key))
        .unwrap_or(&Value::Null)
}

fn canonical(value: &Value) -> String {
    pyjson::dumps(
        value,
        &Dumps {
            sort_keys: true,
            ..Dumps::default()
        },
    )
}

fn input(message: String) -> Failure {
    Failure::Input(message)
}

/// What the base's bytes depend on: the pinned revision, the provisioning block without its measurement record,
/// and the command profile's post-clone steps and dependency supplement.
pub fn recipe(target: &Value, command_policy: &Value) -> Value {
    let provisioning = match field(target, "provisioning") {
        Value::Object(block) => Value::Object(
            block
                .iter()
                .filter(|(key, _)| key.as_str() != "platform")
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect::<Object>(),
        ),
        other => other.clone(),
    };
    let contract = CONTRACT;
    #[cfg(target_os = "linux")]
    let contract = if snapshot::enabled() {
        "grading-base/v3-readonly"
    } else {
        contract
    };
    object(vec![
        ("contract", text(contract)),
        ("target", field(target, "id").clone()),
        ("head", field(target, "head").clone()),
        ("base_sha", field(target, "base_sha").clone()),
        (
            "local_base_branch",
            field(target, "local_base_branch").clone(),
        ),
        ("merge_base", field(target, "merge_base").clone()),
        (
            "diff_manifest_sha256",
            field(target, "diff_manifest_sha256").clone(),
        ),
        ("provisioning", provisioning),
        ("post_clone", field(command_policy, "post_clone").clone()),
        (
            "dependency_supplement",
            field(command_policy, "dependency_supplement").clone(),
        ),
    ])
}

/// `<target>.<head>.<first 16 hex digits of the recipe's SHA-256>`.
fn name(recipe: &Value) -> R<String> {
    let part = |key: &str| {
        field(recipe, key)
            .as_str()
            .filter(|part| {
                !part.is_empty() && !part.contains(['/', '\0']) && !part.starts_with('.')
            })
            .map(str::to_string)
            .ok_or_else(|| {
                input(format!(
                    "target.json gives no usable {key} for a shared clone"
                ))
            })
    };
    let digest = sha256::hex_digest(canonical(recipe).as_bytes());
    Ok(format!(
        "{}.{}.{}",
        part("target")?,
        part("head")?,
        &digest[..16]
    ))
}

fn git(clone: &Path, arguments: &[&str]) -> Result<String, String> {
    let done = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(clone)
        .args(arguments)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !done.status.success() {
        return Err(format!(
            "git {} failed: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim().to_string())
}

fn outputs_sha256(clone: &Path) -> Result<String, String> {
    use std::io::{self, Read};
    use std::os::unix::fs::MetadataExt;

    fn visit(
        path: &Path,
        clone: &Path,
        hash: &mut sha256::Sha256,
        buffer: &mut [u8],
    ) -> io::Result<()> {
        let meta = std::fs::symlink_metadata(path)?;
        hash.update(path.as_os_str().as_bytes());
        hash.update(b"\0");
        hash.update(&meta.mode().to_be_bytes());
        if meta.is_dir() {
            let mut entries = std::fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                if path != clone || entry.file_name() != ".git" {
                    visit(&entry.path(), clone, hash, buffer)?;
                }
            }
        } else if meta.is_symlink() {
            hash.update(std::fs::read_link(path)?.as_os_str().as_bytes());
            hash.update(b"\0");
        } else if meta.is_file() {
            let mut file = std::fs::File::open(path)?;
            let mut content = sha256::Sha256::new();
            loop {
                let n = file.read(buffer)?;
                if n == 0 {
                    break;
                }
                content.update(&buffer[..n]);
            }
            hash.update(&content.finalize());
        } else {
            return Err(io::Error::other(format!(
                "unsupported file {}",
                path.display()
            )));
        }
        Ok(())
    }

    let mut hash = sha256::Sha256::new();
    let mut buffer = vec![0; 65536];
    for path in [
        clone.to_owned(),
        clone.with_file_name("clone-cache"),
        clone.with_file_name("clone-work"),
    ] {
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => visit(&path, clone, &mut hash, &mut buffer)
                .map_err(|error| format!("cannot hash {}: {error}", path.display()))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound && path != clone => continue,
            _ => return Err(format!("expected a directory at {}", path.display())),
        }
    }
    Ok(sha256::hex(&hash.finalize()))
}

/// Why the base's clone no longer matches its receipt: another revision or tree, or a changed checkout.
fn checkout_problem(clone: &Path, receipt: &Value, full: bool) -> Option<String> {
    let check = || -> Result<Option<String>, String> {
        if !field(receipt, "head").py_eq(field(field(receipt, "recipe"), "head")) {
            return Ok(Some("its HEAD differs from the target revision".into()));
        }
        if Some(git(clone, &["rev-parse", "HEAD"])?.as_str()) != field(receipt, "head").as_str() {
            return Ok(Some("its HEAD is not the head its receipt records".into()));
        }
        let recipe = field(receipt, "recipe");
        let branch = field(recipe, "local_base_branch")
            .as_str()
            .ok_or("missing local base branch")?;
        for (name, pin) in [(branch, "merge_base"), ("review-head", "head")] {
            let reference = format!("refs/heads/{name}");
            let actual = git(clone, &["show-ref", "--verify", "--hash", &reference])?;
            if Some(actual.as_str()) != field(recipe, pin).as_str() {
                return Ok(Some(format!("{reference} differs from the target {pin}")));
            }
        }
        if Some(git(clone, &["rev-parse", "HEAD^{tree}"])?.as_str())
            != field(receipt, "tree_id").as_str()
        {
            return Ok(Some("its tree is not the tree its receipt records".into()));
        }
        if full && !git(clone, &["status", "--porcelain", "--untracked-files=all"])?.is_empty() {
            return Ok(Some("its working tree changed".into()));
        }
        Ok(None)
    };
    check().unwrap_or_else(Some)
}

fn problem(clone: &Path, receipt: &Value, digest: &str) -> Option<String> {
    #[cfg(target_os = "linux")]
    let check = match snapshot::Check::begin(clone) {
        Ok(check) => check,
        Err(error) => return Some(error.to_string()),
    };
    #[cfg(target_os = "linux")]
    let full = check.full;
    #[cfg(not(target_os = "linux"))]
    let full = {
        eprintln!(
            "shared base {}: full verification per batch ({digest})",
            clone.display()
        );
        true
    };
    if let Some(error) = checkout_problem(clone, receipt, full) {
        return Some(error);
    }
    if full {
        match outputs_sha256(clone) {
            Ok(hash) if Some(hash.as_str()) == field(receipt, "outputs_sha256").as_str() => (),
            Ok(_) => return Some("its post-clone outputs or cache changed".into()),
            Err(error) => return Some(error),
        }
    }
    #[cfg(target_os = "linux")]
    if let Err(error) = check.finish(digest) {
        return Some(error.to_string());
    }
    None
}

fn read_receipt(path: &Path) -> R<(Vec<u8>, Value)> {
    let raw = std::fs::read(path).map_err(|error| input(format!("{}: {error}", path.display())))?;
    let value = std::str::from_utf8(&raw)
        .map_err(|error| error.to_string())
        .and_then(|text| pyjson::loads(text, Duplicates::KeepLast).map_err(|e| e.to_string()))
        .map_err(|error| input(format!("{}: {error}", path.display())))?;
    Ok((raw, value))
}

/// The problem with the shared clone a command policy names, against the receipt SHA-256 it pins.
pub fn pinned_problem(command_policy: &Value) -> Option<String> {
    let shared = field(command_policy, "shared_clone");
    if matches!(shared, Value::Null) {
        return None;
    }
    let Some(source) = field(shared, "source").as_str().map(PathBuf::from) else {
        return Some("invalid shared clone source".into());
    };
    if source.file_name() != Some("clone".as_ref()) || !source.is_absolute() {
        return Some("invalid shared clone source".into());
    }
    let receipt_path = source.with_file_name(RECEIPT);
    let Ok((raw, receipt)) = read_receipt(&receipt_path) else {
        return Some("the shared clone's receipt is unreadable".into());
    };
    let digest = sha256::hex_digest(&raw);
    if Some(digest.as_str()) != field(shared, "receipt_sha256").as_str() {
        return Some("the shared clone's receipt changed after preparation".into());
    }
    problem(&source, &receipt, &digest)
        .map(|problem| format!("the shared clone changed: {problem}"))
}

/// The verified base for `recipe` under `cache_root`, built by `build` into its `clone` when none exists yet. A
/// lock per base lets other targets' bases build meanwhile; a base whose receipt is missing is an interrupted
/// build and is built again, but one that fails verification is refused rather than replaced.
pub fn ensure(cache_root: &Path, recipe: &Value, build: impl FnOnce(&Path) -> R<Value>) -> R<Base> {
    let store = crate::review_isolation::resolve(cache_root).join("grading-bases");
    std::fs::create_dir_all(&store)
        .map_err(|error| input(format!("cannot create {}: {error}", store.display())))?;
    let name = name(recipe)?;
    let lock_path = store.join(format!("{name}.lock"));
    let file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&lock_path)
        .map_err(|error| input(format!("cannot lock {}: {error}", lock_path.display())))?;
    let _lock = nix::fcntl::Flock::lock(file, nix::fcntl::FlockArg::LockExclusive)
        .map_err(|(_, error)| input(format!("cannot lock {}: {error}", lock_path.display())))?;
    let directory = store.join(&name);
    let clone = directory.join("clone");
    let receipt_path = directory.join(RECEIPT);
    let refused = |problem: String| {
        input(format!(
            "shared clone {}: {problem}; inspect it, then remove it to rebuild",
            directory.display()
        ))
    };
    if receipt_path.is_file() {
        let (raw, receipt) = read_receipt(&receipt_path)?;
        if !field(&receipt, "recipe").py_eq(recipe) {
            return Err(refused("its receipt records another recipe".into()));
        }
        let digest = sha256::hex_digest(&raw);
        if let Some(problem) = problem(&clone, &receipt, &digest) {
            return Err(refused(problem));
        }
        return Ok(Base {
            clone,
            receipt_sha256: digest,
        });
    }
    #[cfg(target_os = "linux")]
    snapshot::allow_build(&clone).map_err(|e| refused(e.to_string()))?;
    let remove = || remove_tree(directory.as_os_str().as_bytes()).map_err(input);
    remove()?;
    std::fs::create_dir(&directory)
        .map_err(|error| input(format!("cannot create {}: {error}", directory.display())))?;
    let provisioning = match build(&clone) {
        Ok(record) => record,
        Err(failure) => {
            remove()?;
            return Err(failure);
        }
    };
    #[cfg(target_os = "linux")]
    let check = {
        if snapshot::enabled()
            && let Err(error) = snapshot::protect(&clone)
        {
            eprintln!(
                "shared base {}: cannot protect outputs ({error})",
                clone.display()
            );
        }
        snapshot::Check::begin(&clone).map_err(|e| refused(e.to_string()))?
    };
    let revision = |arguments: &[&str]| git(&clone, arguments).map_err(refused);
    let receipt = object(vec![
        ("contract", field(recipe, "contract").clone()),
        ("recipe", recipe.clone()),
        ("head", text(&revision(&["rev-parse", "HEAD"])?)),
        ("tree_id", text(&revision(&["rev-parse", "HEAD^{tree}"])?)),
        (
            "outputs_sha256",
            text(&outputs_sha256(&clone).map_err(refused)?),
        ),
        ("provisioning", provisioning),
        ("created_at", text(&crate::normalize_review::utc_now())),
    ]);
    if let Some(problem) = checkout_problem(&clone, &receipt, true) {
        return Err(refused(problem));
    }
    let raw = format!(
        "{}\n",
        pyjson::dumps(
            &receipt,
            &Dumps {
                indent: Some(2),
                sort_keys: true,
                ..Dumps::default()
            }
        )
    );
    let temporary = directory.join(format!("{RECEIPT}.tmp"));
    std::fs::write(&temporary, &raw)
        .and_then(|()| std::fs::rename(&temporary, &receipt_path))
        .map_err(|error| input(format!("cannot write {}: {error}", receipt_path.display())))?;
    let receipt_sha256 = sha256::hex_digest(raw.as_bytes());
    #[cfg(target_os = "linux")]
    check
        .finish(&receipt_sha256)
        .map_err(|e| refused(e.to_string()))?;
    Ok(Base {
        clone,
        receipt_sha256,
    })
}

#[cfg(test)]
mod tests;
