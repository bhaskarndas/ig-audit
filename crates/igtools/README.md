# ig-tools

A Rust port of the six Python tools in
[instagram-agent-skill](https://github.com/bhaskarndas/instagram-agent-skill)
(MIT; by Jake Schincariol, forked by Maverick Maltin). It's one binary with six
subcommands. The flags, output and exit codes match the original scripts.

| Subcommand | Was | Used by |
|---|---|---|
| `ig-tools hookscore` | `hookscore.py` | `/ig-reel`, `/ig-viral` |
| `ig-tools beats` | `beats.py` | `/ig-reel` |
| `ig-tools humanize` | `humanize.py` | `/ig-human` |
| `ig-tools detect` | `detect.py` | `/ig-human`, `/ig-reel` |
| `ig-tools caption` | `caption.py` | `/ig-caption` |
| `ig-tools swipe` | `swipe.py` | `/ig-viral` |

The hook formulas (`hooks.json`) and the slop lexicon (`slop.json`) are built
into the binary. To use an edited copy, pass `--hooks` or `--lexicon`.
`swipe` scores hooks directly, without importing code from another skill's
folder. The tools make no network calls and write files only where you point
`-o`/`--out`.

## Install

```bash
cargo install --path .
```

That puts `ig-tools` in `~/.cargo/bin`. After you have copied the skills into
`~/.claude/skills`, point them at the binary and remove the Python scripts:

```bash
sed -i '' -E -e 's#python3 "\$\{CLAUDE_SKILL_DIR\}/(hookscore|beats|humanize|detect|caption|swipe)\.py"#ig-tools \1#g' -e 's#`(hookscore|beats|humanize|detect|caption|swipe)\.py#`ig-tools \1#g' ~/.claude/skills/ig-*/SKILL.md
```

```bash
rm ~/.claude/skills/ig-*/*.py
```

The optional `yt-dlp` steps in `/ig-viral` still use Python. They call an
outside tool to fetch YouTube data and are not part of this port.

## Test

```bash
cargo test
```
