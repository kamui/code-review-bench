//! Replays the timings of recorded grading queues through the real controller. Every step is a fake that takes its
//! recorded time, so no provider is called. The clock runs `SPEED` times faster than the recorded one, which counts
//! the controller's own work at `SPEED` times its cost.

use super::*;

const SPEED: f64 = 5.0;

struct Recorded {
    /// Seconds each step took outside the paid sessions.
    steps: Value,
    /// The paid session seconds of each target.
    sessions: HashMap<String, f64>,
}

struct Replay<'b> {
    fake: &'b Fake,
    recorded: Recorded,
    started: Instant,
    /// When each session started and ended.
    held: Mutex<Vec<(f64, f64)>>,
}

fn seconds(value: &Value, key: &str) -> f64 {
    dumps(field(value, key).unwrap()).parse().unwrap()
}

impl Replay<'_> {
    fn take(&self, seconds: f64) {
        std::thread::sleep(Duration::from_secs_f64(seconds / SPEED));
    }

    fn preflight_seconds(&self, targets: &[&String]) -> f64 {
        list(&self.recorded.steps, "preflight")
            .unwrap()
            .iter()
            .find(|group| {
                let grouped = list(group, "targets").unwrap();
                grouped.is_empty()
                    || grouped.len() == targets.len()
                        && grouped
                            .iter()
                            .all(|name| targets.iter().any(|t| name.as_str() == Some(t.as_str())))
            })
            .map(|group| seconds(group, "seconds"))
            .expect("a recorded preflight group")
    }
}

impl Effects for Replay<'_> {
    fn step(&self, args: &[OsString], log: &Path, path: &OsStr) -> std::io::Result<i32> {
        let words: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let after = |name: &str| {
            words
                .windows(2)
                .filter(|pair| pair[0] == name)
                .map(|pair| &pair[1])
                .collect::<Vec<_>>()
        };
        let steps = &self.recorded.steps;
        match words[1].as_str() {
            "preflight" => self.take(self.preflight_seconds(&after("--target"))),
            "prepare" | "prepare-empty" => self.take(seconds(steps, "prepare")),
            "map" | "map-empty" => self.take(seconds(steps, &words[1])),
            "dispatch" => {
                let attempt = Path::new(after("--key")[0]).parent().unwrap();
                let target = attempt.parent().unwrap().file_name().unwrap();
                self.take(seconds(steps, "dispatchGate"));
                let from = self.elapsed();
                self.take(self.recorded.sessions[target.to_str().unwrap()]);
                self.held.lock().unwrap().push((from, self.elapsed()));
                self.take(seconds(steps, "dispatchExit"));
            }
            other => panic!("unexpected step {other}"),
        }
        self.fake.step(args, log, path)
    }

    fn fingerprints(&self) -> R<Value> {
        self.take(seconds(&self.recorded.steps, "setup"));
        self.fake.fingerprints()
    }

    fn meters(&self, clients: &[Pinned], path: &OsStr) -> Result<Value, Unreadable> {
        self.fake.meters(clients, path)
    }

    fn installed_client(&self, name: &str) -> R<PathBuf> {
        self.fake.installed_client(name)
    }

    fn client_version(&self, executable: &Path) -> R<String> {
        self.fake.client_version(executable)
    }

    fn now(&self) -> f64 {
        1_000_000.0 + self.elapsed()
    }

    fn elapsed(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * SPEED
    }

    fn sleep(&self, seconds: f64) {
        self.take(seconds);
    }
}

fn replay(name: &str, steps: &Value, plain: &Value, batches: &[Value]) {
    let queue: Vec<(&str, &str)> = batches
        .iter()
        .map(|batch| (text(batch, "run").unwrap(), text(batch, "target").unwrap()))
        .collect();
    let empty: Vec<_> = batches
        .iter()
        .filter(|batch| field(batch, "deterministic").unwrap().truthy())
        .map(|batch| (text(batch, "target").unwrap(), "0", "empty", "admitted"))
        .collect();
    let plain = dumps(plain);
    let budget = CLAUDE.replace("20", "200");
    let bench = Bench::of(
        &queue,
        &format!(r#"{budget}, "plainCacheTargets": {plain}"#),
        |plan| reviewed(plan, &empty),
    );
    bench.replace_cache(None);
    std::fs::create_dir_all(&bench.directory).unwrap();
    let run = Run {
        root: bench.root.clone(),
        directory: bench.directory.clone(),
        authorization: authorize(&bench.root, &bench.root.join("authorization.json")).unwrap(),
        limit: None,
        workers: 4,
        expected_cli_version: None,
    };
    let effects = Replay {
        fake: &bench.fake,
        recorded: Recorded {
            steps: steps.clone(),
            sessions: batches
                .iter()
                .filter(|batch| !field(batch, "deterministic").unwrap().truthy())
                .map(|batch| {
                    let target = text(batch, "target").unwrap().to_string();
                    (target, seconds(batch, "sessionSeconds"))
                })
                .collect(),
        },
        started: Instant::now(),
        held: Mutex::default(),
    };
    assert_eq!(execute(&effects, &run), Ok(0));
    let status = bench.status();
    let invocation = &list(&status, "invocations").unwrap()[0];
    let wall = seconds(invocation, "wallSeconds");
    assert_eq!(dumps(field(invocation, "peakActive").unwrap()), "4");
    assert!(bench.rows().iter().all(|(_, state)| state == "mapped"));
    assert_eq!(bench.fake.peaks.lock().unwrap()["map"], 1);
    let sessions: f64 = effects.recorded.sessions.values().sum();
    let held = effects.held.lock().unwrap();
    let first = held.iter().map(|span| span.0).fold(f64::MAX, f64::min);
    let last = held.iter().map(|span| span.1).fold(0.0, f64::max);
    println!(
        "{name}: wall {wall:.1} s, sessions {sessions:.0} s, parallelism {:.2}, first session at {first:.1} s, \
         sessions span {:.1} s, after the last session {:.1} s",
        sessions / wall,
        last - first,
        wall - last,
    );
}

#[test]
#[ignore = "replays the Terra queue for several minutes; the Terra validation record holds its results"]
fn recorded_queues_with_four_workers() {
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/research/terra-validation-2026-12");
    let inputs = read_json(&directory.join("replay-inputs.v1.json")).unwrap();
    let live = read_json(&directory.join("live.v1.json")).unwrap();
    let batches = list(field(&live, "control").unwrap(), "batches").unwrap();
    let plain = field(&inputs, "plainCacheTargets").unwrap();
    for (name, steps) in field(&inputs, "scenarios")
        .unwrap()
        .as_object()
        .unwrap()
        .iter()
    {
        replay(name, steps, plain, batches);
    }
}
