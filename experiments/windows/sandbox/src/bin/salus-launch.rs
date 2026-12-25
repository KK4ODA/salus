//! `salus-launch [--container NAME] SECONDS PROGRAM ARGS...`
//! `{folder}` in an argument becomes the container's own folder.

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{io::Write, path::PathBuf, time::Duration};
    let mut args = std::env::args().skip(1).peekable();
    let container = args.next_if_eq("--container").and_then(|_| args.next());
    let seconds = args.next().ok_or("seconds missing")?.parse()?;
    let exe = PathBuf::from(args.next().ok_or("program missing")?);
    let folder = match &container {
        Some(name) => salus_sandbox::container_folder(name)?,
        None => std::env::temp_dir().join("salus-open"),
    };
    let args = args
        .map(|a| a.replace("{folder}", &folder.to_string_lossy()))
        .collect();
    let out = salus_sandbox::run(salus_sandbox::Spec {
        exe: &exe,
        args,
        input: Vec::new(),
        container: container.as_deref(),
        memory: None,
        children: true,
        environment: true,
        time: Duration::from_secs(seconds),
        max_output: 1 << 20,
    })?;
    std::io::stdout().write_all(&out.output)?;
    eprintln!("{:?}", out.end);
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
