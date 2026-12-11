use super::{Cache, PyPath, Result, Store, Value, array, field, object, read, text, validate};
use std::collections::HashSet;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Scope {
    Explorer,
    Verify,
    Replay,
    All,
}

fn collect_pins(value: &Value, paths: &mut HashSet<String>) {
    match value {
        Value::Object(row) => {
            if row.get("sha256").is_some()
                && let Some(Value::Str(path)) =
                    row.get("preserved_path").or_else(|| row.get("path"))
            {
                paths.insert(path.clone());
            }
            for (_, child) in row.iter() {
                collect_pins(child, paths);
            }
        }
        Value::Array(rows) => {
            for child in rows {
                collect_pins(child, paths);
            }
        }
        _ => {}
    }
}

fn consumer_paths(root: &PyPath, scope: Scope) -> Result<HashSet<String>> {
    let mut paths = HashSet::new();
    let current = root.join(crate::current_grading::CURRENT.as_bytes());
    for name in [
        "references",
        "adjudications",
        "claims",
        "grades",
        "candidates",
        "credits",
        "validation-policy",
        "audits",
        "remedy-policy",
        "inventory",
    ] {
        let file = current.join(format!("{name}.json").as_bytes());
        if file.is_file() {
            collect_pins(&read(&file)?, &mut paths);
        }
    }
    let import = root.join(b"bench/import-manifest.json");
    if matches!(scope, Scope::Verify) {
        let mut calibration = HashSet::new();
        for path in &paths {
            if path.starts_with("bench/grading/current/impact-cards/") && path.ends_with(".json") {
                let card = super::confined(root, path)?;
                collect_pins(&read(&card)?, &mut calibration);
            }
        }
        paths.extend(calibration);
        if import.is_file() {
            collect_pins(&read(&import)?, &mut paths);
        }
        return Ok(paths);
    }
    let inventory = current.join(b"inventory.json");
    if !inventory.is_file() {
        return Ok(paths);
    }
    let selected = read(&inventory)?;
    let mut attempts = HashSet::new();
    for attempt in array(field(object(&selected)?, "attempts")?)? {
        attempts.insert(text(object(field(object(attempt)?, "record")?)?, "path")?);
    }
    let mut transcripts = |rows: &Value| -> Result<()> {
        for row in array(rows)? {
            let row = object(row)?;
            if attempts.contains(&text(row, "attempt")?) && text(row, "status")? == "verified" {
                paths.insert(text(row, "path")?);
            }
        }
        Ok(())
    };
    if import.is_file() {
        transcripts(field(object(&read(&import)?)?, "transcripts")?)?;
    }
    let runs = root.join(b"bench/runs");
    for run in crate::pyfs::names(runs.as_bytes()) {
        let mapping = runs.join(&run).join(b"transcripts.json");
        if mapping.is_file() {
            transcripts(&read(&mapping)?)?;
        }
    }
    Ok(paths)
}

pub fn fetch(
    store: &mut Store<'_>,
    root: &PyPath,
    manifest: Option<&PyPath>,
    scope: Scope,
    paths: Option<&[Vec<u8>]>,
    offline: bool,
    prune: bool,
) -> Result<()> {
    let cache = Cache::of(root)?;
    let selected = match scope {
        Scope::Explorer | Scope::Verify => consumer_paths(root, scope)?,
        _ => HashSet::new(),
    };
    let documents = match manifest {
        Some(path) => vec![path.clone()],
        None => super::manifest_paths(root),
    };
    for path in documents {
        let document = read(&path)?;
        let indexed = validate(&document, true)?;
        let scoped: Vec<_> = indexed
            .packages
            .iter()
            .flat_map(|package| &package.members)
            .filter(|member| match scope {
                Scope::Replay => {
                    member.path.starts_with("bench/regrading/")
                        && member.path.ends_with("/evidence.tar.gz")
                }
                _ => selected.contains(&member.path),
            })
            .map(|member| member.path.as_bytes().to_vec())
            .collect();
        let requested = if matches!(scope, Scope::All) {
            paths
        } else {
            Some(scoped.as_slice())
        };
        if requested.is_some_and(<[_]>::is_empty) {
            continue;
        }
        super::materialize_in(store, &document, root, requested, offline, &cache)?;
        if prune {
            super::prune_cache(&cache, &document, requested)?;
        }
    }
    Ok(())
}
