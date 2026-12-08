mod store;
mod replace;
mod atomic;
mod dotenv;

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
    /// Report where registered secrets and tokens appear in stdin text (positions only, never values)
    Scan {
        /// Read the text to scan from stdin
        #[arg(long, required = true)]
        stdin: bool,
        /// Print JSON: {"initialized","count","matches":[{"start","end","kind"}]} with UTF-16 offsets
        #[arg(long)]
        json: bool,
    },
    /// Register values from a .env file (KEY=VALUE). Numbers, booleans and values under 6 characters are skipped unless named in --keys or --all is given
    Import {
        /// Path to the .env file
        file: PathBuf,
        /// Register exactly these keys (comma-separated)
        #[arg(long, value_delimiter = ',', conflicts_with = "all")]
        keys: Option<Vec<String>>,
        /// Register every value, including numbers, booleans and short values
        #[arg(long)]
        all: bool,
        /// Show what would be registered without saving
        #[arg(long)]
        dry_run: bool,
        /// With --dry-run, print keys as JSON (never values)
        #[arg(long, requires = "dry_run")]
        json: bool,
    },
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
        Cmd::Scan { stdin: _, json } => {
            let mut input = String::new();
            std::io::stdin().take(8 * 1024 * 1024 + 1).read_to_string(&mut input)?;
            anyhow::ensure!(input.len() <= 8 * 1024 * 1024, "text input exceeds 8 MiB");
            let initialized = path.try_exists()?;
            let entries = if initialized { store::Store::load(&path)?.entries } else { Vec::new() };
            let found = replace::scan(&entries, &input)?;
            if json {
                let matches: Vec<String> = found
                    .iter()
                    .map(|f| format!(r#"{{"start":{},"end":{},"kind":"{}"}}"#, f.start, f.end, if f.secret { "secret" } else { "token" }))
                    .collect();
                println!(r#"{{"initialized":{initialized},"count":{},"matches":[{}]}}"#, entries.len(), matches.join(","));
            } else {
                for f in &found {
                    println!("{}-{}\t{}", f.start, f.end, if f.secret { "secret" } else { "token" });
                }
            }
        }
        Cmd::Import { file, keys, all, dry_run, json } => run_import(&path, &file, keys, all, dry_run, json)?,
    }
    Ok(())
}

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn run_import(store_path: &std::path::Path, file: &std::path::Path, keys: Option<Vec<String>>, all: bool, dry_run: bool, json: bool) -> Result<()> {
    let mut s = store::Store::load(store_path)?;
    let text = std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let vars = dotenv::parse(&text);
    if let Some(keys) = &keys {
        for k in keys {
            let var = vars.iter().find(|v| &v.key == k).with_context(|| format!("key not found in {}: {k}", file.display()))?;
            anyhow::ensure!(dotenv::not_suggested(&var.value) != Some("invalid"), "{k}: value contains a tab or newline");
        }
    }
    if json {
        let items: Vec<String> = vars
            .iter()
            .map(|v| {
                let reason = dotenv::not_suggested(&v.value);
                let registered = s.entries.iter().any(|(k, _)| k == &v.value);
                format!(
                    r#"{{"key":{},"suggested":{},"registered":{registered},"reason":{}}}"#,
                    json_str(&v.key),
                    reason.is_none(),
                    reason.map_or("null".to_string(), json_str)
                )
            })
            .collect();
        println!(r#"{{"keys":[{}]}}"#, items.join(","));
        return Ok(());
    }
    let (mut added, mut existing, mut skipped) = (0, 0, 0);
    for v in &vars {
        let reason = dotenv::not_suggested(&v.value);
        let chosen = match &keys {
            Some(keys) => keys.contains(&v.key),
            None => reason.is_none() || (all && reason != Some("invalid")),
        };
        if !chosen {
            skipped += 1;
            println!("skipped {} ({})", v.key, reason.unwrap_or("not selected"));
            continue;
        }
        let new = if dry_run { !s.entries.iter().any(|(k, _)| k == &v.value) } else { s.add(&v.value)?.1 };
        if new {
            added += 1;
            println!("{} {}", if dry_run { "would add" } else { "added  " }, v.key);
        } else {
            existing += 1;
            println!("exists  {}", v.key);
        }
    }
    if !dry_run && added > 0 {
        s.save()?;
    }
    println!("{} {added} added, {existing} existing, {skipped} skipped", if dry_run { "[dry-run]" } else { "done:" });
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
