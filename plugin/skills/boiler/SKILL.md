---
name: boiler
description: "Use `boiler` (`boil` / `bl`) instead of writing python3/node/bash scripts for any scripting task, not just big data: file processing, repo audits, codemods and config migrations, HTML/JSON/CSV/TOML/YAML/XLSX/PDF handling, log analytics, stats and reports. `boiler_run` runs short Rust scripts with batteries-included helpers; `boiler_mem` answers data questions in SQL with no compile. Python (`boiler --py --with`) only for PyPI/ML packages."
---

# Boiler (`boiler` / `boil` / `bl`)

## Stay cheap

- Look at the data before writing code or SQL: `boiler_mem(action="inspect", path="file")` shows a file's fields, sample rows (long values cut) and per-column types, null/empty and distinct counts, and value counts or min/max (a directory: each data file; past 2 MB, the first rows), and `boiler_mem(action="load", path="file")` returns the table's SQL column names. Never guess column or field names. Then do the work in as few calls as possible: one `boiler_run` script, or one `boiler_mem` call with `queries` + `out`.
- Relative paths resolve from the session's working directory (the workspace root): `read("config/app.toml")?`, no absolute paths.
- Everything on this page is in scope; no `boiler_info` lookup needed. For anything else, `boiler_info(query="xlsx")` returns one-line signatures. It also takes a need in your own words (`query="contact sheet"`); a line `(no entry has: ...)` names the words that boiler does not know.
- `boiler` output is authoritative (gzip sizes, hashes, stats): no cross-checks with python, gzip or jq.
- Fix a failing script with `boiler_run(run_id="rN", patch=[{old, new}])` instead of resending it; every result, compile errors included, ends with its `run_id=rN`. Ids are stored per workspace (`.boiler_cache/runs/`, newest 200), so they still work after the MCP server restarts.

## Rust scripts (`boiler_run` / `boiler`)

Write statements: `?` and `.await` work, `println!` is the output, and helper `fn`s may be declared among them. `fn main` is optional: a whole program with its own `fn main` gets the same prelude in scope. Helpers shown with `?` return `Result`: keep the `?` (`read(p)?`, not `read(p)`). Helpers shown without it take none (`walk_repo(dir, &[".rs"])`). Paths may be `&str` or `PathBuf` (`read(&p)?` for a `glob_files` entry). Keep `release: false` (default) unless input is over 50 MB.

In scope without paths: `json!`, `Value`, `Regex`, `Result`, `anyhow!`, `bail!`, `ensure!`, `Context`, `Decimal`, `BTreeMap`, `BTreeSet`, `HashMap`, `HashSet`, `IndexMap`, `IndexSet`, `VecDeque`, `Path`, `PathBuf`, `fs`, `Serialize`, `Deserialize`, `Utc`, `DateTime`, `Url`, `Itertools`, rayon (`par_iter`, `par_lines`), `AHashMap`. Every bundled crate by path (`toml_edit::`, `csv::`, `chrono::`, `serde_json::`, `petgraph::`, `bstr::`).

```rust
// files and processes
read(p)? -> String | read_lines(p)? -> Vec<String> | read_bytes(p)? -> Vec<u8>
write(p, s)? / write_text(p, s)? | write_lines(p, &lines)? | write_json(p, &v)? (pretty) | append(p, s)?
edit_file(p, &[(old, new), ..])?   // literal text, each must match exactly once, all or nothing
replace_once(&mut s, old, new)?    // the same on a String; the error names the match count
files("src/**/*.ts")? -> Vec<PathBuf> (gitignore-aware) | walk_repo(".", &[".rs"]) -> Vec<PathBuf> (p.display() prints one)
around(p, r"pattern", 80, 200, 5)? -> Vec<(usize, String)>   // text next to a match, for minified files
show_lines(&[(p, 10, 40), (q, 1, 20)])? -> String   // numbered line ranges of several files
line_refs(&report, ".")? -> Vec<(String, Option<String>)>   // each path:line in a text with its code now, None if it is gone
check_quotes(&[(p, line, "text")]) -> Vec<String>   // each quote once and on its line (0 = any); empty = all right
walk_files(dir, &[".log"]) | par_read_files(&paths) -> Vec<(PathBuf, String)>
sh("...")? -> String | cmd("git", &["log", "-1"])? -> String | cmd_compact(...)? | args()
cmd_status("sh", &["-c", "grep x f"])? -> (exit_code, stdout, stderr)   // a failure is no error
sh_strict("a | tail -2")?   // pipefail
checks(&["cargo fmt --check", "npm test 2>&1"])?   // one line per command: ok/FAIL, exit code, last lines; Err if one failed
mutate("npm test 2>&1", &[("src/a.js", "a + b", "a - b")])?   // per edit: apply, run, restore; caught/MISSED; Err if a test missed one
with_temp_file(".mjs", &script, |p| sh(&format!("node {}", p.display())))?   // private file, always deleted
// structured data & web
json_file(p)? / json_str(s)? / summarize_json(&v) -> Value | jsonl_file(p)? -> Vec<Value>
json_stream_file(p)? -> Vec<Value>   // JSON values back to back (`glab api --paginate`), arrays flattened
json_diff(&a, &b) -> Vec<String>   // one line per path: `~ db.host: "a" -> "b"`, `+ new: 1`, `- gone: 2`
json_edit(p, |v| json_set(v, "hooks.Stop", json!([])))?   // in-place edit; keeps key order and indentation
yaml_to_json(&read(p)?)? -> Value | toml_file(p)? -> toml::Value (as_integer / as_float)
v.str_at("k") / i64_at / f64_at / bool_at / arr_at   (missing -> "" / 0 / false / [])
let mut doc: toml_edit::DocumentMut = read(p)?.parse()?;
toml_set(&mut doc, "server.port", 8081, None)?;   // keeps comments; new key after Some("sibling")
write(p, doc.to_string())?;
csv_records(&text) -> Vec<HashMap<String, String>> | csv_rows(&text) -> Vec<Vec<String>>   // finds the separator (, ; tab |)
#[derive(Deserialize)] struct Row { .. }   csv::Reader::from_path(p)?.deserialize()
xlsx_rows(p, "")? -> Vec<Vec<String>> | xlsx_write(p, "Sheet", &rows)? | xlsx_write_values(p, "Sheet", &[json!(["a", 1.5])])? | pdf_text(p)? | docx_text(p)? | pptx_text(p)? (slides + speaker notes) / pptx_slides(p)? / pptx_notes(p)?
fetch_md("https://...")? -> String | html_to_md(&html) -> String | html_tables(&html) -> Vec<Vec<Vec<String>>>
parse_log_line(&line) -> Value | scan_secrets(p)? | redact_secrets(&s) | redact_pii(&s)
http_bench(url, reqs, conc)? -> Value | port_open(host, port, ms)? | dns_lookup(host)?
// code structure & read-only git (comment/string-aware)
code_symbols(p)? | code_imports(p)? | read_symbol(p, name)? | code_outline(dir, &[])? | code_find_refs(dir, sym, &[])? | repo_overview(dir)?
git_status()? | git_diff_files(None)? | git_log(10, None)? | git_blame_lines(p)? | git_hot_files(30, 10)?
changed_lines(p, Some("main"))? -> Vec<(first, last)> | only_changed_lines(&lint_out, None)? -> Vec<String>   // `file:line` findings on changed lines
new_findings(p, Some("main"), "npx eslint --stdin --stdin-filename {file}")? -> Vec<String>   // findings the git version did not have
git_show("main", p)? -> String   // a file at a git version ("" = staged), also with read_only
stage_hunks(p, "regex")? -> (staged, left) | stage_text(p, &text)?   // `git add -p` without a terminal; the file on disk stays as it is
resolve_conflicts(p, |ours, theirs| format!("{ours}{theirs}"))? -> usize   // rewrites every conflict block
// text, stats, html, hashing
regex_cached(r"(\w+)=(\d+)")? -> Regex | grep(r"pat", p)? -> Vec<(usize, String)> | diff(a, b)
diff_dirs("dist-old", "dist")? -> (added, removed, changed)   // by file content, also files that git ignores
img_diff("a.png", "b.png", 8)? -> u64 changed pixels | img_tile(&["a.png", "b.png"], 2, "side.png")?   // screenshots, no ImageMagick
counter(iter) -> HashMap<T, usize> | top_n(map, 10) -> Vec<(K, usize)>
mean_std(&xs, 1) -> (mean, std)   // ddof 1 = pandas, 0 = np.std
percentile(&xs, 99.0) -> f64      // numpy linear; percentile_nearest for nearest rank
html_select(&html, "h1")? -> Vec<String> | html_select_attr(&html, "a[href]", "href")?
gzip_compress(bytes)? -> Vec<u8> | par_gzip_sizes(&paths)? -> Vec<(PathBuf, raw, gz, sha256)>
sha256_hex(bytes) -> String | dec("19.99")? -> Decimal | table(&["k", "n"], &rows)
lines.par_iter() | iter.unique() / .sorted() / .join(",") | format_table(&hdrs, &rows) -> String
```

## Edit, check and commit in one run

In an agent session the gain of `boiler_run` is fewer turns: one script does the edits, runs the checks and commits only when they pass. A pipe such as `npm test | tail -3` hides a failed test from `sh`; `checks` and `sh_strict` use `pipefail`.

```rust
edit_file("app/Shape.php", &[("array{id: int}", "array{id: int, name: string}")])?;
append("CHANGELOG.md", "- Shape has a name\n")?;
checks(&["vendor/bin/phpstan analyse --no-progress 2>&1", "vendor/bin/pest --compact 2>&1"])?;
println!("{}", sh("git commit -qam 'Shape has a name' && git log --oneline -1")?);
```

When the old or new text has quotes or backslashes, send it as `edits` next to `code`, so it needs no Rust escaping: `boiler_run(edits=[{path, old, new}], code="checks(&[...])?;")`. Each `old` must match once, or no file changes and `code` does not run. The `code` after the edits can be Rust, `lang="sh"` or `lang="python"`, so one call can change files, test them and commit: `boiler_run(edits=[...], lang="sh", code="npm test && git commit -am 'fix dates'")`. Two optional fields change how `old` matches:

- `count: 3`: `old` must match exactly 3 times, and all 3 are replaced.
- `regex: true`: `old` is a Rust regex and `new` can use its groups. Write `${1}` before a letter or digit, and `$$` for a plain `$`; an unknown group such as `$this` is an error.

```json
{"path": "a.md", "regex": true, "old": "(?m)^.*short unique text.*$", "new": "the whole new line"}
{"path": "a.md", "regex": true, "old": "(?s)<!-- start -->.*?<!-- end -->", "new": "the new block"}
{"path": "a.js", "regex": true, "count": 5, "old": "old\\((\\w+)\\)", "new": "renamed(${1}, true)"}
```

For long text or text with many quotes, `edit_blocks` takes the same edits as one raw string, with no JSON escapes. In a shell, `boiler edit <<'EOF'` reads the same format:

```
src/app.js
<<<<<<< SEARCH
const a = `x ${y}`;
=======
const a = `z ${y}`;
>>>>>>> REPLACE
<<<<<<< SEARCH regex count=2
old\((\w+)\)
=======
renamed($1)
>>>>>>> REPLACE
```

A block without a path line uses the file of the block before it. An empty new part removes whole lines. To delete from one marker to another, use a regex that starts and ends with them; `\n` at the end also takes the line break:

```
src/app.js
<<<<<<< SEARCH regex
(?s)    // old block start.*?// old block end\n
=======
>>>>>>> REPLACE
```

With `dry_run: true`, a call shows what its edits would change and gives a `run_id`. Send that `run_id` without `dry_run` to write the same edits and run the `code`.

When some edits do not match, no file changes and boiler keeps the edits and the `code`. Send the `run_id` of the error with only the edits it names, corrected and in the same order. When the result says that the edits are written and only the code failed, repeat with `run_id` and without the edits.

Merge conflicts need no regex: `resolve_conflicts(p, |ours, theirs| ...)?` calls the closure for each conflict block and writes the text it returns. Keep both sides with `format!("{ours}{theirs}")`, or decide by the text of each side.

If the text itself has a line of seven `=`, write all three markers of that block longer, with the same length.

`sh`, `sh_strict`, `checks` and `mutate` (one run of the command per edit, plus one) wait as long as the run's `timeout_secs` (default 30): raise it for a slow command. A subagent does not use boiler unless its brief says so; paste this line into the brief: "Use the boiler MCP tools (`boiler_run`, `boiler_mem`) for scripts, file edits and data questions, not python3, node or jq." Several agents can use boiler at the same time. Only `boiler_mem` calls and scripts with `mem_` helpers wait for each other, because they share one memory.

## SQL with no compile (`boiler_mem` / `boiler mem sql`)

- `boiler_mem(action="sql", path="logs/app.jsonl", sql="SELECT ...")`. A single `path` load names the table after the file stem (`app`); pass `table` to choose. Several files: `load=[{path, table}]`.
- Loaders: `.jsonl`, `.csv`, `.tsv`, `.json`, `.yaml`/`.yml`, `.toml`, `.xlsx@Sheet` or `@*` (all sheets plus `_sheet`; multiple concrete sheets from one workbook auto-derive separate table names), `.pdf`, `.docx`, `.pptx`, `.html`/`.htm`, `.md`, `.sqlite`/`.db` (read-only attach), and loaded filenames/sheet names work directly in `FROM`/`JOIN`, plus:
  - `file.json@key.path` (also `.yaml`/`.toml`) -> one row per item below the path; arrays on the way are flattened and a row inherits the scalar fields of its parents (`eslint.json@messages` gives `filePath, ruleId, line, ...`). A file with several JSON values back to back loads as one table, and JSON inside a JSON string (the raw output of some tools) is unwrapped.
  - `git:log [git log args]` -> `(hash, date, author, email, subject, merge, files, insertions, deletions)`, table `git_log` | `git:files [args]` -> `(hash, date, author, path, insertions, deletions)`, table `git_files` | `git:blame [version] [-- paths]` -> `(path, line_no, hash, date, author, line)`, table `git_blame` | `git:diff [args]` -> `(path, status, old_line, new_line, kind, line)`, table `git_diff` | `git:show <version>:<file> ...` -> `(rev, path, line_no, line)`, table `git_show`, to read a file of another branch with line numbers.
  - `fs:<dir|glob>` -> `(path, name, ext, raw_bytes, gzip_bytes, sha256, img_width, img_height)`
  - `text:<dir|glob>` -> `(path, name, ext, bytes, lines, content)`, one row per file
  - `lines:<dir|glob>` -> `(path, line_no, line)`, one row per line, to search many files: `path="lines:src/**/*.ts", table="src"`, `SELECT path, line_no, line FROM src WHERE line REGEXP 'TODO'`
  - `symbols:<dir|glob>` -> `(path, kind, name, parent, line, end_line, lines, visibility, signature)` | `imports:<dir|glob>` -> `(path, target, raw)` | `deps:<dir|file>` -> `(manifest, ecosystem, name, version, section, dev)`: a folder gives the manifests, a lock file named directly gives the installed versions (`composer.lock`, `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml`, `Cargo.lock`, `poetry.lock`, `uv.lock`); load two lock files and join on `name` to see what an update changed | `schema:<dir|glob>` (SQL DDL, Prisma, Laravel) -> `(table_name, column_name, col_type, nullable, primary_key, indexed, fk_table, fk_col, source_file, line)`
  - `pdf:<file|glob>` -> `(path, name, pages, bytes, content)` | `pptx:` -> `(path, name, slides, bytes, content, notes)` | `docx:` -> `(path, name, bytes, content)` | `logs:` -> parsed JSON/logfmt/Monolog/Nginx/Syslog with folded `stack` and `fingerprint` | `env:` -> `(path, name, key, value, masked)`: secret values are masked (length only; `env:raw:<file|glob>` loads the real values)
  - `filter_regex` pre-filters lines in parallel; `index=["col"]` adds indexes.
  - CSV: the separator is found (`,` `;` tab `|`). Read `note` in `loaded` (on stderr in the CLI and in scripts): it says when rows have more values than the header (the rest is in the column `_extra`, and values can stand in the wrong columns), and when numbers such as `1.234,56` stay text, with the SQL that sums them.
  - In a shell (`lang="sh"`), `-` reads a pipe as the table `stdin`: `gh api repos/o/r/pulls | boiler mem sql - "SELECT title FROM stdin"` (JSON, JSONL, CSV or TSV; `--load t=-` for another name).
- Functions: `percentile(x, p)`, `percentile_nearest`, `median`, `stddev`, `stddev_pop`, `x REGEXP 'pat'`, `sha256(x)`, `html_select(html, css)`, `html_select_all`, `html_attr(html, css, attr)`, `html_attr_all` (JSON arrays: iterate with `json_each`), `html_count(html, css)`.
- `sql` may hold several statements: they run in order and the call returns the rows of the last statement that returns rows, or `affected=<n>` when none does (`CREATE TEMP TABLE t AS ...; SELECT * FROM t` returns the SELECT).
- FTS5 and ATTACH work (bundled SQLite). FTS5: `CREATE VIRTUAL TABLE ft USING fts5(name, content); INSERT INTO ft SELECT name, content FROM docs; SELECT name, snippet(ft,1,'[',']','...',8) FROM ft WHERE ft MATCH 'term' ORDER BY rank`. ATTACH: `ATTACH DATABASE 'ext.db' AS ext` then `JOIN ext.price`; the attachment lasts for the session (MCP, and CLI `boiler mem [--session <name>] sql` calls, which store its absolute path and re-attach); a relative path resolves from the working dir of the ATTACH call; `DETACH ext` forgets it; `'file:ext.db?mode=ro'` attaches read-only.
- Reports: `queries={"by_svc": "SELECT ...", "slow": "SELECT ..."}` + `out="report.json"` writes one JSON object keyed by query, in the order the queries were given (row columns in `SELECT` order, `json_object` keys as written); 1-column results become arrays, a 1-row 1-column JSON object/array (e.g. `json_group_object`) is emitted parsed, and so is any 1-row 1-column JSON value when the SQL calls a JSON function (`SELECT json(round(AVG(x), 1))` gives `671.6`, not `[671.6]`). A failing query does not stop the others: without `out` the rest return and its error (with the tables and columns) is under `errors`; with `out` nothing is written and the call returns the errors. `out` also takes `.jsonl`, `.csv`, or `.svg` (+ `title`) for a 2-column bar chart. The reply gives the file's `bytes` and a `preview` of it (whole up to 1500 bytes, else the first 1000; none for `.svg`).
- Inline rows cap at 200 for `sql` and for each inline query (`max_rows=0` = all); a capped result says `truncated` and `total_rows`. A report written with `out` is never capped. Errors carry the SQLite reason, the columns of the tables in the query, and the names of the other tables. Tables persist for the session.

## Shell only (no MCP)

```bash
boiler run - <<'EOF'
let evs = jsonl_file("logs/app.jsonl")?;
println!("{}", evs.len());
EOF
boiler run -e 'println!("{}", read_lines("README.md")?.len())'
boiler mem sql --load logs/app.jsonl --out out.csv "SELECT level, COUNT(*) AS n FROM app GROUP BY level"
boiler scripts/audit.rs a b   # re-runnable saved script (same snippet rules); args() == ["a", "b"]
boiler exec -- cargo test      # compact noisy CLI output when rtk is not installed (if rtk is active, run plain shell cmds); sees through uv run, python -m, npx, env, git -C
```

## More

- Safety modes: pass `read_only: true`, `dry_run: true`, or `no_net: true` on `boiler_run` (or `--read-only` / `--dry-run` / `--no-net` on `boiler run`). Rust only (refused with Python and shell). OS-sandboxed on macOS and Linux, including child processes; source and helper checks on Windows. A run is refused if the sandbox cannot be applied; `BOILER_RAILS=static` falls back to checks only.
- Saved plates & starter bundles (`plate` primary, `tool` alias): `boiler_plate(action="search", query=...)`; `boiler_run(save_as="name")` saves one; `boiler plate install <bundle>` installs `starter`, `repo`, `ops`, `data`, `security`, or `web`. A workspace's own plates become `boiler_user_*` tools, and its project upstreams and packs are used, only after a person runs `boiler trust` there; `boiler_plate(action="run")` works either way.
- Named memory sessions: `boiler mem --session <name> ...` isolates SQLite/KV state across workflows (`boiler mem sessions` lists them).
- Python only for PyPI/ML: `boiler_run(lang="python", py_packages=["numpy"])` or `boiler --py --with numpy`.
- Shell script with quotes or `#`: `boiler_run(lang="sh", code=...)` takes the text as it is, with no Rust string around it. It runs in `bash` with `pipefail`; `args` are `$1`, `$2`. Color codes are removed from the output, and a last `grep` without a match or a `diff` with a difference is no error. To leave a process running, redirect its output (`cmd >/dev/null 2>&1 &`), or the run waits for it until the time limit and stops it.
- Full list (74 crates, 202 helpers), packs, and `mcp_call`: [references/helpers.md](references/helpers.md).
