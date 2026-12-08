mod store;
mod replace;
mod atomic;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::io::{Read, Write};

#[derive(Parser)]
#[command(name = "ossm", version, about = "Open Source Secret Manager — mask secrets in your project with [[MASKED-UUID]] tokens")]
struct Cli {
    /// Project name (default: current folder name)
    #[arg(long, global = true)]
    project: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create the project secret store in the platform's data directory
    Init,
    /// Register a secret value and generate its [[MASKED-UUID]] token
    Add {
        #[arg(required_unless_present = "stdin", conflicts_with = "stdin")]
        value: Option<String>,
        /// Read the exact secret from stdin instead of exposing it in process arguments
        #[arg(long)]
        stdin: bool,
    },
    /// Replace secret values with tokens
    Mask(Target),
    /// Replace tokens with the original secret values
    Unmask(Target),
    /// List registered secrets (values partially hidden)
    List,
}

#[derive(clap::Args)]
struct Target {
    /// Folder or file to process
    #[arg(short = 'f', long = "file", default_value = ".")]
    path: PathBuf,
    /// Transform stdin and write only the resulting text to stdout; do not touch files
    #[arg(long, conflicts_with_all = ["path", "dry_run"])]
    stdin: bool,
    /// Show what would change without writing
    #[arg(long)]
    dry_run: bool,
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let project = match cli.project {
        Some(p) => p,
        None => std::env::current_dir()?
            .file_name()
            .context("cannot determine project name from current folder; use --project")?
            .to_string_lossy()
            .into_owned(),
    };
    let path = store::store_path(&project)?;

    match cli.cmd {
        Cmd::Init => {
            let created = store::init(&path)?;
            println!("{} {}", if created { "created" } else { "exists " }, path.display());
        }
        Cmd::Add { value, stdin } => {
            let value = if stdin {
                let mut input = String::new();
                std::io::stdin().take(1024 * 1024 + 1).read_to_string(&mut input)?;
                anyhow::ensure!(input.len() <= 1024 * 1024, "secret input exceeds 1 MiB");
                input
            } else {
                value.context("secret value is required")?
            };
            let mut s = store::Store::load(&path)?;
            let (token, new) = s.add(&value)?;
            if new {
                s.save()?;
                println!("added   {token}");
            } else {
                println!("exists  {token}");
            }
        }
        Cmd::Mask(t) => run_replace(&path, t, replace::Direction::Mask)?,
        Cmd::Unmask(t) => run_replace(&path, t, replace::Direction::Unmask)?,
        Cmd::List => {
            let s = store::Store::load(&path)?;
            println!("{}  ({} secrets)", path.display(), s.entries.len());
            for (k, v) in &s.entries {
                println!("{}\t{v}", store::hide(k));
            }
        }
    }
    Ok(())
}

fn run_replace(store_path: &std::path::Path, t: Target, dir: replace::Direction) -> Result<()> {
    if t.stdin {
        let s = store::Store::load(store_path)?;
        let mut input = String::new();
        std::io::stdin().take(8 * 1024 * 1024 + 1).read_to_string(&mut input)?;
        anyhow::ensure!(input.len() <= 8 * 1024 * 1024, "text input exceeds 8 MiB");
        let output = replace::transform(&s.entries, &input, dir)?;
        std::io::stdout().write_all(output.as_bytes())?;
        return Ok(());
    }
    if !t.path.try_exists().with_context(|| format!("checking {}", t.path.display()))? {
        eprintln!("WARNING: path does not exist: {}; no files processed", t.path.display());
        return Ok(());
    }
    let s = store::Store::load(store_path)?;
    if s.entries.is_empty() {
        println!("no secrets registered — run `ossm add <value>` first");
        return Ok(());
    }
    let start = std::time::Instant::now();
    let report = replace::run(&s.entries, &t.path, dir, t.dry_run)?;
    for (file, n) in &report.changed {
        let shown = file.strip_prefix(&t.path).unwrap_or(file);
        println!("{}{}  ({n})", if t.dry_run { "would change " } else { "" }, shown.display());
    }
    println!(
        "{} {} replacements in {} files ({} scanned, {:.0?})",
        if t.dry_run { "[dry-run]" } else { "done:" },
        report.changed.iter().map(|(_, n)| n).sum::<usize>(),
        report.changed.len(),
        report.scanned,
        start.elapsed()
    );
    Ok(())
}
