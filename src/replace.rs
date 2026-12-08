use aho_corasick::{AhoCorasick, MatchKind};
use anyhow::Result;
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub enum Direction {
    Mask,
    Unmask,
}

pub struct Report {
    pub scanned: usize,
    pub changed: Vec<(PathBuf, usize)>,
}

const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target"];

/// Replace all secrets (or tokens) under `root` in one Aho-Corasick pass per file.
fn matcher(entries: &[(String, String)], dir: Direction) -> Result<(AhoCorasick, Vec<&str>, Vec<&str>)> {
    // Patterns → replacements. For masking, existing tokens are also patterns that map to
    // themselves, so a secret that happens to appear inside a token (e.g. "12") is never
    // replaced there — this makes `mask` idempotent. LeftmostLongest prefers the longer match.
    let mut pats: Vec<&str> = Vec::new();
    let mut reps: Vec<&str> = Vec::new();
    for (orig, tok) in entries {
        match dir {
            Direction::Mask => {
                pats.push(orig);
                reps.push(tok);
                pats.push(tok);
                reps.push(tok);
            }
            Direction::Unmask => {
                pats.push(tok);
                reps.push(orig);
            }
        }
    }
    let ac = AhoCorasick::builder().match_kind(MatchKind::LeftmostLongest).build(&pats)?;
    Ok((ac, pats, reps))
}

pub fn transform(entries: &[(String, String)], input: &str, dir: Direction) -> Result<String> {
    if entries.is_empty() {
        return Ok(input.to_string());
    }
    let (ac, _, reps) = matcher(entries, dir)?;
    Ok(ac.replace_all(input, &reps))
}

/// A registered secret or token found in text. Offsets are UTF-16 code units (editor-native).
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub secret: bool,
}

/// Locate registered secrets and their tokens in `input` without changing it.
pub fn scan(entries: &[(String, String)], input: &str) -> Result<Vec<Found>> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    // Mask patterns alternate [secret, token, secret, token, ...].
    let (ac, _, _) = matcher(entries, Direction::Mask)?;
    let mut found = Vec::new();
    let (mut byte, mut unit) = (0usize, 0usize);
    let mut advance = |to: usize| {
        unit += input[byte..to].chars().map(char::len_utf16).sum::<usize>();
        byte = to;
        unit
    };
    for m in ac.find_iter(input) {
        let start = advance(m.start());
        let end = advance(m.end());
        found.push(Found { start, end, secret: m.pattern().as_usize() % 2 == 0 });
    }
    Ok(found)
}

pub fn run(entries: &[(String, String)], root: &Path, dir: Direction, dry_run: bool) -> Result<Report> {
    let (ac, pats, reps) = matcher(entries, dir)?;
    let files = collect_files(root)?;
    let changed: Vec<(PathBuf, usize)> = files
        .par_iter()
        .filter_map(|p| process(&ac, &pats, &reps, p, dry_run).transpose())
        .collect::<Result<_>>()?;
    let mut changed = changed;
    changed.sort();
    Ok(Report { scanned: files.len(), changed })
}

fn collect_files(root: &Path) -> Result<Vec<PathBuf>> {
    if root.is_file() {
        return Ok(vec![root.to_path_buf()]);
    }
    ignore::WalkBuilder::new(root)
        .hidden(false)
        .filter_entry(|e| !SKIP_DIRS.iter().any(|d| e.file_name() == *d))
        .build()
        .filter_map(|entry| match entry {
            Ok(e) if e.file_type().is_some_and(|t| t.is_file()) => Some(Ok(e.into_path())),
            Ok(_) => None,
            Err(e) => Some(Err(e.into())),
        })
        .collect()
}

fn process(ac: &AhoCorasick, pats: &[&str], reps: &[&str], path: &Path, dry_run: bool) -> Result<Option<(PathBuf, usize)>> {
    let data = fs::read(path)?;
    if data[..data.len().min(8192)].contains(&0) {
        return Ok(None); // binary
    }
    let mut out = Vec::with_capacity(data.len());
    let mut n = 0;
    ac.replace_all_with_bytes(&data, &mut out, |m, _, dst| {
        let i = m.pattern().as_usize();
        if pats[i] != reps[i] {
            n += 1;
        }
        dst.extend_from_slice(reps[i].as_bytes());
        true
    });
    if n == 0 {
        return Ok(None);
    }
    if !dry_run {
        crate::atomic::write(path, &out)?;
    }
    Ok(Some((path.to_path_buf(), n)))
}
