//! Pure-SVG rendering: an animated-looking DNA helix on top, one "gene band" per file below.

use crate::git::Commit;
use crate::theme::{self, Theme};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::fmt::Write as _;

pub struct Options {
    pub width: f64,
    pub max_files: usize,
    pub max_buckets: usize,
    pub theme: Theme,
    pub version: &'static str,
}

const HEADER_H: f64 = 150.0;
const HELIX_H: f64 = 280.0;
const AXIS_H: f64 = 30.0;
const GAP: f64 = 10.0;
const ROW_H: f64 = 26.0;
const LEGEND_H: f64 = 68.0;
const FOOTER_H: f64 = 44.0;
const PAD_X: f64 = 64.0;

struct Bucket {
    changes: u64,
    best: u64,
    color: &'static str,
}

fn interp(vals: &[f64], u: f64) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    if vals.len() == 1 {
        return vals[0];
    }
    let p = u.clamp(0.0, 1.0) * (vals.len() - 1) as f64;
    let i = p.floor() as usize;
    let f = p - i as f64;
    let a = vals[i];
    let b = vals[(i + 1).min(vals.len() - 1)];
    a + (b - a) * f
}

fn smooth(v: &mut [f64]) {
    if v.len() < 3 {
        return;
    }
    let src = v.to_vec();
    for i in 0..v.len() {
        let a = src[i.saturating_sub(1)];
        let b = src[i];
        let c = src[(i + 1).min(src.len() - 1)];
        v[i] = (a + 2.0 * b + c) / 4.0;
    }
}

pub fn render(commits: &[Commit], title: &str, opts: &Options) -> String {
    let theme = &opts.theme;
    let n_commits = commits.len().max(1);
    let n = n_commits.min(opts.max_buckets.max(1)).max(1);

    // ── aggregate commits into timeline buckets ──────────────────────────────
    let mut buckets: Vec<Bucket> = (0..n)
        .map(|_| Bucket {
            changes: 0,
            best: 0,
            color: theme.accent,
        })
        .collect();

    // Rung colour = the file that received the most attention in the slice,
    // summed over the whole bucket (not just the single biggest edit).
    let mut bucket_files: Vec<HashMap<&str, u64>> = vec![HashMap::new(); n];
    for (i, c) in commits.iter().enumerate() {
        let bi = i * n / n_commits;
        buckets[bi].changes += c.churn();
        for f in &c.files {
            *bucket_files[bi].entry(f.path.as_str()).or_insert(0) += f.added + f.deleted;
        }
    }
    for (bi, files) in bucket_files.iter().enumerate() {
        // Highest churn wins; ties break by path so output is deterministic
        // regardless of hash-map iteration order.
        let best = files
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)));
        if let Some((path, &w)) = best {
            if w > 0 {
                buckets[bi].best = w;
                buckets[bi].color = theme::color_for(path);
            }
        }
    }

    // ── repo-wide stats + files ranked by churn ──────────────────────────────
    let mut totals: HashMap<&str, u64> = HashMap::new();
    let mut authors: HashSet<&str> = HashSet::new();
    let mut total_added = 0u64;
    let mut total_deleted = 0u64;

    for c in commits {
        authors.insert(c.author.as_str());
        for f in &c.files {
            *totals.entry(f.path.as_str()).or_insert(0) += f.added + f.deleted;
            total_added += f.added;
            total_deleted += f.deleted;
        }
    }

    let mut ranked: Vec<(&str, u64)> = totals.iter().map(|(k, v)| (*k, *v)).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let file_count = ranked.len();
    let top_files: Vec<&str> = ranked
        .iter()
        .take(opts.max_files.max(1))
        .map(|x| x.0)
        .collect();
    let nf = top_files.len();

    // legend entries (computed early: wrapping affects total height)
    let mut legend: Vec<(String, &'static str)> = Vec::new();
    for f in &top_files {
        let label = theme::legend_label(f);
        if !seen_contains(&legend, &label) {
            legend.push((label, theme::color_for(f)));
            if legend.len() >= 8 {
                break;
            }
        }
    }

    // per-file × per-bucket churn matrix
    let mut mat = vec![vec![0u64; n]; nf];
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (i, name) in top_files.iter().enumerate() {
        index.insert(*name, i);
    }
    for (i, c) in commits.iter().enumerate() {
        let bi = i * n / n_commits;
        for f in &c.files {
            if let Some(&fi) = index.get(f.path.as_str()) {
                mat[fi][bi] += f.added + f.deleted;
            }
        }
    }

    // ── geometry ─────────────────────────────────────────────────────────────
    let w = opts.width.clamp(480.0, 8000.0);
    let x0 = (w * 0.15).clamp(110.0, 240.0);
    let x1 = w - PAD_X;
    let band_top = HEADER_H + HELIX_H + AXIS_H + GAP;
    let legend_top = band_top + nf as f64 * ROW_H + 22.0;
    // simulate legend wrapping so the canvas grows instead of clipping
    let mut legend_rows = 1usize;
    {
        let mut lx = x0;
        for (label, _) in &legend {
            let item_w = 30.0 + label.chars().count() as f64 * 7.6;
            if lx > x0 && lx + item_w > x1 {
                legend_rows += 1;
                lx = x0;
            }
            lx += item_w;
        }
    }
    let legend_h = LEGEND_H + (legend_rows - 1) as f64 * 22.0;
    let height = legend_top + legend_h + FOOTER_H;

    let mut s = String::with_capacity(96 * 1024);

    let _ = writeln!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{height}" viewBox="0 0 {w} {height}" font-family="ui-monospace, SFMono-Regular, Menlo, Consolas, 'Liberation Mono', monospace">"##
    );
    let _ = writeln!(
        s,
        r##"<defs><radialGradient id="bg" cx="50%" cy="0%" r="110%"><stop offset="0%" stop-color="{}"/><stop offset="100%" stop-color="{}"/></radialGradient>"##,
        theme.bg2, theme.bg
    );
    let _ = writeln!(
        s,
        r##"<filter id="glow" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="5" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter>"##
    );
    let _ = writeln!(
        s,
        r##"<style>text{{fill:{fg};}} .brand{{font-size:12px;letter-spacing:.34em;fill:{muted};}} .title{{font-weight:700;}} .stat{{font-size:13px;fill:{muted};}} .fname{{font-size:12px;}}</style>"##,
        fg = theme.fg,
        muted = theme.muted
    );
    let _ = writeln!(s, "</defs>");
    let _ = writeln!(s, r##"<rect width="100%" height="100%" fill="url(#bg)"/>"##);

    let latest_hash: String = commits
        .last()
        .map(|c| c.hash.chars().take(7).collect())
        .unwrap_or_default();
    let latest_subject = commits.last().map(|c| c.subject.as_str()).unwrap_or("");
    let _ = writeln!(s, "<title>{}</title>", esc(title));
    let _ = writeln!(
        s,
        "<desc>{}</desc>",
        esc(&format!(
            "DNA-helix timeline of {title}: {} commits, {file_count} files. Latest commit {latest_hash}: {latest_subject}",
            commits.len()
        ))
    );

    // ── header ───────────────────────────────────────────────────────────────
    let first = commits.first().map(|c| c.time).unwrap_or(0);
    let last = commits.last().map(|c| c.time).unwrap_or(0);
    let days = ((last - first) / 86400).max(0);
    let span = if days >= 365 {
        format!("{:.1}y", days as f64 / 365.25)
    } else if days >= 30 {
        format!("{:.1}mo", days as f64 / 30.44)
    } else {
        format!("{}d", days.max(1))
    };

    let _ = writeln!(
        s,
        r##"<text x="{PAD_X}" y="54" class="brand">GITGENE</text>"##
    );

    let title_chars = title.chars().count().max(1) as f64;
    let avail = w - PAD_X * 2.0;
    let mut tsize = 34.0_f64;
    if title_chars * tsize * 0.62 > avail {
        tsize = (avail / (title_chars * 0.62)).max(18.0);
    }
    let _ = writeln!(
        s,
        r##"<text x="{PAD_X}" y="104" class="title" font-size="{tsize:.0}">{}</text>"##,
        esc(title)
    );

    let _ = writeln!(
        s,
        r##"<text x="{PAD_X}" y="134" class="stat">{} commits · {} authors · {} files · {}</text>"##,
        fmt_commas(commits.len() as u64),
        authors.len(),
        fmt_commas(file_count as u64),
        span
    );
    if w >= 900.0 {
        let _ = writeln!(
            s,
            r##"<text x="{x1}" y="134" class="stat" text-anchor="end">+{} / -{}</text>"##,
            fmt_commas(total_added),
            fmt_commas(total_deleted)
        );
    }

    // ── helix ────────────────────────────────────────────────────────────────
    let cy = HEADER_H + HELIX_H * 0.5;
    let turns = 6.0;
    let wave = 2.0 * PI * turns;
    let max_churn = buckets.iter().map(|b| b.changes).max().unwrap_or(1).max(1) as f64;

    let mut amps: Vec<f64> = buckets
        .iter()
        .map(|b| 18.0 + 68.0 * (b.changes as f64 / max_churn).sqrt())
        .collect();
    smooth(&mut amps);

    let d1 = helix_path(x0, x1, cy, wave, &amps, 1.0);
    let d2 = helix_path(x0, x1, cy, wave, &amps, -1.0);

    let _ = writeln!(s, r##"<g filter="url(#glow)">"##);
    let _ = writeln!(
        s,
        r##"<path d="{d1}" fill="none" stroke="{}" stroke-width="2.6" stroke-linecap="round" stroke-opacity="0.92"/>"##,
        theme.helix_a
    );
    let _ = writeln!(
        s,
        r##"<path d="{d2}" fill="none" stroke="{}" stroke-width="2.6" stroke-linecap="round" stroke-opacity="0.92"/>"##,
        theme.helix_b
    );
    let _ = writeln!(s, "</g>");

    for i in 0..n {
        let u = (i as f64 + 0.5) / n as f64;
        let x = x0 + (x1 - x0) * u;
        let a = amps[i];
        let sv = (wave * u).sin();
        let y1 = cy + a * sv;
        let y2 = cy - a * sv;
        let c = buckets[i].color;
        let strength = (buckets[i].changes as f64 / max_churn).sqrt();
        let sw = 1.0 + 2.2 * strength;
        let op = 0.30 + 0.55 * strength;

        let _ = writeln!(
            s,
            r##"<line x1="{x:.2}" y1="{y1:.2}" x2="{x:.2}" y2="{y2:.2}" stroke="{c}" stroke-width="{sw:.2}" stroke-opacity="{op:.2}" stroke-linecap="round"/>"##
        );
        let _ = writeln!(
            s,
            r##"<circle cx="{x:.2}" cy="{y1:.2}" r="2.4" fill="{c}" fill-opacity="0.9"/>"##
        );
        let _ = writeln!(
            s,
            r##"<circle cx="{x:.2}" cy="{y2:.2}" r="2.4" fill="{c}" fill-opacity="0.9"/>"##
        );
    }

    // time axis under the helix
    let axis_y = HEADER_H + HELIX_H + 26.0;
    for u in [0.0_f64, 0.25, 0.5, 0.75, 1.0] {
        let i = ((u * (n_commits - 1) as f64).round() as usize).min(n_commits - 1);
        let x = x0 + (x1 - x0) * u;
        let anchor = if u == 0.0 {
            "start"
        } else if u == 1.0 {
            "end"
        } else {
            "middle"
        };
        let _ = writeln!(
            s,
            r##"<text x="{x:.1}" y="{axis_y:.1}" class="stat" text-anchor="{anchor}">{}</text>"##,
            fmt_date(commits[i].time)
        );
    }

    // ── gene bands ───────────────────────────────────────────────────────────
    let bw = (x1 - x0) / n as f64;
    let bars_max = mat.iter().flatten().copied().max().unwrap_or(1).max(1) as f64;
    let lmax = (bars_max + 1.0).ln();

    for fi in 0..nf {
        let ry = band_top + fi as f64 * ROW_H;
        let mid = ry + ROW_H * 0.5;
        let path = top_files[fi];
        let color = theme::color_for(path);
        // Label budget follows the space actually left of the plot, so
        // narrow outputs truncate instead of clipping off-canvas.
        let label_max = (((x0 - 24.0) / 7.3).floor() as usize).clamp(6, 26);
        let label = truncate(path, label_max);

        let _ = writeln!(
            s,
            r##"<line x1="{x0:.1}" y1="{mid:.2}" x2="{x1:.1}" y2="{mid:.2}" stroke="{}" stroke-width="1" stroke-opacity="0.75"/>"##,
            theme.grid
        );
        let _ = writeln!(
            s,
            r##"<text x="{:.1}" y="{:.2}" class="fname" text-anchor="end">{}</text>"##,
            x0 - 14.0,
            mid + 4.0,
            esc(&label)
        );

        for (bi, &v) in mat[fi].iter().enumerate() {
            if v == 0 {
                continue;
            }
            let t = ((v as f64) + 1.0).ln() / lmax;
            let alpha = 0.22 + 0.78 * t;
            let bx = x0 + bi as f64 * bw;
            let _ = writeln!(
                s,
                r##"<rect x="{bx:.2}" y="{:.2}" width="{:.2}" height="11" rx="2.5" fill="{color}" fill-opacity="{alpha:.2}"/>"##,
                mid - 5.5,
                if bw > 2.2 { bw - 1.0 } else { bw.max(0.6) }
            );
        }
    }

    // ── legend ───────────────────────────────────────────────────────────────
    let mut ly = legend_top + 32.0;
    let mut lx = x0;
    for (label, color) in &legend {
        let item_w = 30.0 + label.chars().count() as f64 * 7.6;
        if lx > x0 && lx + item_w > x1 {
            lx = x0;
            ly += 22.0;
        }
        let _ = writeln!(
            s,
            r##"<rect x="{lx:.1}" y="{:.1}" width="10" height="10" rx="2.5" fill="{color}"/>"##,
            ly - 9.0
        );
        let _ = writeln!(
            s,
            r##"<text x="{:.1}" y="{ly:.1}" class="stat">{}</text>"##,
            lx + 16.0,
            esc(label)
        );
        lx += item_w;
    }

    // ── footer ───────────────────────────────────────────────────────────────
    if file_count > nf {
        let _ = writeln!(
            s,
            r##"<text x="{x0:.1}" y="{:.1}" class="stat">top {nf} of {file_count} files by churn</text>"##,
            height - 18.0
        );
    }
    let _ = writeln!(
        s,
        r##"<text x="{x1:.1}" y="{:.1}" class="stat" text-anchor="end">gitgene {}</text>"##,
        height - 18.0,
        opts.version
    );

    let _ = writeln!(s, "</svg>");
    s
}

fn seen_contains(legend: &[(String, &'static str)], label: &str) -> bool {
    legend.iter().any(|(l, _)| l == label)
}

fn helix_path(x0: f64, x1: f64, cy: f64, wave: f64, amps: &[f64], sign: f64) -> String {
    const SAMPLES: usize = 640;
    let mut d = String::with_capacity(16 * SAMPLES);
    for k in 0..=SAMPLES {
        let u = k as f64 / SAMPLES as f64;
        let x = x0 + (x1 - x0) * u;
        let a = interp(amps, u);
        let y = cy + sign * a * (wave * u).sin();
        if k == 0 {
            let _ = write!(d, "M{x:.2},{y:.2}");
        } else {
            let _ = write!(d, "L{x:.2},{y:.2}");
        }
    }
    d
}

pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters (and the two non-characters) are illegal in
            // XML 1.0; dropping them keeps the SVG parseable no matter what
            // ended up in a commit subject or file path.
            c if (c.is_control() && c != '\t') || c == '\u{fffe}' || c == '\u{ffff}' => {}
            _ => out.push(c),
        }
    }
    out
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn fmt_commas(n: u64) -> String {
    let digits = n.to_string();
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*c as char);
    }
    out
}

/// Days since Unix epoch → (year, month, day). Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn fmt_date(ts: i64) -> String {
    // 0 doubles as the "unparseable timestamp" sentinel; pre-1970 commits
    // (negative ts) still get a real date.
    if ts == 0 {
        return "—".to_string();
    }
    let days = ts.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_math() {
        assert_eq!(fmt_date(0), "—");
        assert_eq!(fmt_date(1_700_000_000), "2023-11-14");
        assert_eq!(fmt_date(946_684_800), "2000-01-01");
        assert_eq!(fmt_date(-86_400), "1969-12-31");
    }

    #[test]
    fn commas() {
        assert_eq!(fmt_commas(0), "0");
        assert_eq!(fmt_commas(999), "999");
        assert_eq!(fmt_commas(1000), "1,000");
        assert_eq!(fmt_commas(1234567), "1,234,567");
    }

    #[test]
    fn escaping() {
        assert_eq!(esc("a<b&c\"d"), "a&lt;b&amp;c&quot;d");
        // XML-illegal control characters are dropped, tab survives.
        assert_eq!(esc("a\u{2}b\u{b}c\td"), "abc\td");
    }

    #[test]
    fn renders_a_valid_svg() {
        use crate::git::{Commit, FileChange};
        let mut commits = Vec::new();
        for i in 0..6 {
            commits.push(Commit {
                hash: format!("abc{i}"),
                time: 1_700_000_000 + i * 86_400,
                author: "Test".into(),
                subject: "change".into(),
                files: vec![FileChange {
                    path: "src/main.rs".into(),
                    added: 3,
                    deleted: 1,
                }],
            });
        }
        let svg = render(
            &commits,
            "demo & friends",
            &Options {
                width: 1000.0,
                max_files: 8,
                max_buckets: 20,
                theme: Theme::dark(),
                version: "test",
            },
        );
        assert!(svg.starts_with("<svg"));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("src/main.rs"));
        assert!(svg.contains("demo &amp; friends"));
        assert!(!svg.contains("NaN"));
    }

    #[test]
    fn single_commit_does_not_panic() {
        use crate::git::Commit;
        let commits = vec![Commit {
            hash: "abc".into(),
            time: 1_700_000_000,
            author: "Solo".into(),
            subject: "hello".into(),
            files: vec![],
        }];
        let svg = render(
            &commits,
            "solo",
            &Options {
                width: 720.0,
                max_files: 4,
                max_buckets: 10,
                theme: Theme::light(),
                version: "test",
            },
        );
        assert!(svg.contains("</svg>"));
        assert!(!svg.contains("NaN"));
    }

    #[test]
    fn narrow_width_and_long_title_stay_on_canvas() {
        use crate::git::{Commit, FileChange};
        let commits = vec![Commit {
            hash: "abc".into(),
            time: 1_700_000_000,
            author: "Solo".into(),
            subject: "hello".into(),
            files: vec![FileChange {
                path: "a/very/deeply/nested/path/to/some/module.rs".into(),
                added: 5,
                deleted: 0,
            }],
        }];
        let svg = render(
            &commits,
            "an-extremely-long-repository-name-that-would-overflow",
            &Options {
                width: 480.0,
                max_files: 4,
                max_buckets: 10,
                theme: Theme::dark(),
                version: "test",
            },
        );
        // Requested width is honoured (not silently bumped), and the title
        // size comes from the attribute — CSS must not override it.
        assert!(svg.contains("width=\"480\""));
        assert!(!svg.contains(".title{font-size"));
        assert!(svg.contains("class=\"title\" font-size="));
    }

    #[test]
    fn rung_colour_uses_bucket_total_not_biggest_single_edit() {
        use crate::git::{Commit, FileChange};
        let mk = |path: &str, added: u64| Commit {
            hash: "abc".into(),
            time: 1_700_000_000,
            author: "Solo".into(),
            subject: "x".into(),
            files: vec![FileChange {
                path: path.into(),
                added,
                deleted: 0,
            }],
        };
        // a.rs: 10+10+10 = 30 across the bucket; b.md: one edit of 25.
        let commits = vec![
            mk("a.rs", 10),
            mk("a.rs", 10),
            mk("a.rs", 10),
            mk("b.md", 25),
        ];
        assert_ne!(theme::color_for("a.rs"), theme::color_for("b.md"));
        let svg = render(
            &commits,
            "demo",
            &Options {
                width: 1000.0,
                max_files: 4,
                max_buckets: 1,
                theme: Theme::dark(),
                version: "test",
            },
        );
        let rung = format!("stroke=\"{}\"", theme::color_for("a.rs"));
        assert!(svg.contains(&rung), "rung should take a.rs colour");
    }
}
