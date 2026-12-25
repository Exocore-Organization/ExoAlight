use exoalight_shared::project::{FrameRate, Project};
use exoalight_shared::storage::{load_project, save_project};
use std::env;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    if let Err(error) = run() {
        eprintln!("exoalight-tools: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("project") => match args.next().as_deref() {
            Some("create") => {
                let path = args.next().ok_or("usage: exoalight-tools project create <path> <title> <width> <height> <fps-num> <fps-den>")?;
                let title = args.next().ok_or("project title is required")?;
                let width: u32 = args.next().ok_or("width is required")?.parse()?;
                let height: u32 = args.next().ok_or("height is required")?.parse()?;
                let fps_num: u32 = args
                    .next()
                    .ok_or("frame rate numerator is required")?
                    .parse()?;
                let fps_den: u32 = args
                    .next()
                    .ok_or("frame rate denominator is required")?
                    .parse()?;
                let id = SystemTime::now()
                    .duration_since(UNIX_EPOCH)?
                    .as_nanos()
                    .to_string();
                let project = Project::new(
                    id,
                    title,
                    width,
                    height,
                    FrameRate {
                        numerator: fps_num,
                        denominator: fps_den,
                    },
                );
                save_project(Path::new(&path), &project)?;
                println!(
                    "created {} ({}x{}, {}/{} fps)",
                    path, width, height, fps_num, fps_den
                );
                Ok(())
            }
            Some("validate") => {
                let path = args
                    .next()
                    .ok_or("usage: exoalight-tools project validate <path>")?;
                let project = load_project(Path::new(&path))?;
                println!(
                    "valid project: {} — {} ({}x{}, {}/{} fps, {} frames)",
                    project.id,
                    project.title,
                    project.width,
                    project.height,
                    project.frame_rate.numerator,
                    project.frame_rate.denominator,
                    project.duration_frames
                );
                Ok(())
            }
            _ => Err("usage: exoalight-tools project <create|validate> ...".into()),
        },
        Some("adb-api") => {
            println!("{}", exoalight_tools::sdk::api_level());
            Ok(())
        }
        _ => Err("commands: project create, project validate, adb-api".into()),
    }
}
