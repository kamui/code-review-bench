use super::*;
use client::antigravity as agy;

pub(super) fn run(
    runner: &Runner,
    held: &interrupt::Held,
    work: &Path,
    options: &Dispatch,
    key: &Value,
    prompt: &str,
) -> R<Option<i32>> {
    clean_context::prepare(work).map_err(input)?;
    let home = work.join("home");
    let start = start_directory(key)?;
    let sign_in = SignIn {
        credentials: home.join(agy::TOKEN),
        start: Some(start.clone()),
    };
    agy::configure(
        &home,
        &start,
        &runner.executable,
        work,
        &[
            review_isolation::resolve(&options.key),
            review_isolation::resolve(&client::user_home()),
        ],
    )
    .map_err(input)?;
    let request = object(vec![
        ("event", text("user")),
        ("message", object(vec![("content", text(prompt))])),
    ]);
    let created = |path: &Path| exclusive(path, 0o600).map_err(|e| input(shown(&e, path)));
    let stdin = work.join("input.jsonl");
    writeln!(created(&stdin)?, "{}", json(&request)).map_err(|e| input(shown(&e, &stdin)))?;
    let mut command = released(held, Kind::Antigravity.name())?;
    agy::environment(&mut command, &home, &start);
    command.args(agy::session_arguments());
    let token = read_bytes(&agy::token().map_err(input)?)?;
    created(&sign_in.credentials)?
        .write_all(&token)
        .map_err(|e| input(shown(&e, &sign_in.credentials)))?;
    let exit = session(
        held,
        "agy",
        &mut command,
        &stdin,
        created(&work.join("stdout.jsonl"))?,
        created(&work.join("stderr.txt"))?,
        options.timeout,
    );
    std::fs::remove_file(&sign_in.credentials)
        .map_err(|e| input(shown(&e, &sign_in.credentials)))?;
    exit
}
