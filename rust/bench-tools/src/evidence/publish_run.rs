//! `evidence publish-run`: publish what the named finished runs hold and release storage lacks, in one release.
//!
//! It maps the run's archives with [`collect`], selects each transcript archive and raw log that no manifest holds and
//! each dependency cache archive the runs used that no manifest holds, then packs, publishes, verifies and writes the
//! receipt with [`publication`] and [`restoration_receipt`], whose refusals all apply. A cache archive must pass the
//! redaction check too. The name takes the first
//! version, `-v1` on, without a manifest, so an interrupted publication resumes under the same release tag and a run
//! that gained a record publishes only that record.
//!
//! Git keeps no hash of a raw log. When the record names its session, a log that does not is refused as another file.

use super::pinned::{self, EXCEPTIONS, Published, get, load, text};
use super::runs::{self, Need, RUNS, Run};
use super::{
    Result, Store, Upload, collect, digest, make_dirs, parent, publication, restoration_receipt,
    violation,
};
use crate::provision;
use crate::pyfs;
use crate::pyjson::{Object, Value};
use crate::pytext::PyPath;
use crate::redaction::Rules;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const REPOSITORY: &str = "kamui/code-review-bench";
/// Ignored by Git; holds a package only until it is published and verified.
const STAGING: &str = ".cache/evidence/publish";
/// The keys under which Claude, Codex and Antigravity streams name their session.
const SESSION_KEYS: [&str; 3] = ["\"session_id\"", "\"thread_id\"", "\"conversation_id\""];
const REPLACED: &str = "dependency cache rebuilt: replacement manifest ";

pub struct Options {
    /// Run directories under `bench/runs/` of the repository.
    pub runs: Vec<PathBuf>,
    /// The release and manifest name without its version; one run's own id by default.
    pub name: Option<String>,
    pub cache_root: PathBuf,
    pub part_bytes: String,
    pub dry_run: bool,
}

/// A file to publish and the hash a tracked record pins for it, if one does.
struct Item {
    source: PathBuf,
    path: String,
    kind: &'static str,
    sha256: Option<String>,
}

fn py(path: &Path) -> PyPath {
    PyPath::new(path.as_os_str().as_bytes())
}

fn string(value: impl Into<String>) -> Value {
    Value::Str(value.into())
}

fn object(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect::<Object>(),
    )
}

fn run_id(root: &Path, given: &Path) -> Result<String> {
    let id = given
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    let given = root.join(given);
    let expected = root.join(RUNS).join(&id);
    let resolved = |path: &Path| pyfs::resolve(path.as_os_str().as_bytes());
    if id.is_empty() || !expected.is_dir() || resolved(&given) != resolved(&expected) {
        return Err(violation(format!(
            "not a run directory of this repository: {}",
            given.display()
        )));
    }
    Ok(id)
}

fn publishable(root: &Path, id: &str) -> Result<Run> {
    if let Some(exception) = runs::exceptions(root)?.get(id) {
        return Err(violation(format!(
            "{id} is listed as unpublished in {EXCEPTIONS}: {}",
            exception.reason
        )));
    }
    let run = runs::read(root, id)?;
    if !run.finished() {
        return Err(violation(format!(
            "{id} is not finished: {} of {} planned cells have a valid review. If it stopped for good, close it with bench/tools/bench-tools evidence collect --run {RUNS}/{id}",
            run.reviewed, run.planned
        )));
    }
    Ok(run)
}

/// The cache archives the run's records used, by hash, with their targets. One `unpublished.json` lists is left out.
fn caches(root: &Path, run: &Run, found: &mut BTreeMap<String, String>) -> Result<()> {
    let excused = pinned::exceptions(root)?;
    let pins = pinned::pins(root)?;
    for record in &run.records {
        let Some(target) = get(&record.document, "cell").and_then(|cell| text(cell, "target"))
        else {
            continue;
        };
        let replaced = get(&record.document, "notes")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .find_map(|note| {
                note.as_str()?
                    .strip_prefix(REPLACED)?
                    .split_once(" sha256 ")
            });
        let file = match replaced {
            None => format!("bench/targets/{target}/target.json"),
            Some((recorded, sha256)) => {
                let file = recorded
                    .rfind("docs/research/")
                    .map_or(recorded, |start| &recorded[start..]);
                if digest(&py(&root.join(file)))? != sha256 {
                    return Err(violation(format!(
                        "{file} is not the replacement manifest {}/{} used",
                        run.id, record.id
                    )));
                }
                file.to_string()
            }
        };
        let listed: BTreeSet<String> = if replaced.is_some() {
            get(&load(root, &file)?, "targets")
                .and_then(Value::as_array)
                .unwrap_or_default()
                .iter()
                .filter(|entry| text(entry, "target") == Some(target))
                .filter_map(|entry| Some(text(entry, "sha256")?.to_string()))
                .collect()
        } else {
            pins.iter()
                .filter(|pin| pin.file == file)
                .map(|pin| pin.sha256.clone())
                .collect()
        };
        for sha256 in listed {
            if !excused
                .iter()
                .any(|pin| pin.file == file && pin.sha256 == sha256)
            {
                found.insert(sha256, target.to_string());
            }
        }
    }
    Ok(())
}

/// The session a record says its client ran: the runner's own record, else the `session=` of its dispatch line.
fn recorded_session(root: &Path, folder: &str) -> Result<Option<String>> {
    let record = format!("{folder}/skill-attempt.json");
    if root.join(&record).is_file() {
        return Ok(text(&load(root, &record)?, "root_session_id")
            .filter(|session| !session.is_empty())
            .map(ToString::to_string));
    }
    let dispatch = std::fs::read(root.join(folder).join("dispatch.txt")).unwrap_or_default();
    Ok(String::from_utf8_lossy(&dispatch)
        .split_whitespace()
        .find_map(|word| word.strip_prefix("session="))
        .map(ToString::to_string))
}

/// Refuse a raw log that does not name its record's session. A client that failed may have printed no session at all.
fn check_log(root: &Path, folder: &str, log: &Path, valid: bool) -> Result<()> {
    let Some(session) = recorded_session(root, folder)? else {
        return Ok(());
    };
    let data = std::fs::read(log)
        .map_err(|error| super::os_failure(&error, log.as_os_str().as_bytes()))?;
    let names = |text: &str| {
        data.windows(text.len())
            .any(|window| window == text.as_bytes())
    };
    if names(&session) || !valid && !SESSION_KEYS.iter().any(|key| names(key)) {
        return Ok(());
    }
    Err(violation(format!(
        "changed evidence: {} does not name the session of its record",
        log.display()
    )))
}

fn items(
    root: &Path,
    runs: &[Run],
    published: &Published,
    cache_root: &Path,
) -> Result<(Vec<Item>, Vec<String>)> {
    let mut items = Vec::new();
    let mut subjects = Vec::new();
    let mut absent = Vec::new();
    let mut archives = BTreeMap::new();
    for run in runs {
        for record in &run.records {
            let before = items.len();
            for need in record.needs.iter().filter(|need| !published.holds(need)) {
                let (path, sha256) = match need {
                    Need::Archive { lost: true, .. } => continue,
                    Need::Archive { path, sha256, .. } => (path, Some(sha256.clone())),
                    Need::Log { path } => (path, None),
                };
                let mut source = root.join(path);
                if !source.is_file()
                    && sha256.is_some()
                    && let Some(recorded) = get(&record.document, "transcript_archive")
                        .and_then(|archive| text(archive, "path"))
                        .and_then(|recorded| collect::recorded_path(root, recorded))
                {
                    // A dry run does not collect the archive into the checkout.
                    source = recorded;
                }
                if !source.is_file() {
                    absent.push(path.clone());
                    continue;
                }
                if sha256.is_none() {
                    let folder = format!("{RUNS}/{}/{}", run.id, record.id);
                    let valid = text(&record.document, "disposition") == Some("valid completed");
                    check_log(root, &folder, &source, valid)?;
                }
                items.push(Item {
                    source,
                    path: path.clone(),
                    kind: "evidence",
                    sha256,
                });
            }
            if items.len() > before {
                let id = record.id.strip_prefix("attempts/").unwrap_or(&record.id);
                subjects.push(format!("{}/{id}", run.id));
            }
        }
        caches(root, run, &mut archives)?;
    }
    for (sha256, target) in archives {
        if published.hashes.contains(&sha256) {
            continue;
        }
        let source = provision::archive_path(cache_root, &target, Some(&sha256));
        if !source.is_file() {
            absent.push(format!(
                "cache archive {sha256} of {target} in {}",
                cache_root.display()
            ));
            continue;
        }
        let path = format!("artifacts/reproducibility/archives/{target}.{sha256}.tar.gz");
        subjects.push(format!("dependency-cache/{target}"));
        items.push(Item {
            source,
            path,
            kind: "reproducibility",
            sha256: Some(sha256),
        });
    }
    if !absent.is_empty() {
        return Err(violation(format!(
            "{} evidence files are missing, the first of them:\n  {}",
            absent.len(),
            absent[..absent.len().min(10)].join("\n  ")
        )));
    }
    subjects.sort();
    subjects.dedup();
    Ok((items, subjects))
}

fn select(
    items: &[Item],
    subjects: Vec<String>,
    tag: &str,
    output: &PyPath,
    options: &Options,
    root: &Path,
    rules: &Rules,
) -> Result<publication::Selected> {
    let files = items
        .iter()
        .map(|item| {
            object(vec![
                ("source", string(item.source.to_string_lossy())),
                ("path", string(&item.path)),
                ("kind", string(item.kind)),
            ])
        })
        .collect();
    let selection = object(vec![
        ("repository", string(REPOSITORY)),
        ("tag", string(tag)),
        (
            "subjects",
            Value::Array(subjects.into_iter().map(string).collect()),
        ),
        ("files", Value::Array(files)),
    ]);
    let selected =
        publication::select_with(&selection, output, &options.part_bytes, &py(root), rules)?;
    for (item, input) in items.iter().zip(&selected.inputs) {
        // `select_with` reads only evidence, and the standing authorization covers a cache only when it is clean.
        if item.kind == "reproducibility" {
            let data = std::fs::read(&item.source)
                .map_err(|error| super::os_failure(&error, item.source.as_os_str().as_bytes()))?;
            publication::redacted_already(&data, &item.source.display().to_string(), rules)
                .map_err(|error| {
                    violation(format!(
                        "{}\na record pins this cache archive, so it cannot be redacted: publish it under an approval of its own, or list its hash in {EXCEPTIONS}",
                        error.message()
                    ))
                })?;
        }
        if item
            .sha256
            .as_ref()
            .is_some_and(|sha256| *sha256 != input.member.sha256)
        {
            return Err(violation(format!(
                "changed evidence: {} is not the file its record pins",
                item.source.display()
            )));
        }
    }
    Ok(selected)
}

/// Create the release unless it exists. A failed command may still have created it, so the release is read again
/// rather than created twice.
fn ensure_release(store: &mut Store<'_>, tag: &str) -> Result<()> {
    if store.remote.has_release(REPOSITORY, tag)? {
        return Ok(());
    }
    if let Upload::Failed(error) = store.remote.create_release(REPOSITORY, tag)?
        && !store.remote.has_release(REPOSITORY, tag)?
    {
        return Err(error);
    }
    Ok(())
}

fn manifest_path(name: &str) -> String {
    format!("bench/evidence/manifests/{name}.json")
}

fn receipt_path(name: &str) -> String {
    format!("bench/evidence/receipts/{name}-restoration.json")
}

fn remove_staging(root: &Path, name: &str) -> Result<()> {
    let staging = root.join(STAGING).join(name);
    match std::fs::remove_dir_all(&staging) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(super::os_failure(&error, staging.as_os_str().as_bytes()))
        }
        _ => Ok(()),
    }
}

/// Verify each published version of `name` that has no receipt, write the receipt and drop the version's local
/// package. Returns the files to commit.
fn settle(store: &mut Store<'_>, root: &Path, name: &str) -> Result<Vec<String>> {
    let mut written = Vec::new();
    for version in 1.. {
        let name = format!("{name}-v{version}");
        let manifest = manifest_path(&name);
        if !root.join(&manifest).is_file() {
            break;
        }
        let receipt = receipt_path(&name);
        if !root.join(&receipt).is_file() {
            restoration_receipt(store, &py(&root.join(&manifest)), &py(&root.join(&receipt)))?;
            written.extend([manifest, receipt]);
        }
        remove_staging(root, &name)?;
    }
    Ok(written)
}

pub fn publish_run(
    store: &mut Store<'_>,
    root: &Path,
    options: &Options,
    rules: &Rules,
) -> Result<String> {
    if rules.values_file().is_none() {
        return Err(violation(
            "the redaction values file is missing, so the redaction check cannot find listed values; see docs/evidence-storage.md#rules",
        ));
    }
    let ids = options
        .runs
        .iter()
        .map(|run| run_id(root, run))
        .collect::<Result<BTreeSet<String>>>()?;
    let name = match (&options.name, ids.first()) {
        (Some(name), Some(_)) => name.clone(),
        (None, Some(id)) if ids.len() == 1 => id.clone(),
        _ => {
            return Err(violation(
                "--name is required to publish several runs together",
            ));
        }
    };
    if name.is_empty()
        || name.starts_with(['.', '-'])
        || name.contains("..")
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    {
        return Err(violation(format!("not a plain release name: {name}")));
    }
    let mut runs = Vec::new();
    for id in &ids {
        let mut run = publishable(root, id)?;
        if !options.dry_run && run.records.iter().any(|record| record.unmapped) {
            let directory = root.join(RUNS).join(id);
            collect::collect(store, &py(root), directory.as_os_str().as_bytes(), &[]).map_err(
                |failure| violation(String::from_utf8_lossy(failure.message()).into_owned()),
            )?;
            run = runs::read(root, id)?;
        }
        runs.push(run);
    }
    let published = Published::load(root)?;
    let (items, subjects) = items(root, &runs, &published, &root.join(&options.cache_root))?;
    let mappings: Vec<String> = ids
        .iter()
        .map(|id| format!("{RUNS}/{id}/transcripts.json"))
        .collect();
    let mut remaining = String::new();
    for run in &runs {
        let lost = run
            .records
            .iter()
            .flat_map(|record| &record.needs)
            .filter(|need| {
                matches!(need, Need::Archive { lost: true, .. }) && !published.holds(need)
            })
            .count();
        if lost > 0 {
            let _ = write!(
                remaining,
                "\nno copy holds {lost} transcript archives of {}; list the run in {EXCEPTIONS} with that reason",
                run.id
            );
        }
    }
    if items.is_empty() {
        let written = if options.dry_run {
            Vec::new()
        } else {
            settle(store, root, &name)?
        };
        return Ok(if written.is_empty() {
            format!("publish-run: nothing left to publish{remaining}")
        } else {
            format!(
                "publish-run: verified\ncommit {} {}{remaining}",
                written.join(" "),
                mappings.join(" ")
            )
        });
    }
    let version = (1..)
        .map(|version| format!("{name}-v{version}"))
        .find(|version| !root.join(manifest_path(version)).is_file())
        .expect("the versions do not end");
    let tag = format!("evidence-{version}");
    let output = if options.dry_run {
        root.join(STAGING).join(format!("{version}.dry-run"))
    } else {
        // Left by an interruption. The same files pack to the same bytes, so an asset already uploaded is found.
        remove_staging(root, &version)?;
        root.join(STAGING).join(&version)
    };
    let count = |matches: &dyn Fn(&Item) -> bool| items.iter().filter(|item| matches(item)).count();
    let logs = count(&|item| item.sha256.is_none());
    let caches = count(&|item| item.kind == "reproducibility");
    let selected = select(&items, subjects, &tag, &py(&output), options, root, rules)?;
    let bytes: u64 = selected.inputs.iter().map(|input| input.member.bytes).sum();
    let what = format!(
        "{} transcript archives, {logs} raw logs and {caches} cache archives ({bytes} bytes) in release {tag} of {REPOSITORY}",
        items.len() - logs - caches
    );
    if options.dry_run {
        return Ok(format!(
            "publish-run: dry run, nothing uploaded or written; would publish {what}{remaining}"
        ));
    }
    make_dirs(&parent(&py(&output)))?;
    publication::write(store.disk, selected, &py(&output))?;
    ensure_release(store, &tag)?;
    let manifest = manifest_path(&version);
    publication::publish_with(
        store,
        &py(&output.join("manifest.json")),
        &py(&root.join(&manifest)),
        rules,
    )?;
    let written = settle(store, root, &name)?;
    Ok(format!(
        "publish-run: published and verified {what}\ncommit {} {}{remaining}",
        written.join(" "),
        mappings.join(" ")
    ))
}
