mod git;
mod render;
mod theme;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
gitgene — turn git history into a DNA helix

USAGE:
    gitgene [PATH] [OPTIONS]

ARGS:
    <PATH>    path to a git repository (default: current directory)

OPTIONS:
    -o, --output <FILE>       write the SVG to FILE (default: stdout)
    -w, --width <PX>          output width in pixels (default: 1600)
        --max-commits <N>     how many recent commits to read (default: 1500)
        --max-files <N>       files drawn in the gene-band panel (default: 18)
        --buckets <N>         max timeline buckets (default: 300)
        --title <TEXT>        override the title (default: repository name)
        --theme <dark|light>  colour theme (default: dark)
    -h, --help                show this help
    -V, --version             show the version

EXAMPLES:
    gitgene . > dna.svg
    gitgene ~/code/my-app -o dna.svg --theme light
    gitgene . -o dna.svg --max-files 24 --max-commits 5000
";

struct Config {
    repo: String,
    output: Option<String>,
    width: f64,
    max_commits: usize,
    max_files: usize,
    max_buckets: usize,
    title: Option<String>,
    theme: String,
    help: bool,
    version: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            repo: ".".to_string(),
            output: None,
            width: 1600.0,
            max_commits: 1500,
            max_files: 18,
            max_buckets: 300,
            title: None,
            theme: "dark".to_string(),
            help: false,
            version: false,
        }
    }
}

fn parse_num<T: std::str::FromStr>(raw: &str, flag: &str) -> Result<T, String> {
    raw.trim()
        .parse::<T>()
        .map_err(|_| format!("invalid value for {flag}: {raw}"))
}

fn parse_args(args: &[String]) -> Result<Config, String> {
    let mut cfg = Config::default();
    let mut i = 0;
    let mut saw_repo = false;
    let mut only_positional = false;

    while i < args.len() {
        let a = &args[i];
        if !only_positional && a == "--" {
            only_positional = true;
            i += 1;
            continue;
        }
        let (key, inline) = match a.split_once('=') {
            Some((k, v)) if k.starts_with('-') => (k, Some(v.to_string())),
            _ => (a.as_str(), None),
        };

        macro_rules! value {
            () => {{
                if let Some(v) = inline.clone() {
                    v
                } else {
                    i += 1;
                    if i >= args.len() {
                        return Err(format!("missing value for {key}"));
                    }
                    args[i].clone()
                }
            }};
        }

        match key {
            "-h" | "--help" => cfg.help = true,
            "-V" | "--version" => cfg.version = true,
            "-o" | "--output" => cfg.output = Some(value!()),
            "-w" | "--width" => cfg.width = parse_num(&value!(), "--width")?,
            "--max-commits" => cfg.max_commits = parse_num(&value!(), "--max-commits")?,
            "--max-files" => cfg.max_files = parse_num(&value!(), "--max-files")?,
            "--buckets" => cfg.max_buckets = parse_num(&value!(), "--buckets")?,
            "--title" => cfg.title = Some(value!()),
            "--theme" => cfg.theme = value!(),
            _ => {
                if !only_positional && a.starts_with('-') && a != "-" {
                    return Err(format!("unknown option: {a}"));
                }
                if saw_repo {
                    return Err(format!("unexpected argument: {a}"));
                }
                cfg.repo = a.clone();
                saw_repo = true;
            }
        }

        i += 1;
    }

    if !matches!(cfg.theme.as_str(), "dark" | "light") {
        return Err(format!(
            "unknown theme `{}` (expected dark or light)",
            cfg.theme
        ));
    }
    if !(cfg.width >= 480.0 && cfg.width <= 8000.0) {
        return Err("--width must be between 480 and 8000".to_string());
    }
    if cfg.max_commits == 0 {
        cfg.max_commits = 1;
    }
    if cfg.max_files == 0 {
        cfg.max_files = 1;
    }
    if cfg.max_buckets == 0 {
        cfg.max_buckets = 1;
    }
    // Generous ceilings so a typo cannot ask for a multi-gigabyte matrix.
    if cfg.max_commits > 1_000_000 {
        return Err("--max-commits must be at most 1000000".to_string());
    }
    if cfg.max_files > 1_000 {
        return Err("--max-files must be at most 1000".to_string());
    }
    if cfg.max_buckets > 10_000 {
        return Err("--max-buckets must be at most 10000".to_string());
    }

    Ok(cfg)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cfg = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("gitgene: {e}");
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    if cfg.help {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if cfg.version {
        println!("gitgene {VERSION}");
        return ExitCode::SUCCESS;
    }

    let commits = match git::load(&cfg.repo, cfg.max_commits) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("gitgene: {e}");
            return ExitCode::from(1);
        }
    };
    if commits.is_empty() {
        eprintln!(
            "gitgene: no commits found in `{}` — is this repository empty?",
            cfg.repo
        );
        return ExitCode::from(1);
    }

    let title = cfg
        .title
        .clone()
        .or_else(|| git::repo_name(&cfg.repo))
        .unwrap_or_else(|| "repository".to_string());

    let theme = if cfg.theme == "light" {
        theme::Theme::light()
    } else {
        theme::Theme::dark()
    };

    let svg = render::render(
        &commits,
        &title,
        &render::Options {
            width: cfg.width,
            max_files: cfg.max_files,
            max_buckets: cfg.max_buckets,
            theme,
            version: VERSION,
        },
    );

    match &cfg.output {
        Some(path) => {
            if let Err(e) = fs::write(path, svg) {
                eprintln!("gitgene: cannot write `{path}`: {e}");
                return ExitCode::from(1);
            }
            eprintln!("gitgene: wrote {path}");
        }
        None => {
            let stdout = io::stdout();
            let mut lock = stdout.lock();
            if let Err(e) = lock.write_all(svg.as_bytes()) {
                // `gitgene . | head` closing the pipe early is not a failure.
                if e.kind() != io::ErrorKind::BrokenPipe {
                    return ExitCode::from(1);
                }
            }
        }
    }

    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn double_dash_allows_dash_prefixed_path() {
        let cfg = parse_args(&args(&["--", "-weird-repo"])).unwrap();
        assert_eq!(cfg.repo, "-weird-repo");
    }

    #[test]
    fn absurd_limits_are_rejected() {
        assert!(parse_args(&args(&["--max-files", "100000"])).is_err());
        assert!(parse_args(&args(&["--max-buckets", "100000"])).is_err());
        assert!(parse_args(&args(&["--width", "100"])).is_err());
        assert!(parse_args(&args(&["--width", "480"])).is_ok());
    }
}
