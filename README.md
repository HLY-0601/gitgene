<div align="center">

# gitgene

**Turn git history into a DNA helix.**

`gitgene . > dna.svg` — one command, one file, zero dependencies.

![license](https://img.shields.io/badge/license-MIT-blue.svg)
![rust](https://img.shields.io/badge/rust-1.74%2B-orange.svg)
![dependencies](https://img.shields.io/badge/dependencies-0-brightgreen.svg)

![gitgene demo](examples/demo.svg)

</div>

---

## What is this?

Point it at a repository and it draws the history as a double helix:

- **Each rung** of the helix is a slice of time. Its colour comes from the file that
  received the most attention in that slice.
- **The helix swells** where the churn is high — big refactors bulge out of the strand.
- **Under the helix**, each row is a file. Bright bars mean it was being edited then;
  gaps mean it sat untouched.
- **The output is a single self-contained SVG.** No JavaScript, no web fonts, no external
  URLs — it renders on GitHub, in a README, in a slide deck, in an email.

## Quick start

```bash
git clone https://github.com/<you>/gitgene
cd gitgene
cargo build --release

./target/release/gitgene . > dna.svg
```

There are no dependencies to download — `cargo build` compiles this crate and nothing else.

Or install it:

```bash
cargo install --path .
gitgene ~/code/my-app -o dna.svg
```

Use it on any repo:

```bash
gitgene ~/code/my-app -o my-app.svg
```

## Usage

```
gitgene [PATH] [OPTIONS]
```

| flag | what it does | default |
| --- | --- | --- |
| `<PATH>` | repository to visualise | `.` |
| `-o, --output <FILE>` | write the SVG to a file (otherwise stdout) | stdout |
| `-w, --width <PX>` | output width in pixels | `1600` |
| `--max-commits <N>` | how many recent commits to read | `1500` |
| `--max-files <N>` | files drawn in the gene-band panel | `18` |
| `--buckets <N>` | max timeline buckets (axis resolution) | `300` |
| `--title <TEXT>` | override the title (default: repository name) | repo name |
| `--theme <dark\|light>` | colour theme | `dark` |
| `-h, --help` | show help | |
| `-V, --version` | show version | |

Examples:

```bash
gitgene . > dna.svg
gitgene ~/code/my-app -o dna.svg --theme light
gitgene . -o dna.svg --width 2000 --max-files 24 --max-commits 5000
```

## How to read the picture

1. **Title + stats** (top left) — commit count, authors, files, time span.
   Top right: total lines added / deleted.
2. **The helix** — left to right is time. A rung is a bucket of commits.
   Rung colour = the file with the biggest change in that bucket. Rung thickness = churn.
   The two strands drift apart where the project was busy and pinch together where it was quiet.
3. **Time axis** — the dates under the helix mark 0%, 25%, 50%, 75% and 100% of the history.
4. **Gene bands** — one row per file, ranked by total lines changed.
   The bar gets brighter the more that file was churned in that slice of time.
5. **Legend** — colour assigned per file extension, so every `.rs` shares a hue.

Want it in your own README? Drop the SVG in your repo and write:

```markdown
![gitgene](dna.svg)
```

## Themes

```bash
gitgene . --theme dark  > dna.svg    # default
gitgene . --theme light > dna.svg
```

Both work on GitHub's light and dark README themes.

## Notes

- Requires `git` on your `PATH` (it shells out to `git log --numstat`).
- Reads the last 1500 commits by default — raise it with `--max-commits`.
- Handles repositories from 1 commit to tens of thousands.
- Binary files show up as zero-churn (git reports `-` for their numstat), which is fine —
  they still get a row if they show up in the top files.

## Roadmap

- [ ] animated HTML output
- [ ] `--json` export
- [ ] branch / merge overlays
- [ ] colour-by-author mode

If gitgene showed you something you hadn't noticed about your own repo, a star helps it
reach the next person.

## License

MIT — see [LICENSE](LICENSE).
