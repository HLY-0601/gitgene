//! Reading history straight out of the `git` binary. No libgit2, no crates.

use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct FileChange {
    pub path: String,
    pub added: u64,
    pub deleted: u64,
}

#[derive(Debug, Clone)]
pub struct Commit {
    pub hash: String,
    pub time: i64,
    pub author: String,
    pub subject: String,
    pub files: Vec<FileChange>,
}

impl Commit {
    /// Total lines touched (added + deleted).
    pub fn churn(&self) -> u64 {
        self.files.iter().map(|f| f.added + f.deleted).sum()
    }
}

/// The repository's directory name, used as the default title.
pub fn repo_name(repo: &str) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Path::new(&raw)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
}

/// Load up to `max_commits` of the most recent history, oldest first.
pub fn load(repo: &str, max_commits: usize) -> Result<Vec<Commit>, String> {
    let check = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--git-dir"])
        .output()
        .map_err(|e| format!("could not run `git`: {e}"))?;

    if !check.status.success() {
        let err = String::from_utf8_lossy(&check.stderr);
        let err = err.trim();
        if err.is_empty() {
            return Err(format!("`{repo}` is not a git repository"));
        }
        return Err(format!("`{repo}` is not a git repository ({err})"));
    }

    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .arg("log")
        .arg("--reverse")
        .arg("--no-renames")
        .arg("--numstat")
        .arg(format!("-n{}", max_commits.max(1)))
        .arg("--format=%x01%H%x02%at%x02%an%x02%s")
        .output()
        .map_err(|e| format!("could not run `git`: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git log failed: {}", err.trim()));
    }

    Ok(parse(&String::from_utf8_lossy(&out.stdout)))
}

fn parse(text: &str) -> Vec<Commit> {
    let mut commits: Vec<Commit> = Vec::new();

    for raw in text.split('\n') {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }

        if let Some(rest) = line.strip_prefix('\u{1}') {
            let mut it = rest.splitn(4, '\u{2}');
            let hash = it.next().unwrap_or("").to_string();
            let time = it.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
            let author = it.next().unwrap_or("").to_string();
            let subject = it.next().unwrap_or("").to_string();
            commits.push(Commit {
                hash,
                time,
                author,
                subject,
                files: Vec::new(),
            });
        } else {
            let mut it = line.split('\t');
            let a = it.next().unwrap_or("");
            let d = it.next().unwrap_or("");
            let path = it.next().unwrap_or("");
            if path.is_empty() {
                continue;
            }
            // `-` means binary: git reports no line counts. Treat as zero.
            let added = a.parse::<u64>().unwrap_or(0);
            let deleted = d.parse::<u64>().unwrap_or(0);
            if let Some(c) = commits.last_mut() {
                c.files.push(FileChange {
                    path: path.to_string(),
                    added,
                    deleted,
                });
            }
        }
    }

    commits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commits_and_numstat() {
        let raw = "\u{1}aaa\u{2}1700000000\u{2}Ada\u{2}init\n\
                   12\t0\tsrc/main.rs\n\
                   -\t-\tassets/logo.png\n\
                   \n\
                   \u{1}bbb\u{2}1700003600\u{2}Grace\u{2}add readme\n\
                   3\t1\tREADME.md\n";
        let commits = parse(raw);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].hash, "aaa");
        assert_eq!(commits[0].author, "Ada");
        assert_eq!(commits[0].files.len(), 2);
        assert_eq!(commits[0].files[0].added, 12);
        assert_eq!(commits[0].files[1].added, 0);
        assert_eq!(commits[1].subject, "add readme");
        assert_eq!(commits[1].churn(), 4);
    }
}
