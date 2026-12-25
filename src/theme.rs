//! Colour palettes. Everything is a `&'static str` so it can be copied around cheaply.

pub struct Theme {
    pub bg: &'static str,
    pub bg2: &'static str,
    pub fg: &'static str,
    pub muted: &'static str,
    pub grid: &'static str,
    pub accent: &'static str,
    pub helix_a: &'static str,
    pub helix_b: &'static str,
}

impl Theme {
    pub const fn dark() -> Self {
        Theme {
            bg: "#080b11",
            bg2: "#111d2b",
            fg: "#e6edf3",
            muted: "#8b949e",
            grid: "#1c2634",
            accent: "#39c5cf",
            helix_a: "#39c5cf",
            helix_b: "#bc8cff",
        }
    }

    pub const fn light() -> Self {
        Theme {
            bg: "#f6f8fc",
            bg2: "#ffffff",
            fg: "#121a24",
            muted: "#5d6b7d",
            grid: "#dbe4ef",
            accent: "#0e7490",
            helix_a: "#0ea5b7",
            helix_b: "#7c3aed",
        }
    }
}

/// A stable, pretty palette. Twelve distinguishable hues.
pub const PALETTE: [&str; 12] = [
    "#58a6ff", // blue
    "#3fb950", // green
    "#f0883e", // orange
    "#bc8cff", // purple
    "#39c5cf", // cyan
    "#db61a2", // pink
    "#e3b341", // yellow
    "#56d364", // light green
    "#ff7b72", // red
    "#a5d6ff", // light blue
    "#d2a8ff", // light purple
    "#f778ba", // magenta
];

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// Colour a path by its legend label: every `.rs` shares a hue, every `.md`
/// shares one, and extension-less files (`Makefile`, `.gitignore`) each get
/// their own instead of all collapsing onto one "(no ext)" colour — so the
/// legend never shows two names in the same colour meaning different things.
/// Deterministic across runs and machines.
pub fn color_for(path: &str) -> &'static str {
    let label = legend_label(path);
    let h = fnv1a(label.as_bytes());
    PALETTE[(h % PALETTE.len() as u64) as usize]
}

/// A short human label for the legend: the extension, or the file name for extension-less files.
pub fn legend_label(path: &str) -> String {
    match std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
    {
        Some(e) => format!(".{}", e.to_ascii_lowercase()),
        None => std::path::Path::new(path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "other".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_extension_same_colour() {
        assert_eq!(color_for("src/main.rs"), color_for("lib/util.RS"));
        assert_eq!(legend_label("src/main.rs"), ".rs");
    }

    #[test]
    fn extensionless_files_are_distinguished() {
        assert_eq!(legend_label("Makefile"), "Makefile");
        assert_eq!(legend_label(".gitignore"), ".gitignore");
        // Colour is keyed by the label the legend shows.
        assert_eq!(color_for("a/Makefile"), color_for("b/Makefile"));
    }
}
