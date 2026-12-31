# Rust runtime pinning

This is the runtime stage of the migration, [#153](https://github.com/kamui/code-review-bench/issues/153),
part of [#149](https://github.com/kamui/code-review-bench/issues/149). It proceeds under the
[2026-10-18 decision to continue](https://github.com/kamui/code-review-bench/issues/149#issuecomment-6248537015).
The [pilot result](pilot/README.md) and its stop recommendation stay unchanged as historical evidence.
This stage does not claim that the small-CLI target passed.

`bench-tools runtime` builds, retains, selects and checks Rust executables, and `bench/tools/bench-tools`, a POSIX
shell launcher, runs every maintained command through it. They replaced `bench/tools/rust_runtime.py` on 2026-10-22
([#160](https://github.com/kamui/code-review-bench/issues/160)); stores that Python tool wrote keep working unchanged.
`bench-tools queue` refuses a launch whose pinned executable is missing, changed, built for another host or built
from another source. `bench-tools`, the crate of [#154](processing.md), holds the maintained commands, which run as
[a maintained command](#running-a-maintained-command) does.

## What a receipt pins

Each retained version is `<store>/bench-tools/<sha256>/`, holding the executable and `receipt.json`.
Both files are read-only. The tool never overwrites or removes an entry. The receipt records:

- `crate`: name, version, binary, and the crate path relative to the repository.
- `source`: the commit, the crate's Git tree at that commit, the SHA-256 of `Cargo.toml`,
  `Cargo.lock` and `rust-toolchain.toml`, and the `origin` URL when it is a network URL.
- `toolchain`: the pinned channel, `rustc -vV` and `cargo -V`.
- `target` and `libc`: the target triple and the C library of the build host.
- `build`: the command, the path remapping flags, the crate tree passed as `-C metadata`, and the names of the `PATH`, `HOME`, `CARGO_HOME`,
  `RUSTUP_HOME`, `RUSTUP_TOOLCHAIN` and `TMPDIR` variables the build saw.
- `artifact`: the file name, SHA-256 and size.

A receipt holds no absolute path, so it stays valid when a store moves to another directory or host.
The pin that queues and runs use is the executable's SHA-256 together with the receipt's SHA-256.

Beside the entries, `selected.json` names the version new operations take, `selections.jsonl` keeps every selection,
and `launcher` links the selected entry when it has the `runtime` commands. Only `select`, `rollback` and
`install --select` move it. The launcher resolves every other command, so a rollback to a version from before these
commands still runs, and an entry that was only installed or restored never handles a command.

## Install

1. Install rustup. The crate's `rust-toolchain.toml` names the toolchain; `rustup show` in the
   crate installs it.
2. From the crate, run `cargo fetch --locked`, and again after every `Cargo.lock` change. This is the only step that
   needs the network.
3. From a clean, committed checkout, run:

   ```sh
   bench/tools/bench-tools runtime install --select
   ```

`install` needs no Python. The launcher runs it with this checkout's own installer,
`cargo run --locked --offline -- runtime install` in `rust/bench-tools`, the way it once ran `rust_runtime.py` from
the checkout. It builds that installer first and, when the offline build fails, names `cargo fetch --locked` as the
step that fetches missing locked dependencies. That build is only the installer: it lands in the crate's ignored
`target/`, is never retained or selected, and runs no other command. The installer builds the executable it retains
separately, as follows.

After the cleanliness check it creates a private Cargo home for the build. That home holds no
configuration, only links to the host Cargo home's registry and Git caches and the lock files that
guard them. It writes the crate's Git tree at `HEAD` into a snapshot directly inside that home,
copying each file's committed bytes. It then selects the toolchain once, through rustup or another
proxy, from the snapshot's `rust-toolchain.toml`. Every later step runs that toolchain's own `cargo`
and `rustc` from `/`. The manifest and `cargo metadata` checks, the toolchain query and the build use
the snapshot, and the receipt hashes its files.

Cargo looks for configuration in its working directory, each parent of it and its home, and stops
its workspace search at its home. The build therefore reads configuration only from `/.cargo`, which
only an administrator can write, and from the private home, which holds none. Cargo configuration
saved to the checkout, the host Cargo home, the temporary directory or a parent of the snapshot, and a
workspace `Cargo.toml` saved in a parent of the snapshot, cannot change the executable during an
install, even when removed before it ends. Configuration in those places is ignored, not refused; it can
change only the installer build, never the retained executable. A
later `rustup override` or toolchain change cannot switch the toolchain partway through an install.
A toolchain whose `cargo` is not beside `rustc` in its sysroot's `bin` is refused. The shared caches
and the toolchain remain inputs, trusted as described below; this is not a hermetic build.
It refuses what a receipt could not restore:

- Uncommitted or untracked files in the crate, and a selected `rustc` whose release differs from
  `rust-toolchain.toml`.
- A Cargo configuration file in `/.cargo`, or in a `.cargo` directory the crate tracks, which the
  build would ignore. A relative `HOME`, `CARGO_HOME`, `RUSTUP_HOME` or `TMPDIR`.
- A parent Cargo workspace of the crate in the checkout, `[patch]` or `[replace]` sections, and a
  `Cargo.toml`, `Cargo.lock` or `rust-toolchain.toml` that Git does not track.
- A tracked symbolic link or submodule, whose target the tree does not hold.
- A local package in `cargo metadata --all-features`, such as an absolute path dependency, whose
  manifest is outside the snapshot, even when that dependency is optional and never compiled.
- After the build, a local file in cargo's dep-info outside the snapshot, such as an absolute
  `include_str!` path.

A relative path to a file the crate's tree does not hold, such as an ignored `include_str!` target or
a sibling path dependency, finds nothing in the snapshot, so `cargo metadata` or the build fails.

The crate's Git tree then covers every local input that cargo records, and `Cargo.lock` covers
registry and Git dependencies. A build script or procedural macro that reads a file outside the
snapshot without declaring it is not detected; `bench-tools` has neither of its own. The installed toolchain, the
system linker and Cargo's registry and Git caches are trusted as installed: the receipt records the
`rustc` and `cargo` identities, but nothing re-verifies those files' contents. The build runs
`cargo build --locked --offline --release --target <host> --bin <bin>` in a temporary target directory.
The build sees only `PATH`, led by the selected toolchain's `bin` directory, `HOME`, the private
`CARGO_HOME`, `RUSTUP_HOME`, `RUSTUP_TOOLCHAIN` and `TMPDIR`, so
`RUSTFLAGS`, wrappers, profile overrides and any variable a crate reads with `env!` are absent. A
build is refused when rustc's dep-info or a build script's `rerun-if-env-changed` shows it read one of
those six. A build script that reads a variable without declaring it is not detected. The build also
remaps the snapshot and private `CARGO_HOME` paths, and passes the crate tree to rustc as `-C metadata`, which goes
into symbol mangling. Two crate trees therefore never build the same executable, even when a change, such as one to
the crate's tests, compiles to the same code; before this, such a change was refused here while the launcher refused
the old entry for its tree. Installing the same build again keeps the existing entry.
An entry with the same hash but another receipt is refused.

The store is `BENCH_RUNTIME_STORE`, else `~/.t3/bench-runtime`, for every command.

## Offline retention and restore

A retained version needs no network, toolchain or registry to run or to roll back to.
To move a version to another store, copy its entry and run the copied executable itself, which needs nothing
installed:

```sh
BENCH_RUNTIME_STORE=OTHER ENTRY/bench-tools runtime restore --receipt ENTRY/receipt.json --executable ENTRY/bench-tools
BENCH_RUNTIME_STORE=OTHER ENTRY/bench-tools runtime select SHA256
```

`restore` accepts the executable only when it hashes to the receipt. It retains the entry without selecting it;
`select` makes it the selection and the launcher. A rebuild from the receipt's revision with the same toolchain can
also be restored this way. On this host, two checkouts at different paths produced the same executable hash; that is
an observation, not a guarantee for other hosts. Rebuilding offline also needs the locked dependencies in the Cargo
registry cache.

## Freezing and running

Freeze a run's Rust runtimes with the run, as with `clients.frozen.json`:

```sh
bench/tools/bench-tools runtime pin > bench/runs/<run>/runtimes.frozen.json
```

A run frozen at a commit that has `rust/bench-tools` must pin `bench-tools`, whose `normalize-review` and
`normalize-thermo` normalize its reviews ([#194](processing.md#the-review-normalizers)). `bench-tools run-cell`, its
`--file` and the skill runners refuse a run that pins none before anything is claimed, and `bench-tools queue`
refuses its queue before any launch. A run frozen earlier pins none and keeps running from its own freeze checkout,
with the Python normalizers.

Copy the same object into the queue file as `runtimes`. Set `runtime_store` when the store is not
the default. Before every launch, `bench-tools queue` checks the following:

- Each run's `runtimes.frozen.json` equals the queue's `runtimes`, which must pin `bench-tools`, since it runs
  the cells. A run without the file runs only from its own freeze checkout. A run whose `freeze_commit` has
  `rust/bench-tools` must pin `bench-tools`.
- The executable and receipt hash to the pin, and the executable is a regular executable file.
- The receipt's target is this host's, the host is a supported target (below), and the host has the
  receipt's C library at the same or a newer version.
- The receipt's crate tree equals the crate tree at each run's `freeze_commit`.
- `RUNTIME_PATHS` now includes `rust`, so changed Rust sources, `Cargo.lock` or toolchain files in
  the checkout also differ from `freeze_commit`.

A launch receives `BENCH_RUST_<NAME>` and `BENCH_RUST_<NAME>_SHA256`, and its launch record keeps
the pins. The controller drops any `BENCH_RUST_` variable it inherits, and the queue environment may
not set these names. Restart and recovery run the same checks
against the same pinned version. One controller per work root still holds `serial.lock`.

## Running a maintained command

`bench/tools/bench-tools` runs a command with the executable an operation runs, replacing itself so the program's
exit code and output are the command's. `runtime resolve` prints that executable:

```sh
bench/tools/bench-tools roster
bench/tools/bench-tools --run bench/runs/<run> -- run-cell --run bench/runs/<run> --next
bench/tools/bench-tools runtime resolve [--run bench/runs/<run>]
```

The launcher runs the store's `launcher` entry with `runtime exec`, which takes the first of these and refuses
everything else, printing the install command:

1. `BENCH_RUST_<NAME>` with `BENCH_RUST_<NAME>_SHA256`, as a queue launch sets them. The file must be an
   absolute path to an executable that hashes to the second variable. Setting only one of them is refused.
2. With `--run`, the pin for the name in the run's `runtimes.frozen.json`, checked as a queue checks it. A run
   without that pin is refused, naming the freeze commit to run it from; the selection is never read.
3. Otherwise the store's selected version, checked against its pin and this host, only while its receipt's crate
   tree is the crate tree at the checkout's `HEAD`. A commit that changes the crate needs a new install.

There is no Python fallback, no `cargo run` and no unreceipted `target/` executable: the only `cargo run` is the
installer, which runs nothing but `runtime install`. A store with no `launcher` is refused with the install command.
A queue still names its store with `runtime_store`. CI installs into a store under the runner's temporary directory.

The launcher passes the caller's environment through unchanged. The Python launcher ran under whatever `python3`
was on `PATH`, and a version manager's `python3` shim, such as mise's, put that manager's tool directories on `PATH`
for every command it launched. On a host where `go` or `node` on `PATH` is such a shim, the grading sandbox refuses
it as no dedicated toolchain; activate the manager or run the command under `mise exec --`.

## Upgrade and rollback

To upgrade, install the new version and select it (`runtime install --select`, or `runtime select SHA256`). Only
runs frozen after that take it. An unfinished run keeps its frozen pin until it ends, unless a
[run amendment](#run-amendments) moves it. Never edit a started run's `runtimes.frozen.json`.

`runtime rollback` selects the version that was selected before the current one. Like `select`, it changes
only `selected.json` and appends to `selections.jsonl`. It reads the current selection and writes the
new one under a single hold of the store lock, so a concurrent `select` cannot make it return to a
stale version. Pinned
operations do not read the selection. If a pinned version is missing or changed, the queue blocks.
It does not fall back to the selected version, to another retained version or to Python. A
possibly successful side effect is therefore never replayed through another implementation.

## Deviations

When a run needs another runtime, freeze a new run, or record the change and settle it by hand:

```sh
bench/tools/bench-tools runtime deviation --run bench/runs/<run> \
  --from OLD_SHA256 --to NEW_SHA256 --reason ... --scope ... --validation ... --accounting ...
```

This writes `deviations/runtime-<name>-<old>-to-<new>.v1.json` with schema
`rust-runtime-deviation/1`. The record holds both pins and receipts and the four statements, and the
tool never overwrites it. It has no `predecessor` or `cause`, so attempt-diagnosis readers pass over
it. No check reads it as permission: the queue still requires the frozen pin.

### Run amendments

A run amendment can move a frozen run to another `bench-tools` build, raise its spend cap, or raise its
replacement cap. The owner can approve several of these changes in one amendment. Preserve the frozen
`runtimes.frozen.json` and `manifest.json`. Write the amendment as `deviations/run-amendment.v1.json`,
then `v2` and so on.

```json
{
  "version": 1,
  "kind": "run amendment: runtime and caps",
  "at": "2026-12-12T15:00:00Z",
  "run": "<run id>",
  "runtime": {"bench-tools": {
    "from": {"sha256": "...", "receipt_sha256": "..."},
    "to": {"sha256": "...", "receipt_sha256": "..."},
    "commit": "<commit the new build was built from>"
  }},
  "caps": {"spend_usd": {"from": 800, "to": 1200}},
  "authorization": {"by": "owner", "decided_on": "2026-12-12", "quote": "<the owner's words>"}
}
```

- `runtime` and `caps` are each optional, but an amendment has at least one. It may also hold a `reason`, and
  nothing else.
- Each `from` must be the value in force: `runtimes.frozen.json` or the manifest for v1, else the latest earlier
  amendment that changed it. `to` is a pin as `runtime pin` prints it.
- `caps.spend_usd` and `caps.replacements` may each rise. For example,
  `"caps": {"replacements": {"from": 10, "to": 30}}` grants 20 additional replacements and increases
  `max_attempts` by 20. It preserves the spend cap. Replacement counts must be nonnegative JSON integers.
  The runner derives `max_attempts` from the frozen limit and the approved increases.
- `authorization.by` must be `owner`, with the date and the owner's words.

The last `to` is the run's pin. `run-cell`, its launch and `--status`, `file-attempt`, the skill runners and
`runtime exec --run` use it and the raised cap. The queue requires its `runtimes` to equal the amended pins. It
checks `rust` in the checkout and the build's crate tree against the amendment's `commit`, and every other runner
file against the freeze commit. `prune-workspace` removes an attempt's forge copy of any build the run was approved
for, frozen or amended, since an attempt keeps the build that ran it. An invalid, misnumbered or out-of-order
amendment refuses all of these and names the file. The checks live in `rust/bench-tools/src/run_amendment.rs`.

Only builds that contain `run_amendment` read amendments. An older build ignores them and keeps running the run at
its frozen pin and frozen cap. So a raised cap on a run pinned to an older build does nothing until an amendment also
moves the run to a build that reads amendments, in the same amendment or an earlier one. Run the amended run only
with that build: select it in the store, and set the queue's `runtimes` to the amended pins. Builds that
support only spend and runtime amendments refuse an amendment containing `caps.replacements`.

To run an amended run from a queue:

1. Make a checkout whose `rust/` is the amendment `commit`'s and whose other runner files are the freeze commit's,
   and commit it, so that the crate tree at `HEAD` is the amended build's:

   ```sh
   git switch -c amend/<run> <freeze_commit>
   git checkout <amendment commit> -- rust
   git commit -m "chore(bench): run <run> on its amended bench-tools"
   ```

   The amendment commit must be in the repository. `bench/tools`, `bench/schema`, `bench/policies` and
   `docs/clean-context.md` must still equal the freeze commit's; the queue refuses the run otherwise.
2. Select the amended build, the amendment's `to.sha256`, with `runtime select <sha256>`. The store must hold that
   exact build; `runtime restore` adds it from its receipt and executable.
3. Set the queue file's `runtimes` to the amended pins. That changes the queue file, so give it a new `queue_id`.

## Platform coverage

The [script policy](../agents/scripts.md) supports macOS on Apple Silicon and Linux on x86_64 or aarch64.
`SUPPORTED_TARGETS` holds one target for each of those hosts, and the `Rust runtime` workflow runs on a
matching GitHub runner for each: the runtime tests (`tests/runtime.rs`) with real cargo builds. It also checks
`bench-tools` with `cargo fmt`, `clippy` and `cargo test`, installs it, runs its corpora and `roster` on the
repository. The
`CI and GitHub Pages` workflow installs `bench-tools` the same way, once per crate tree, and its other jobs restore
that store for the explorer export and grading.

The x86_64 Linux target splits its checks into two parallel jobs: formatting, Clippy, every test, and the behavior
contracts run with no Python on `PATH`; and install and rollback. On pushes to `main`, and on pull requests that change
a path `rollback.sh`, the launcher or the store code reads (`ROLLBACK_PATHS` in the workflow), the runtime job
runs [`rollback.sh`](runtime-evidence/rollback.sh). Other pull requests install once with `runtime install --select`
and run `runtime resolve`, so a change outside those paths that breaks the two-install rollback first shows on `main`
after merge. Through the version either path leaves selected, the job then files a
[fake-client cell](../../tools/fake-client-cell.sh) through a frozen run's pin and writes the explorer export and the
scorecard, all with no Python on `PATH`
([`tools/without-python.sh`](../../tools/without-python.sh)). Pull requests run the full suite
on x86_64 Linux. On aarch64 Linux and macOS they run the
runtime pinning, retention and rollback tests with real cargo builds and the `diff-identity` corpus, and install
nothing. On pushes to `main` those targets run the full lint and test suite, install `bench-tools` once with
`runtime install --select`, and run `runtime resolve` and `roster` through it. Only x86_64 Linux rolls back across
two real installs. An install failure or broader regression specific to aarch64 Linux or macOS therefore first shows
on `main` after merge. Merge a change to the runtime only after every target's job passes.

| Target | Runner | Local run |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `ubuntu-latest` | Linux 6.6 under WSL2, glibc 2.35, Rust 1.99.1 |
| `aarch64-unknown-linux-gnu` | `ubuntu-24.04-arm` | None |
| `aarch64-apple-darwin` | `macos-latest` | None |

Each workflow run records its own results; this table records only where the checks run. Native
Windows is outside the script policy, and every check refuses an unknown host. `bench-tools queue`
reads `/proc` and runs only on Linux, so queue pins apply only there. The C library check compares
the build host's glibc with this host's, which is stricter than the symbol versions the executable
needs; macOS receipts record no C library. The launcher is POSIX `sh` and runs on both.

## Ownership of the other runtime modules

The [v2 inventory](README.md#responsibilities-and-contracts) also maps `seal`, `skill_provenance` and
`fetch_freeze_commits` to #153. This stage added `rust_runtime` and ported none of them. They kept their
Python implementations until these stages moved them:

| Module | Owner | Reason |
| --- | --- | --- |
| `skill_provenance` | #157 | A freeze helper for new skill arms; #157 ported it to `bench-tools skill-provenance` and deleted the Python. |
| `fetch_freeze_commits` | #157 | Fetches freeze commits for runs and CI; #157 covers freeze helpers. |
| `seal` | #160 | No narrower stage names it; #160 resolves every remaining responsibility. |

The v2 census stays as recorded. The [v3 census](README.md#reproducible-records) records these owners.

## Rollback evidence

[`runtime-evidence/`](runtime-evidence/) holds the script that installs two versions of `bench-tools`, selects,
rolls back and verifies them, and a local run of its earlier `usage-pilot` form with corpus runs of both executables.
