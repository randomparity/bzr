//! Synthetic helper compiled by the credential-command process tests.
use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let mode = args.next().ok_or("missing fixture mode")?;
    if mode == "hold-open" {
        let stop = std::path::PathBuf::from(args.next().ok_or("missing stop file")?);
        std::fs::write(stop.with_extension("pid"), std::process::id().to_string())?;
        let start = Instant::now();
        while !stop.is_file() && start.elapsed() < Duration::from_secs(45) {
            std::fs::write(
                stop.with_extension("heartbeat"),
                start.elapsed().as_nanos().to_string(),
            )?;
            std::thread::sleep(Duration::from_millis(50));
        }
        std::fs::write(stop.with_extension("done"), [])?;
        return Ok(ExitCode::SUCCESS);
    }
    let marker = args.next().ok_or("missing marker path")?;
    writeln!(
        OpenOptions::new().create(true).append(true).open(&marker)?,
        "run"
    )?;
    if ["hold", "service", "cancel"].contains(&mode.as_str()) {
        let marker = std::path::Path::new(&marker);
        std::fs::write(
            marker.with_extension("parent"),
            std::process::id().to_string(),
        )?;
        Command::new(env::current_exe()?)
            .arg("hold-open")
            .arg(marker.with_extension("stop"))
            .stdin(Stdio::null())
            .stdout(if mode == "service" {
                Stdio::null()
            } else {
                Stdio::inherit()
            })
            .stderr(Stdio::null())
            .spawn()?;
        if mode == "cancel" {
            let deadline = Instant::now() + Duration::from_secs(15);
            while !marker.with_extension("release").exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        if mode == "service" {
            writeln!(std::io::stdout(), "synthetic-key-950")?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    assert_eq!(
        args.collect::<Vec<_>>(),
        ["two words", "--flag", "", "$literal"]
    );
    if mode == "prompt" {
        std::fs::write(
            std::path::Path::new(&marker).with_extension("pid"),
            std::process::id().to_string(),
        )?;
        writeln!(std::io::stderr(), "fixture ready")?;
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        write!(std::io::stderr(), "prompt read: {line}")?;
    }
    if mode == "ok" {
        writeln!(std::io::stdout(), "synthetic-key-950")?;
        return Ok(ExitCode::SUCCESS);
    }
    writeln!(std::io::stdout(), "SYNTHETIC_PRIVATE_STDOUT")?;
    Ok(ExitCode::from(17))
}
