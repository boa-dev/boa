//! Runs each V8 benchmark suite in its own `boa` process and reports the scores.
//!
//! Running the suites one at a time matters: Richards never triggers a garbage
//! collection, while Splay spends about a third of its time collecting, so a single
//! combined score hides where time goes.
//!
//! For each suite this reports the median score, the wall time, and, when available:
//!
//! - instructions per cycle, from `perf stat` (Linux only);
//! - GC collections and the share of the run spent collecting, when `boa` was built
//!   with `--features gc-stats`.
//!
//! ```text
//! cargo build --release --bin boa --features gc-stats
//! cargo run -p scripts --bin v8-bench -- [OPTIONS] [SUITE...]
//! ```
//!
//! Run it with `--help` for the options.

// This is a report printed to the terminal.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::{
    error::Error,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::Instant,
};

use serde_json::{Map, Value, json};

/// The suites, as named by the harness, and the files that hold them.
const SUITES: [(&str, &str); 8] = [
    ("Richards", "richards.js"),
    ("DeltaBlue", "deltablue.js"),
    ("Crypto", "crypto.js"),
    ("RayTrace", "raytrace.js"),
    ("EarleyBoyer", "earley-boyer.js"),
    ("RegExp", "regexp.js"),
    ("Splay", "splay.js"),
    ("NavierStokes", "navier-stokes.js"),
];

/// Appended to each suite file. The files bundle the harness and define `main`.
///
/// GC stats are reset just before `main` and read just after it, so they cover the
/// benchmark and not the start up of the engine. `$boa.gc.stats` only exists when
/// `boa` was built with the `gc-stats` feature.
const EPILOGUE: &str = r#"
;(function () {
  var gc = typeof $boa === "object" && $boa.gc && typeof $boa.gc.stats === "function"
    ? $boa.gc
    : undefined;
  if (gc) gc.resetStats();
  var start = Date.now();
  main();
  print("V8_BENCH_ELAPSED_MS", Date.now() - start);
  if (gc) print("V8_BENCH_GC_STATS", JSON.stringify(gc.stats()));
})();
"#;

const USAGE: &str = "\
Runs each V8 benchmark suite in its own boa process and reports the scores.

usage: cargo run -p scripts --bin v8-bench -- [OPTIONS] [SUITE...]

SUITE is a suite name such as Richards or splay (case insensitive). All suites run
when none are given.

options:
  --boa <PATH>    boa binary to run (default: target/release/boa)
  --runs <N>      runs per suite; the median is reported (default: 3)
  --no-perf       don't collect instructions per cycle with `perf stat`
  --json <PATH>   also write every run's raw results to PATH as JSON
  -h, --help      print this help

For GC columns, build boa with: cargo build --release --bin boa --features gc-stats";

struct Options {
    boa: PathBuf,
    runs: usize,
    perf: bool,
    json: Option<PathBuf>,
    suites: Vec<(&'static str, &'static str)>,
}

fn parse_args() -> Result<Option<Options>, Box<dyn Error>> {
    let mut options = Options {
        boa: PathBuf::from("target/release/boa"),
        runs: 3,
        perf: true,
        json: None,
        suites: Vec::new(),
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--boa" => options.boa = value("--boa")?.into(),
            "--runs" => {
                options.runs = value("--runs")?.parse()?;
                if options.runs == 0 {
                    return Err("--runs must be at least 1".into());
                }
            }
            "--no-perf" => options.perf = false,
            "--json" => options.json = Some(value("--json")?.into()),
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`").into()),
            name => {
                let suite = SUITES
                    .iter()
                    .find(|(suite, file)| {
                        suite.eq_ignore_ascii_case(name)
                            || file.trim_end_matches(".js").eq_ignore_ascii_case(name)
                    })
                    .ok_or_else(|| {
                        let names: Vec<_> = SUITES.iter().map(|(name, _)| *name).collect();
                        format!(
                            "unknown suite `{name}`, expected one of: {}",
                            names.join(", ")
                        )
                    })?;
                options.suites.push(*suite);
            }
        }
    }

    if options.suites.is_empty() {
        options.suites = SUITES.to_vec();
    }

    Ok(Some(options))
}

/// The result of running one suite once.
#[derive(Default)]
struct Run {
    score: Option<f64>,
    wall_secs: f64,
    elapsed_ms: Option<f64>,
    instructions: Option<u64>,
    cycles: Option<u64>,
    gc: Option<Map<String, Value>>,
    error: Option<String>,
}

impl Run {
    fn ipc(&self) -> Option<f64> {
        #[allow(clippy::cast_precision_loss)]
        Some(self.instructions? as f64 / self.cycles? as f64)
    }

    fn gc_number(&self, key: &str) -> Option<f64> {
        self.gc.as_ref()?.get(key)?.as_f64()
    }

    /// The share of the benchmark's run time spent in the collector.
    fn gc_share(&self) -> Option<f64> {
        Some(self.gc_number("totalMs")? / self.elapsed_ms?)
    }

    fn to_json(&self) -> Value {
        json!({
            "score": self.score,
            "wallSecs": self.wall_secs,
            "elapsedMs": self.elapsed_ms,
            "instructions": self.instructions,
            "cycles": self.cycles,
            "ipc": self.ipc(),
            "gc": self.gc,
            "error": self.error,
        })
    }
}

fn run_suite(
    options: &Options,
    suite: &str,
    script: &Path,
    perf_out: &Path,
) -> Result<Run, Box<dyn Error>> {
    let mut command = if options.perf {
        let mut command = Command::new("perf");
        command
            .args(["stat", "-x", ",", "-e", "instructions,cycles", "-o"])
            .arg(perf_out)
            .arg("--")
            .arg(&options.boa);
        command
    } else {
        Command::new(&options.boa)
    };
    command
        .arg("--debug-object")
        .arg(script)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit());

    let start = Instant::now();
    let output = command.output()?;
    let mut run = Run {
        wall_secs: start.elapsed().as_secs_f64(),
        ..Run::default()
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut errors = Vec::new();
    for line in stdout.lines() {
        let mut words = line.splitn(3, ' ');
        match (words.next(), words.next(), words.next()) {
            (Some("RESULT"), Some(name), Some(score)) if name == suite => {
                run.score = score.trim().parse().ok();
            }
            (Some("ERROR"), ..) => errors.push(line.to_owned()),
            (Some("V8_BENCH_ELAPSED_MS"), Some(ms), None) => run.elapsed_ms = ms.parse().ok(),
            (Some("V8_BENCH_GC_STATS"), Some(_), _) => {
                let stats = line.trim_start_matches("V8_BENCH_GC_STATS").trim();
                run.gc = serde_json::from_str(stats).ok();
            }
            _ => {}
        }
    }

    if !output.status.success() {
        errors.push(format!("boa exited with {}", output.status));
    }
    if run.score.is_none() && errors.is_empty() {
        errors.push(format!("no `RESULT {suite}` line in the output"));
    }
    if !errors.is_empty() {
        run.error = Some(errors.join("; "));
    }

    if options.perf {
        (run.instructions, run.cycles) = parse_perf(&fs::read_to_string(perf_out)?);
    }

    Ok(run)
}

/// Reads instructions and cycles from `perf stat -x ,` output.
///
/// Hybrid CPUs report one line per core type (`cpu_core/instructions/`,
/// `cpu_atom/instructions/`), so the counts of all matching lines are added up.
/// Lines for events that weren't counted (`<not supported>`) are skipped.
fn parse_perf(output: &str) -> (Option<u64>, Option<u64>) {
    let (mut instructions, mut cycles) = (None, None);
    for line in output.lines() {
        let fields: Vec<_> = line.split(',').collect();
        let (Some(value), Some(event)) = (fields.first(), fields.get(2)) else {
            continue;
        };
        let Ok(value) = value.parse::<u64>() else {
            continue;
        };
        let counter = if event.contains("instructions") {
            &mut instructions
        } else if event.contains("cycles") {
            &mut cycles
        } else {
            continue;
        };
        *counter = Some(counter.unwrap_or(0) + value);
    }
    (instructions, cycles)
}

/// Checks that `perf stat` can count instructions and cycles here.
fn perf_works(perf_out: &Path) -> bool {
    let status = Command::new("perf")
        .args(["stat", "-x", ",", "-e", "instructions,cycles", "-o"])
        .arg(perf_out)
        .args(["--", "true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    status.is_ok_and(|status| status.success())
        && fs::read_to_string(perf_out)
            .is_ok_and(|output| matches!(parse_perf(&output), (Some(_), Some(_))))
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        f64::midpoint(values[mid - 1], values[mid])
    } else {
        values[mid]
    })
}

/// The median of `f` over the runs where it has a value.
fn median_of(runs: &[Run], f: impl Fn(&Run) -> Option<f64>) -> Option<f64> {
    median(runs.iter().filter_map(f).collect())
}

fn format_or_dash(value: Option<f64>, f: impl Fn(f64) -> String) -> String {
    value.map_or_else(|| "-".to_owned(), f)
}

fn print_table(rows: &[Vec<String>]) {
    let widths: Vec<usize> = (0..rows[0].len())
        .map(|column| rows.iter().map(|row| row[column].len()).max().unwrap_or(0))
        .collect();

    for (i, row) in rows.iter().enumerate() {
        let mut line = String::new();
        for (column, cell) in row.iter().enumerate() {
            if column == 0 {
                let _ = write!(line, "{cell:<width$}", width = widths[column]);
            } else {
                let _ = write!(line, "  {cell:>width$}", width = widths[column]);
            }
        }
        println!("{}", line.trim_end());
        if i == 0 {
            println!("{}", "-".repeat(line.trim_end().len()));
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Returns `false` if any suite failed.
fn run() -> Result<bool, Box<dyn Error>> {
    let Some(mut options) = parse_args()? else {
        println!("{USAGE}");
        return Ok(true);
    };

    if !options.boa.is_file() {
        return Err(format!(
            "no boa binary at `{}`; build it with \
             `cargo build --release --bin boa --features gc-stats`, or pass --boa",
            options.boa.display()
        )
        .into());
    }

    let suites_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benches/scripts/v8-benches");
    let temp_dir = std::env::temp_dir().join(format!("boa-v8-bench-{}", std::process::id()));
    fs::create_dir_all(&temp_dir)?;
    let perf_out = temp_dir.join("perf.csv");

    if options.perf && !perf_works(&perf_out) {
        eprintln!(
            "note: `perf stat` can't count instructions and cycles here, so IPC is skipped \
             (pass --no-perf to hide this note)"
        );
        options.perf = false;
    }

    let mut results = Vec::new();
    for &(suite, file) in &options.suites {
        let source = fs::read_to_string(suites_dir.join(file))?;
        let script = temp_dir.join(file);
        fs::write(&script, source + EPILOGUE)?;

        let mut runs = Vec::new();
        for i in 1..=options.runs {
            eprint!("\r{suite}: run {i}/{}", options.runs);
            let run = run_suite(&options, suite, &script, &perf_out)?;
            if let Some(error) = &run.error {
                eprintln!("\n{suite} failed: {error}");
            }
            runs.push(run);
        }
        eprintln!("\r{suite}: done{:width$}", "", width = 12);
        results.push((suite, runs));
    }

    // Best effort: a leftover temporary directory is harmless.
    fs::remove_dir_all(&temp_dir).ok();

    let all_ok = print_report(&options, &results);

    if let Some(path) = &options.json {
        write_json(&options, &results, path)?;
        println!("Wrote the raw results to {}", path.display());
    }

    Ok(all_ok)
}

/// Prints the summary table. Returns `false` if any run failed.
fn print_report(options: &Options, results: &[(&str, Vec<Run>)]) -> bool {
    let has_perf = results
        .iter()
        .flat_map(|(_, runs)| runs)
        .any(|run| run.cycles.is_some());
    let has_gc = results
        .iter()
        .flat_map(|(_, runs)| runs)
        .any(|run| run.gc.is_some());

    let mut header = vec!["suite", "score", "min-max", "wall s"];
    if has_perf {
        header.push("IPC");
    }
    if has_gc {
        header.extend(["GCs", "GC ms", "GC %"]);
    }
    let mut rows = vec![header.into_iter().map(str::to_owned).collect::<Vec<_>>()];

    let mut all_ok = true;
    let mut medians = Vec::new();
    for (suite, runs) in results {
        let scores: Vec<f64> = runs.iter().filter_map(|run| run.score).collect();
        let score = median(scores.clone());
        all_ok &= runs.iter().all(|run| run.error.is_none());
        medians.extend(score);

        let range = match (
            scores.iter().copied().reduce(f64::min),
            scores.iter().copied().reduce(f64::max),
        ) {
            (Some(min), Some(max)) => format!("{min}-{max}"),
            _ => "-".to_owned(),
        };

        let mut row = vec![
            (*suite).to_owned(),
            format_or_dash(score, |s| format!("{s}")),
            range,
            format_or_dash(median_of(runs, |run| Some(run.wall_secs)), |s| {
                format!("{s:.2}")
            }),
        ];
        if has_perf {
            row.push(format_or_dash(median_of(runs, Run::ipc), |ipc| {
                format!("{ipc:.2}")
            }));
        }
        if has_gc {
            row.push(format_or_dash(
                median_of(runs, |run| run.gc_number("collections")),
                |n| format!("{n}"),
            ));
            row.push(format_or_dash(
                median_of(runs, |run| run.gc_number("totalMs")),
                |ms| format!("{ms:.0}"),
            ));
            row.push(format_or_dash(median_of(runs, Run::gc_share), |share| {
                format!("{:.1}", share * 100.0)
            }));
        }
        rows.push(row);
    }

    println!();
    print_table(&rows);

    // The V8 suite's overall score is the geometric mean of the suite scores.
    if medians.len() == results.len() && results.len() > 1 {
        #[allow(clippy::cast_precision_loss)]
        let geomean = (medians.iter().map(|s| s.ln()).sum::<f64>() / medians.len() as f64).exp();
        println!("\ngeometric mean of the suite scores: {geomean:.0}");
    }

    println!(
        "\nScores are the median of {} run(s); higher is better. Wall time includes engine start up.",
        options.runs
    );
    if has_perf {
        println!(
            "IPC is instructions per cycle: near 4 means instruction bound, near 2 or below \
             means stalled on memory."
        );
    }
    if has_gc {
        println!("GC % is collector time as a share of the benchmark's run time (from `main()`).");
    } else {
        println!("Build boa with `--features gc-stats` to also see GC collections and time.");
    }

    all_ok
}

fn write_json(
    options: &Options,
    results: &[(&str, Vec<Run>)],
    path: &Path,
) -> Result<(), Box<dyn Error>> {
    let suites: Vec<_> = results
        .iter()
        .map(|(suite, runs)| {
            json!({
                "suite": suite,
                "medianScore": median_of(runs, |run| run.score),
                "runs": runs.iter().map(Run::to_json).collect::<Vec<_>>(),
            })
        })
        .collect();
    let report = json!({ "boa": options.boa, "runs": options.runs, "suites": suites });
    fs::write(path, serde_json::to_string_pretty(&report)? + "\n")?;
    Ok(())
}
