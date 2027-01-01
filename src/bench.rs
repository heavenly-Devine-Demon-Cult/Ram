//! Benchmark runner for RAM (`ram bench`).
//!
//! Compiles a program natively (when `--native` is enabled) and measures
//! interpreter and/or native execution over `runs` iterations, reporting
//! min/avg/max latency in milliseconds and the native speedup factor.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::{interp, loader, project, target};

pub struct BenchOptions {
    pub file: String,
    pub runs: usize,
    pub interp: bool,
    pub native: bool,
    pub json: bool,
}

#[derive(Debug, Clone)]
struct Stats {
    min_ms: f64,
    avg_ms: f64,
    max_ms: f64,
    samples: Vec<f64>,
}

fn compute_stats(samples: Vec<f64>) -> Stats {
    let mut min_ms = f64::INFINITY;
    let mut max_ms = 0.0_f64;
    let mut sum = 0.0_f64;
    for &s in &samples {
        if s < min_ms {
            min_ms = s;
        }
        if s > max_ms {
            max_ms = s;
        }
        sum += s;
    }
    let avg_ms = if samples.is_empty() {
        0.0
    } else {
        sum / samples.len() as f64
    };
    if !min_ms.is_finite() {
        min_ms = 0.0;
    }
    Stats {
        min_ms,
        avg_ms,
        max_ms,
        samples,
    }
}

fn temp_bench_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("ram_bench_{}_{}", std::process::id(), nanos))
}

fn format_samples(samples: &[f64]) -> String {
    samples
        .iter()
        .map(|s| format!("{:.3}", s))
        .collect::<Vec<_>>()
        .join(",")
}

fn stats_json(st: &Option<Stats>) -> String {
    match st {
        None => "null".to_string(),
        Some(s) => format!(
            "{{\"min_ms\":{:.3},\"avg_ms\":{:.3},\"max_ms\":{:.3},\"samples_ms\":[{}]}}",
            s.min_ms,
            s.avg_ms,
            s.max_ms,
            format_samples(&s.samples)
        ),
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn run(opts: &BenchOptions) -> Result<(), String> {
    if opts.runs == 0 {
        return Err("--runs must be at least 1".to_string());
    }
    if !opts.interp && !opts.native {
        return Err("benchmark needs at least one of --interp or --native".to_string());
    }

    let prog = loader::load_program(&opts.file)?;
    interp::static_validate(&prog)?;

    let interp_stats = if opts.interp {
        let mut samples = Vec::with_capacity(opts.runs);
        for _ in 0..opts.runs {
            let start = Instant::now();
            interp::run(&prog, &[])?;
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        Some(compute_stats(samples))
    } else {
        None
    };

    let mut compile_ms: Option<f64> = None;
    let native_stats = if opts.native {
        let selected = target::select_target(None)?;
        let c_code = crate::check_program_for(&prog, selected.spec.runtime)?;
        let dir = temp_bench_dir();
        fs::create_dir_all(&dir)
            .map_err(|e| format!("failed to create temp bench dir: {}", e))?;
        let c_path = dir.join("bench.c");
        let exe_path = dir.join(format!("bench{}", selected.spec.exe_suffix));
        let compile_start = Instant::now();
        let compile_res = project::compile_c_code_for_target(
            &c_code,
            &c_path,
            &exe_path,
            "O3",
            &project::LinkOptions::default(),
            selected.spec,
        );
        if let Err(e) = compile_res {
            let _ = fs::remove_dir_all(&dir);
            return Err(e);
        }
        compile_ms = Some(compile_start.elapsed().as_secs_f64() * 1000.0);

        let mut samples = Vec::with_capacity(opts.runs);
        for _ in 0..opts.runs {
            let start = Instant::now();
            let status = Command::new(&exe_path)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .status()
                .map_err(|e| format!("failed to execute benchmark binary: {}", e))?;
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
            if !status.success() {
                let _ = fs::remove_dir_all(&dir);
                return Err(format!("native benchmark exited with {}", status));
            }
        }
        let _ = fs::remove_dir_all(&dir);
        Some(compute_stats(samples))
    } else {
        None
    };

    let speedup = match (&interp_stats, &native_stats) {
        (Some(it), Some(nt)) if nt.avg_ms > 0.0 => Some(it.avg_ms / nt.avg_ms),
        _ => None,
    };

    if opts.json {
        let compile_json = match compile_ms {
            Some(ms) => format!("{:.3}", ms),
            None => "null".to_string(),
        };
        let speedup_json = match speedup {
            Some(s) => format!("{:.2}", s),
            None => "null".to_string(),
        };
        println!(
            "{{\"file\":\"{}\",\"runs\":{},\"compile_ms\":{},\"interp\":{},\"native\":{},\"speedup\":{}}}",
            json_escape(&opts.file),
            opts.runs,
            compile_json,
            stats_json(&interp_stats),
            stats_json(&native_stats),
            speedup_json
        );
        return Ok(());
    }

    println!("bench {} ({} run{})", opts.file, opts.runs, if opts.runs == 1 { "" } else { "s" });
    if let Some(st) = &interp_stats {
        println!(
            "  interp : min {:.3} ms | avg {:.3} ms | max {:.3} ms",
            st.min_ms, st.avg_ms, st.max_ms
        );
    }
    if let Some(st) = &native_stats {
        if let Some(cm) = compile_ms {
            println!("  compile: {:.3} ms (-O3)", cm);
        }
        println!(
            "  native : min {:.3} ms | avg {:.3} ms | max {:.3} ms",
            st.min_ms, st.avg_ms, st.max_ms
        );
    }
    if let Some(sp) = speedup {
        println!("  speedup: {:.2}x native vs interpreter", sp);
    }
    Ok(())
}
