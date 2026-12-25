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
    // Normal repo: the worktree directory name.
    if let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--show-toplevel"])
        .output()
    {
        if out.status.success() {
            let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if let Some(name) = Path::new(&raw).file_name() {
                return Some(name.to_string_lossy().to_string());
            }
        }
    }
    // Bare repo has no worktree: fall back to the git dir, minus a `.git` suffix.
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--absolute-git-dir"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let name = Path::new(&raw).file_name()?.to_string_lossy().to_string();
    let name = name.strip_suffix(".git").unwrap_or(&name);
    if name.is_empty() {
        // The git dir itself is literally named `.git`: use its parent.
        Path::new(&raw)
            .parent()?
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
    } else {
        Some(name.to_string())
    }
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

    // An empty repository (no HEAD yet) is not an error here: returning no
    // commits lets the caller print its friendly "is this empty?" message
    // instead of relaying git's raw `fatal:` line.
    let head = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--verify", "-q", "HEAD"])
        .output()
        .map_err(|e| format!("could not run `git`: {e}"))?;
    if !head.status.success() {
        return Ok(Vec::new());
    }

    // `-z` + quotepath off: paths come through raw and NUL-terminated, so
    // non-ASCII names are not octal-escaped and names containing tabs or
    // newlines survive parsing intact.
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["-c", "core.quotepath=false"])
        .arg("log")
        .arg("--reverse")
        .arg("-z")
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
    // With `-z`, every record is NUL-terminated: a commit header
    // (`\x01hash\x02time\x02author\x02subject`), then one
    // `added\tdeleted\tpath` record per file. The first file record of a
    // commit carries a leading newline. Paths are raw, so they may contain
    // tabs, newlines and non-ASCII characters.
    let mut commits: Vec<Commit> = Vec::new();

    for token in text.split('\0') {
        if token.is_empty() {
            continue;
        }
        if let Some(rest) = token.strip_prefix('\u{1}') {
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
            let line = token.strip_prefix('\n').unwrap_or(token);
            let mut it = line.splitn(3, '\t');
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
        // `-z` framing: NUL-terminated records, first file record of each
        // commit prefixed with a newline.
        let raw = "\u{1}aaa\u{2}1700000000\u{2}Ada\u{2}init\0\
                   \n12\t0\tsrc/main.rs\0\
                   -\t-\tassets/logo.png\0\
                   \u{1}bbb\u{2}1700003600\u{2}Grace\u{2}add readme\0\
                   \n3\t1\tREADME.md\0";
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

    #[test]
    fn parses_paths_with_tabs_newlines_and_non_ascii() {
        let raw = "\u{1}aaa\u{2}1700000000\u{2}Ada\u{2}init\0\
                   \n1\t0\ttab\tname.rs\0\
                   2\t0\t\u{4e2d}\u{6587} \u{6587}\u{4ef6}.md\0\
                   3\t0\tline\nbreak.txt\0";
        let commits = parse(raw);
        assert_eq!(commits.len(), 1);
        let paths: Vec<&str> = commits[0].files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "tab\tname.rs",
                "\u{4e2d}\u{6587} \u{6587}\u{4ef6}.md",
                "line\nbreak.txt"
            ]
        );
    }
}
