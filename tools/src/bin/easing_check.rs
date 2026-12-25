use exoalight_shared::easing::{ease, parse_easing};
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(error) = run() {
        eprintln!("easing-check: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1).peekable();
    let mut probe = false;
    let mut data =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/behaviour/easing");
    let mut names = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--probe" => probe = true,
            "--data" => data = PathBuf::from(args.next().ok_or("--data needs a folder")?),
            _ => names.push(arg),
        }
    }
    if probe {
        run_probes(&data, names)
    } else {
        run_samples(&data, names)
    }
}

fn run_samples(data: &Path, names: Vec<String>) -> Result<(), Box<dyn Error>> {
    let samples: BTreeMap<String, Vec<[f64; 2]>> =
        serde_json::from_slice(&fs::read(data.join("samples.json"))?)?;
    let strings: BTreeMap<String, String> =
        serde_json::from_slice(&fs::read(data.join("strings.json"))?)?;
    let names = if names.is_empty() {
        samples.keys().cloned().collect()
    } else {
        names
    };
    let mut all_ok = true;
    for name in names {
        let Some(recorded) = samples.get(&name) else {
            println!("SKIP  {name}: no samples recorded");
            continue;
        };
        let Some(expression) = strings.get(&name) else {
            println!("SKIP  {name}: no easing string recorded");
            continue;
        };
        let mut points = recorded.clone();
        points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        points.dedup();
        let easing = parse_easing(Some(expression));
        let mut worst = (0.0_f64, [0.0; 2], 0.0_f32);
        for point in &points {
            let got = ease(&easing, point[0] as f32);
            let error = (f64::from(got) - point[1]).abs();
            if error.total_cmp(&worst.0).is_gt() {
                worst = (error, *point, got);
            }
        }
        let good = worst.0 < 2e-5;
        all_ok &= good;
        println!("{}  {:13} {:3} samples, largest error {:.2e} at p = {:.6} (reference {:.6}, ours {:.6})  [{}]",
            if good {"PASS"} else {"FAIL"}, name, points.len(), worst.0, worst.1[0], worst.1[1], worst.2, expression);
    }
    if all_ok {
        Ok(())
    } else {
        Err("one or more easing samples exceeded tolerance".into())
    }
}

fn run_probes(data: &Path, names: Vec<String>) -> Result<(), Box<dyn Error>> {
    let folder = data.join("probe");
    let names = if names.is_empty() {
        let mut found = Vec::new();
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
                continue;
            };
            if let Some(name) = file.strip_suffix(".variants.json") {
                if folder.join(format!("{name}.json")).is_file() {
                    found.push(name.to_owned());
                }
            }
        }
        found.sort();
        found
    } else {
        names
    };
    let mut all_ok = true;
    for name in names {
        let data_points: BTreeMap<String, Vec<[f64; 2]>> =
            serde_json::from_slice(&fs::read(folder.join(format!("{name}.json")))?)?;
        for (expression, points) in data_points {
            if points.is_empty() {
                println!("SKIP  {expression}: no samples");
                continue;
            }
            let easing = if expression.is_empty() {
                None
            } else {
                Some(parse_easing(Some(&expression)))
            };
            let mut worst = (0.0_f64, [0.0; 2], 0.0_f32);
            for point in &points {
                let p = point[0];
                let probes = [-1e-4, 0.0, 1e-4];
                let mut near = [0.0_f32; 3];
                for (i, delta) in probes.into_iter().enumerate() {
                    let input = (p + delta).clamp(0.0, 1.0) as f32;
                    near[i] = easing.as_ref().map_or(input, |e| ease(e, input));
                }
                let low = near
                    .iter()
                    .copied()
                    .map(f64::from)
                    .fold(f64::INFINITY, f64::min);
                let high = near
                    .iter()
                    .copied()
                    .map(f64::from)
                    .fold(f64::NEG_INFINITY, f64::max);
                let error = (low - point[1]).max(point[1] - high).max(0.0);
                if error.total_cmp(&worst.0).is_gt() {
                    worst = (error, *point, near[1]);
                }
            }
            let good = worst.0 < 5e-4;
            all_ok &= good;
            println!("{}  {:40} {:4} samples, largest error {:.2e} at p = {:.4} (reference {:.5}, ours {:.5})",
                if good {"PASS"} else {"FAIL"}, if expression.is_empty() {"linear"} else {&expression}, points.len(), worst.0, worst.1[0], worst.1[1], worst.2);
        }
    }
    if all_ok {
        Ok(())
    } else {
        Err("one or more easing probes exceeded tolerance".into())
    }
}
