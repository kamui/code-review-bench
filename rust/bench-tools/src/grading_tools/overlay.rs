use super::*;

const NATIVE: &str = "bwrap-overlay";
const UNSHARE: &str = "unshare-overlay";
const PRIVATE: &str = "private-copy";

pub(super) fn binary(policy: &Value) -> T<String> {
    let path = match get(policy, "bwrap_path") {
        Some(Value::Str(path)) => path.clone(),
        Some(_) => return denied("invalid bwrap_path"),
        None => match std::env::var("BENCH_BWRAP") {
            Ok(path) => path,
            Err(std::env::VarError::NotPresent) => "/usr/bin/bwrap".into(),
            Err(_) => return denied("invalid BENCH_BWRAP"),
        },
    };
    if !Path::new(&path).is_absolute() {
        return denied("bubblewrap requires an absolute path");
    }
    Ok(path)
}

fn version(path: &str) -> T<(String, bool)> {
    let output = sandboxed(&[path.into(), "--version".into()], 5)
        .map_err(|_| Refusal::Denied(format!("cannot run {path} --version")))?;
    let Some(number) = output.stdout.trim().strip_prefix("bubblewrap ") else {
        return denied("unrecognized bubblewrap version");
    };
    let mut parts = number.split('.').map(|s| s.parse::<u32>().ok());
    match (output.code, parts.next(), parts.next()) {
        (0, Some(Some(major)), Some(Some(minor))) => Ok((number.into(), (major, minor) >= (0, 11))),
        _ => denied("invalid bubblewrap version"),
    }
}

pub(crate) fn mode(policy: &Value) -> &str {
    get(policy, "overlay_mode")
        .and_then(Value::as_str)
        .unwrap_or(PRIVATE)
}

fn lower(policy: &Value) -> T<PathBuf> {
    let source = shared_clone(policy).ok_or(Refusal::Failed)?;
    let path = source.with_file_name("clone-cache");
    if !path.is_dir() || resolve(&path) != path {
        return denied("the verified cache lower directory is missing or changed");
    }
    Ok(path)
}

pub(super) fn mount(tools: &Tools, command: &mut Vec<String>) -> T<()> {
    let lower = lower(&tools.policy)?;
    let upper = tools.work.join("cache-upper");
    let scratch = tools.work.join("cache-ovlwork");
    let cache = tools.work.join("clone-cache");
    for path in [&upper, &scratch, &cache] {
        if !path.is_dir()
            || resolve(path) != *path
            || path.starts_with(&lower)
            || lower.starts_with(path)
        {
            return denied("invalid overlay mount directory");
        }
    }
    match mode(&tools.policy) {
        NATIVE => command.extend([
            "--overlay-src".into(),
            text_of(&lower),
            "--overlay".into(),
            text_of(&upper),
            text_of(&scratch),
            text_of(&cache),
        ]),
        UNSHARE => {
            if [&lower, &upper, &scratch]
                .iter()
                .any(|p| text_of(p).contains([',', ':', '\\', '\n']))
            {
                return denied("overlay paths contain a mount option separator");
            }
            let options = format!(
                "lowerdir={},upperdir={},workdir={}",
                lower.display(),
                upper.display(),
                scratch.display()
            );
            command.splice(
                0..0,
                [
                    "/usr/bin/unshare".into(),
                    "-Urm".into(),
                    "/bin/sh".into(),
                    "-ec".into(),
                    r#"/usr/bin/mount -i -n -t overlay overlay -o "$1" "$2"; shift 2; exec "$@""#
                        .into(),
                    "overlay".into(),
                    options,
                    text_of(&cache),
                ],
            );
            command.extend(["--bind".into(), text_of(&cache), text_of(&cache)]);
        }
        _ => return denied("unknown grading overlay mode"),
    }
    Ok(())
}

fn check(tools: &Tools) -> T<()> {
    let name = format!(".bench-probe-{}", std::process::id());
    let lower = lower(&tools.policy)?.join(&name);
    let upper = tools.work.join("cache-upper").join(&name);
    if lower.symlink_metadata().is_ok() || upper.symlink_metadata().is_ok() {
        return denied("cache probe path already exists");
    }
    let cmd = sandbox(
        tools,
        &[
            "/bin/sh".into(),
            "-ec".into(),
            r#"set -C; printf isolated > "clone-cache/$1""#.into(),
            "probe".into(),
            name,
        ],
        ".",
        &[],
        None,
    )?;
    let output = sandboxed(&cmd, 10)?;
    if output.code != 0
        || fs::read(&upper).ok().as_deref() != Some(b"isolated")
        || lower.symlink_metadata().is_ok()
    {
        return denied(format!(
            "{} cache isolation probe failed: {}",
            mode(&tools.policy),
            tail(output.stderr.trim(), 300)
        ));
    }
    fs::remove_file(upper).map_err(failed)
}

pub(crate) fn configure(work: &Path, policy: &mut Value) -> T<bool> {
    let preferred = std::env::var("BENCH_GRADING_OVERLAY").unwrap_or_else(|_| "auto".into());
    let result = select(work, policy, &preferred, false);
    for name in [HOSTS_FILE, &format!("{HOSTS_FILE}.tmp")] {
        if let Err(error) = fs::remove_file(work.join(name))
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(failed(error));
        }
    }
    result
}

fn select(work: &Path, policy: &mut Value, preferred: &str, report_both: bool) -> T<bool> {
    let path = binary(policy)?;
    if preferred == "auto"
        && !Path::new(&path).exists()
        && std::env::var_os("BENCH_BWRAP").is_none()
    {
        return Ok(false);
    }
    let (_, native) = version(&path)?;
    let Value::Object(fields) = policy else {
        return Err(Refusal::Failed);
    };
    fields.insert("bwrap_path".into(), Value::Str(path));
    if preferred == PRIVATE {
        return Ok(false);
    }
    if !matches!(preferred, "auto" | NATIVE | UNSHARE) {
        return denied(
            "BENCH_GRADING_OVERLAY must be auto, bwrap-overlay, unshare-overlay or private-copy",
        );
    }
    for name in ["clone-cache", "cache-upper", "cache-ovlwork"] {
        fs::create_dir(work.join(name)).map_err(failed)?;
    }
    let mut selected = None;
    if !native {
        fields.insert("bwrap_overlay_available".into(), Value::Bool(false));
    }
    for choice in [NATIVE, UNSHARE] {
        if (choice == NATIVE && !native) || (preferred != "auto" && preferred != choice) {
            continue;
        }
        fields.insert("overlay_mode".into(), Value::Str(choice.into()));
        let tools = Tools {
            work: work.into(),
            policy: Value::Object(fields.clone()),
            protected: Vec::new(),
            bench_tools: None,
            host: Host::current(),
        };
        let result = check(&tools);
        fields.insert(
            format!("{}_available", choice.replace('-', "_")),
            Value::Bool(result.is_ok()),
        );
        if result.is_ok() {
            selected.get_or_insert(choice);
            if !report_both {
                break;
            }
        } else if preferred != "auto" {
            result?;
        }
    }
    if preferred != "auto" && selected.is_none() {
        return denied("bwrap-overlay requires bubblewrap 0.11 or later");
    }
    fields.insert(
        "overlay_mode".into(),
        Value::Str(selected.unwrap_or(PRIVATE).into()),
    );
    if selected.is_none() {
        for name in ["clone-cache", "cache-upper", "cache-ovlwork"] {
            crate::grade::provision::remove_tree(work.join(name).as_os_str().as_bytes())
                .map_err(Refusal::Denied)?;
        }
    }
    Ok(selected.is_some())
}

pub(super) fn receipt(tools: &Tools) -> T<Value> {
    let policy = &tools.policy;
    let path = binary(policy)?;
    let (number, _) = version(&path)?;
    let mut fields = Object::default();
    fields.insert("bwrap_path".into(), Value::Str(path));
    fields.insert("bwrap_version".into(), Value::Str(number));
    fields.insert("overlay_mode".into(), Value::Str(mode(policy).into()));
    for key in ["bwrap_overlay_available", "unshare_overlay_available"] {
        fields.insert(key.into(), get(policy, key).cloned().unwrap_or(Value::Null));
    }
    let digest = if mode(policy) != PRIVATE {
        check(tools)?;
        get(policy, "shared_clone")
            .and_then(|v| get(v, "receipt_sha256"))
            .cloned()
            .ok_or(Refusal::Failed)?
    } else {
        Value::Null
    };
    fields.insert("cache_lowerdir_sha256".into(), digest);
    Ok(Value::Object(fields))
}

pub(super) fn inspect(tools: &Tools, path: &Path, offset: i128) -> T<Value> {
    let command = sandbox(
        tools,
        &[
            "/bin/sh".into(),
            "-ec".into(),
            r#"
            resolved=$(realpath -e -- "$1")
            case "$resolved" in "$2"|"$2"/*) ;; *) exit 1 ;; esac
            if test -d "$resolved"; then
                ls -1A -- "$resolved"
                exit 3
            fi
            test -f "$resolved"
            cat -- "$resolved"
        "#
            .into(),
            "inspect".into(),
            text_of(path),
            text_of(&tools.work.join("clone-cache")),
        ],
        ".",
        &[],
        None,
    )?;
    let output = sandboxed(&command, 10)?;
    match output.code {
        0 => Ok(Value::Str(window(&output.stdout, offset, 30000))),
        3 => Ok(Value::Str(output.stdout.trim_end_matches('\n').into())),
        _ => Err(Refusal::Failed),
    }
}

pub fn check_host() -> Result<Value, String> {
    let root = nix::unistd::mkdtemp(&std::env::temp_dir().join("grading-host-XXXXXX"))
        .map_err(|e| e.to_string())?;
    let run = || -> T<Value> {
        let work = root.join("work");
        let clone = root.join("clone");
        for dir in [&work, &clone, &root.join("clone-cache")] {
            fs::create_dir(dir).map_err(failed)?;
        }
        let mut policy = object(vec![(
            "shared_clone",
            object(vec![
                ("source", Value::Str(text_of(&clone))),
                ("receipt_sha256", Value::Null),
            ]),
        )]);
        select(&work, &mut policy, "auto", true)?;
        probe(&Tools {
            work,
            policy,
            protected: Vec::new(),
            bench_tools: None,
            host: Host::current(),
        })
    };
    let result = run();
    crate::grade::provision::remove_tree(root.as_os_str().as_bytes())?;
    result.map_err(|e| format!("{e:?}"))
}
