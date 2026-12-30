//! PERSPECTIVA without a window, started with the computer when the person ticked it: opens the window
//! when a button of BIMCraft or SketchCraft asks for a drawing.

use perspectiva_project::{Attendant, Program, Startup, be_attendant, folder, is_present};
use std::error::Error;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

const PERIOD: Duration = Duration::from_secs(1);
/// How many periods the one before is waited for: it takes one to see that it is no longer wanted.
const PATIENCE: u32 = 10;

fn start(program: &Path, args: &[&str]) -> std::io::Result<Child> {
    let mut c = Command::new(program);
    c.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c.spawn()
}

/// Works until the person no longer wants it.
pub fn attend() -> Result<(), Box<dyn Error>> {
    let folder = folder().ok_or("this computer has no folder for settings")?;
    let startup = Startup::of_this_computer().ok_or("only the Windows version attends to buttons")?;
    let mut right = None;
    for _ in 0..PATIENCE {
        right = be_attendant(&folder)?;
        if right.is_some() {
            break;
        }
        std::thread::sleep(PERIOD);
    }
    if right.is_none() {
        return Ok(());
    }
    let version = || {
        std::fs::metadata(startup.program())
            .and_then(|m| m.modified())
            .ok()
    };
    let own = version();
    let mut last: Option<SystemTime> = own;
    let mut attendant = Attendant::of_this_computer();
    // Those opened from here: their end is taken note of, as the system asks.
    let mut windows: Vec<Child> = Vec::new();
    while startup.enabled() {
        std::thread::sleep(PERIOD);
        windows.retain_mut(|w| matches!(w.try_wait(), Ok(None)));
        // A new version takes over, once it is written whole.
        let now = version();
        if now.is_some() && now != own && now == last {
            drop(right);
            start(startup.program(), &["--attendant"])?;
            return Ok(());
        }
        last = now;
        // One just opened from here takes a moment to say so.
        if !windows.is_empty() || is_present(&folder) {
            attendant.rest();
            continue;
        }
        if let Some(program) = attendant.look() {
            let name = match program {
                Program::Bimcraft => "bimcraft",
                Program::Sketchcraft => "sketchcraft",
            };
            match start(startup.program(), &["--live", name]) {
                Ok(w) => windows.push(w),
                Err(e) => tracing::error!("PERSPECTIVA does not open: {e}"),
            }
        }
    }
    Ok(())
}
