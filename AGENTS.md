# Working on Prism Transfer

The product and build specification is `docs/SPECIFICATION.md`. Decisions made while building are in `docs/DECISIONS.md`. This text is the same in `AGENTS.md` and `CLAUDE.md`.

## Rules

- **Keep building.** Do not stop to ask the owner to test or to choose between reasonable options. Pick the simpler option, record it in `docs/DECISIONS.md` with the reason, and go on. Stop only when a step could break the owner's computer, delete work, spend money, or publish something.
- **Commits** are authored by `jasonswrench-beep <324576087+jasonswrench-beep@users.noreply.github.com>`. Check `git config user.name` and `git config user.email` before committing.
- **No AI attribution.** No `Co-Authored-By` lines and no "Generated with" lines in commits, tags, pull requests or release notes.
- **No product comparisons.** Repository text never calls Prism Transfer an alternative to, or compares it with, a commercial product. Naming a format or the program that makes it is fine where a person needs it to pick a file ("SPSS data, .sav").
- **No real data.** Real study data and participant files are never committed, bundled or shared. Every fixture is synthetic.
- **Licences.** Dependencies are permissive only (MIT, BSD, Apache 2.0, ISC, Zlib, Unicode). The five MPL-2.0 crates the Tauri window needs (cssparser, cssparser-macros, dtoa-short, selectors, option-ext) are accepted unchanged. No GPL, LGPL or AGPL code ships. List everything in `THIRD-PARTY.md`.
- **Independent work.** Build from published format descriptions, this file and the owner's own repositories. Do not read, translate or copy the source of copyleft programs, and do not decompile any program.
- **Writing.** Plain words and no em dashes in the interface, help or documentation.
- **The owner does not use a terminal.** Anything he must run is a `.bat` file he can double-click. Instructions for him are numbered steps saying where to click and what to type.
- Commit and tag before building an installer, so the tag points at the exact source.

## Scripts at the repository root

| Script | What it does |
|
