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
pub fn run(entries: &[(String, String)], root: &Path, dir: Direction, dry_run: bool) -> Result<Report> {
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

    let files = collect_files(root);
    let changed: Vec<(PathBuf, usize)> = files
        .par_iter()
        .filter_map(|p| process(&ac, &pats, &reps, p, dry_run).transpose())
        .collect::<Result<_>>()?;
    let mut changed = changed;
    changed.sort();
    Ok(Report { scanned: files.len(), changed })
}

fn collect_files(root: &Path) -> Vec<PathBuf> {
    if root.is_file() {
        return vec![root.to_path_buf()];
    }
    ignore::WalkBuilder::new(root)
        .hidden(false)
        .filter_entry(|e| !SKIP_DIRS.iter().any(|d| e.file_name() == *d))
        .build()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(|e| e.into_path())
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
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".ossm-tmp");
        let tmp = PathBuf::from(tmp);
        fs::write(&tmp, &out)?;
        if let Ok(meta) = fs::metadata(path) {
            let _ = fs::set_permissions(&tmp, meta.permissions());
        }
        fs::rename(&tmp, path)?;
    }
    Ok(Some((path.to_path_buf(), n)))
}
