# Boiler Prelude Reference (74 Crates, 187 Helpers), Crate Packs & Local Code Mode

`use boiler_prelude::*;` is injected automatically in every `boiler_run` / `boiler run` snippet (`?` and `.await` work without boilerplate). Helpers shown with `?` return `Result`: keep the `?` when calling them. Path arguments take `&str`, `String` or `PathBuf`.

## Bundled Crates (74)

`ahash`, `aho-corasick`, `anyhow`, `base64`, `blake3`, `brotli`, `bstr`, `bytes`, `calamine`, `chrono`, `chrono-tz`, `crc32fast`, `cron`, `csv`, `dotenvy`, `encoding_rs`, `fancy-regex`, `flate2`, `futures-util`, `globset`, `hex`, `hmac`, `humantime`, `ignore`, `image`, `indexmap`, `ipnet`, `itertools`, `json-patch`, `json5`, `jsonschema`, `lopdf`, `md-5` (`md5::`), `memchr`, `memmap2`, `minijinja`, `pathdiff`, `pem`, `percent-encoding`, `petgraph`, `pulldown-cmark`, `qrcode`, `quick-xml`, `rand`, `rayon`, `regex`, `reqwest`, `roxmltree`, `rusqlite`, `rust_decimal`, `rust_xlsxwriter`, `scraper`, `semver`, `serde`, `serde_json`, `serde_json_path`, `serde_urlencoded`, `serde_yaml` (`serde_yaml_ng`), `sha2`, `shell-words`, `similar`, `strsim`, `tar`, `tokio`, `toml`, `toml_edit`, `unicode-normalization`, `unicode-segmentation`, `url`, `uuid`, `walkdir`, `x509-cert`, `zip`, `zstd`.

Every bundled crate is also nameable directly by path (`regex::Regex::new(..)`, `url::Url::parse(..)`, `sha2::Sha256`).

## File, Repo, Memory & Stats Helpers

- `read(path)?` → `String` | `read_lines(path)?` → `Vec<String>` | `read_text_auto(path)?` (BOM + Win-1252) | `decode_bytes(bytes, label)?` | `read_bytes(path)?` → `Vec<u8>` | `read_stdin()?` → `String` | `mmap_file(path)?` → `Mmap`
- `write(path, bytes)?` | `write_text(path, text)?` | `write_lines(path, &lines)?` | `write_json(path, &val)?` | `append(path, data)?` (creates the file and its parent directories)
- `edit_file(path, &[(from, to), ..])?` (literal text, each pair must match exactly once, nothing is written unless all apply; the error names the pair and its match count) | `replace_once(&mut text, from, to)?` (the same on a `String`) | `resolve_conflicts(path, |ours, theirs| -> String)?` → `usize` (rewrites every git conflict block) | `with_temp_file(suffix, content, |path| ..)?` (private file, mode 0600, deleted when the closure returns, fails or panics)
- `files("src/**/*.rs")?` → `Vec<PathBuf>` (`.gitignore`-aware glob) | `glob_files("src/**/*.rs")?` → `Vec<PathBuf>` | `walk_files(dir, &[".php", ".ts"])` → `Vec<PathBuf>` | `walk_repo(dir, &[".rs"])` → `Vec<PathBuf>` (`.gitignore`-aware; `&[]` for all extensions)
- `code_symbols(path)?` / `code_imports(path)?` / `code_outline(dir, &[".rs"])?` / `code_find_refs(dir, "sym", &[])?` (comment/string-aware)
- `git_status()?` / `git_diff_files(None)?` / `git_log(10, None)?` / `git_blame_lines(path)?` / `git_hot_files(30, 10)?` (read-only) | `new_findings(path, base, "eslint --stdin --stdin-filename {file}")?` → linter findings the git version did not have (the command reads the file on stdin) | `changed_lines(path, base)?` → `Vec<(usize, usize)>` (1-based line ranges added or changed against `base`, default `HEAD`) | `only_changed_lines(findings, base)?` → `Vec<String>` (keeps `file:line...` lines of a linter listing that point at changed lines)
- `sh_strict("cmd | tail -2")?` → `String` (`sh` with `pipefail`; the error has the exit status and the last 20 output lines) | `checks(&["cmd a", "cmd b"])?` (runs all with `pipefail`, prints `ok`/`FAIL`, exit code, time and the last output lines per command, and is an error when one failed) | `mutate("test cmd", &[(path, from, to), ..])?` (does a test notice a change? applies each edit alone, runs the command, restores the file, prints `caught` or `MISSED`, and is an error when an edit was missed; the command must pass before any edit; files are restored also after a panic or a timeout)
- `cmd("git", &["status"])?` → `String` | `cmd_status(prog, args)?` → `(i32, String, String)` (exit code, stdout, stderr; a failure is no error; for a shell command `cmd_status("sh", &["-c", cmd])?`) | `cmd_compact(prog, args)?` → `String` | `sh("cmd")?` → `String` (like `cmd`, the error has the exit status and the last 20 output lines) | `sh_lines("cmd")?` → `Vec<String>` | `shell_quote(s)` → `String` | `rel_path(path, base)` → `PathBuf`
- `grep(r"pattern", path)?` → `Vec<(usize, String)>` | `regex_cached(r"pat")?` → `Regex` | `fancy_regex_cached(r"(\w+)=\1(?=;)")?` → `fancy_regex::Regex` | `par_read_files(&paths)` → `Vec<(PathBuf, String)>` | `par_count_regex_matches(&paths, pat)?` → `usize` | `multi_match_counts(text, &["ERR", "WARN"])?` → `HashMap<String, usize>` (`aho-corasick`) | `memchr::memmem::find` | `strip_accents(s)` | `graphemes(s)` | `diff(old, new)` / `diff_text(old, new)` → `String` | `table(&hdrs, &rows)`
- `args()` → `Vec<String>` | `env_var("KEY")` → `Option<String>` | `dotenv_file(".env")?` → `HashMap<String, String>` | `counter(iter)` → `HashMap<T, usize>` | `top_n(counts_map, 10)` → `Vec<(K, usize)>` (`0` = all)
- `mean_std(&xs, ddof)` → `(mean, std)` (`ddof` 0 = population / `np.std`, 1 = sample / pandas) | `percentile(&xs, 99.0)` → `f64` (linear) | `percentile_nearest(&xs, 95.0)` → `f64`
- `mem_set(key, &val)?` / `mem_get(key)?` / `mem_bytes_set(key, &bytes)?` / `mem_bytes_get(key)?` → `Vec<u8>` / `mem_mmap` / `mem_keys` / `mem_rm` / `mem_clear` (all return `Result`: add `?`) | `store(key, &val)?` / `load(key)?` → `Value` (JSON kept across runs in `.boiler_cache/state/<key>.json`)
- `mem_sql_load_csv(table, path)?` / `mem_sql_load_jsonl` / `mem_sql_load_xlsx` / `mem_sql_load_file` (`pptx:` gives `path, name, slides, bytes, content, notes`, `logs:`, `pdf:`, `docx:`, `fs:`, `text:`, `env:`, `git:log` / `git:files` with optional `git log` arguments, and `file.json@key.path` for nested rows) / `mem_sql_query(sql)?` / `mem_sql_exec` (all return `Result`: add `?`) | `mem_sql` also runs FTS5 (`CREATE VIRTUAL TABLE ft USING fts5(...)`, `ft MATCH 'q' ORDER BY rank`, `snippet()`, `bm25()`) and `ATTACH DATABASE 'x.db' AS ext` (kept for the session: MCP and the daemon keep their connection, a disk session stores the alias and absolute path and re-attaches on each call, `DETACH` forgets it; a relative path resolves from the working dir of the ATTACH call; `file:x.db?mode=ro` stays read-only); `mem_sql_query` takes one statement and `mem_sql_exec` a batch (returns rows changed), while `boiler mem sql` / `boiler_mem` take a batch and return the rows of its last statement that returns rows, else `affected=<n>`
- `svg_bar_chart(title, &[(&str, f64)])` → `String` | `svg_line_chart(title, &[(&str, &[(f64, f64)])])` → `String` | `py_run(code, pkgs)?` → `String` | `py_json(code, pkgs, &val)?` → `Value`

## JSON, JSON5, TOML, YAML, Templates, CSV, HTML, XML & SQLite

- `json_stream_file(path)?` / `json_stream_str(s)?` → `Vec<Value>` (one or more JSON values back to back, top-level arrays flattened) | `json_set(&mut val, "a.b.0", x)?` (dotted path, creates missing objects) | `json_edit(path, |v| ..)?` (read, change, write back pretty; keeps key order, indentation and final newline, new keys go last)
- `jsonl_file(path)?` → `Vec<Value>` (parallel parse, skips blank lines, errors name the bad line) | `json_file(path)?` / `json_str(s)?` / `summarize_json(&val)` / `json_path(&val, "$.a[*]")?` / `json_patch_diff(&l, &r)` / `json_patch_apply(&doc, &patch)?` / `json_schema_validate(&schema, &val)?` / `json5_file(path)?` / `json5_str(s)?` → `Value` | `yaml_file(path)?` / `yaml_str(s)?` / `yaml_to_json(s)?` | `parse_log_line(line)` → `Value`
- `ValExt`: `v.str_at("k")`, `v.i64_at("k")`, `v.f64_at("k")`, `v.bool_at("k")`, `v.arr_at("k")`, `v.has_str_in("arr", |s| s.starts_with("auth:"))`
- `toml_file(path)?` / `toml_str(s)?` | `toml_set(&mut doc, "server.timeout_secs", 30, Some("port"))?` on `toml_edit::DocumentMut` (keeps inline `#` comments)
- `toml::Value` uses `as_integer()` / `as_float()` (not `as_i64()` / `as_f64()`).
- Typed rows: `#[derive(Serialize, Deserialize)] struct Row { .. }` works directly (`serde_json::from_str::<Row>`, `csv::Reader::deserialize`).
- `render_template(tpl, &ctx)?` (`minijinja` Jinja2) | `dec("19.99")?` (`rust_decimal::Decimal`)
- `csv_rows(text)` → `Vec<Vec<String>>` | `csv_records(text)` → `Vec<HashMap<String, String>>`
- `html_select(html, "css")?` → `Vec<String>` | `html_select_attr(html, "a", "href")?` → `Vec<String>` | `html_to_md(html)` → `String` | `html_tables(html)` → `Vec<Vec<Vec<String>>>` | `xml_texts(xml, "tag")?` → `Vec<String>` (`roxmltree`) | `quick_xml`
- `sqlite_open(path)?` / `sqlite_memory()?` → bundled `rusqlite::Connection`

## HTTP, Office, PDF, Images, Archives, Parallelism & Crypto

- `http_get(url).await?` / `http_get_json(url).await?` / `http_post_json(url, &val).await?` (or `http_get_sync(url)?` / `http_get_json_sync(url)?` / `fetch_md(url)?`) | `url_encode(s)` / `url_decode(s)?` | `http_bench(url, reqs, conc)?` / `port_open(host, port, ms)?` / `dns_lookup(host)?`
- `xlsx_sheets(path)?` → `Vec<String>` | `xlsx_rows(path, sheet)?` → `Vec<Vec<String>>` | `xlsx_write(path, sheet, &rows)?` | `docx_text(path)?` → `String` | `pptx_slides(path)?` → `Vec<String>` (slide text, presentation order) / `pptx_notes(path)?` → `Vec<String>` (speaker notes per slide, `""` if none) / `pptx_text(path)?` (both, `--- Slide N ---` and `--- Slide N notes ---` blocks) | `pdf_pages(path)?` → `usize` | `pdf_text(path)?` → `String`
- `img_info(path)?` → `(u32, u32, String)` (`w, h, fmt`) | `img_resize(src, dst, w, h)?` | `img_convert(src, dst)?` | `md_to_html(md)` → `String` | `fuzzy_score(a, b)` → `f64`
- `qr_svg(data)?` / `qr_text(data)?` | `cron_next(expr, n)?` | `parse_tz("Europe/Berlin")?` | `ip_in_cidr(ip, cidr)?` | `humantime` | `jwt_decode(tok)?` | `x509_inspect_pem(pem)?` | `format_table(&hdrs, &rows)` / `print_table(&hdrs, &rows)`
- `local_llm(prompt)?` / `local_llm_with(url, model, system, prompt)?` (uses `BOILER_LOCAL_LLM_URL` / `BOILER_LOCAL_LLM_MODEL`)
- `zip_list(path)?`, `zip_read_entry(path, name)?` | `tar` | `gzip_compress(bytes)?` → `Vec<u8>` | `gzip_decompress(bytes)?` | `brotli_compress(bytes)?` / `brotli_decompress(bytes)?` | `par_gzip_sizes(&paths)?` → `Vec<(PathBuf, usize, usize, String)>` (`path, raw, gz, sha256`; RFC 1952 `zlib-rs` level 6) | `zstd_compress(bytes)?` / `zstd_decompress(bytes)?`
- `lines.par_iter()` / `text.par_lines()` (`rayon`) | `run_async(fut)?` (Tokio runtime; used automatically when a snippet has `.await`) | `Itertools` (`.unique()`, `.chunks()`, `.join()`) | `AHashMap` / `AHashSet` / `IndexMap` / `IndexSet` | `petgraph` | `bstr` | `futures_util` | `serde_urlencoded` | `pem`
- `sha256_hex(bytes)` | `blake3_hex(bytes)` | `md5_hex(bytes)` | `crc32_u32(bytes)` | `hmac_sha256_hex(secret, data)?` | `hex_encode(bytes)` / `hex_decode(s)?` | `fnv1a_hex(str)` | `scan_secrets(path)?` / `redact_secrets(s)` / `redact_pii(s)`
- `b64_encode(bytes)` / `b64_decode(str)?` | `uuid_v4()` / `uuid_v7()` | `clip(s, max)` (first `max` characters, then `...`) | `rand_range(lo, hi)` | `rand_f64()` | `semver` | `globset`

## Extensible Crate Packs (`boiler pack`)

- **Pure helper packs / local crates (directly via MCP or CLI):** Call `boiler_pack(action="extend", name="my_helpers", helpers_code="pub fn ...")`: `extend` adds helpers to a pack or replaces those with the same name (`add` replaces the whole pack), and creates the pack if needed. Helper code has the same names in scope as a script (`Result`, `bail!`, `json!`, `Value`, `read`, `Serialize`, all bundled crates by path), so a helper `fn` from a script works as it is: add `pub`. Do not list a crate in `crates` that the prelude bundles: the pack would get its own copy, whose types do not match the prelude's.
- **Activate in scripts:** Pass `packs: ["my_helpers"]` to `boiler_run` (`--pack my_helpers` on CLI) or add `// boiler:pack my_helpers` at the top of the snippet.
- **Follow the note:** when a result ends with `[boiler note: ...]` about a repeated helper, put that `fn` in a pack, or use the pack the note names. With `extend` you send only the new helper.
- **External crates.io guardrail:** Adding crates.io deps via MCP requires `BOILER_ALLOW_MCP_PACK_ADD=1` or user CLI approval (`boiler pack add <name> --crates "crate=ver"`). Export/install prebuilt `.tar.gz` wheels via `boiler pack export|install`.

## Local Code Mode (`boiler_upstream` + `mcp_call`)

1. Call `boiler_upstream(action="search", query="...")` (or `inspect`) to fetch only the exact upstream tool schemas needed.
2. Invoke them inside `boiler_run`: `mcp_servers()?`, `mcp_tools(server, Some("query"))?`, `mcp_call(server, tool, &json!({...}))?`, `mcp_call_text(server, tool, &json!({...}))?`.
3. Promote repeatable multi-MCP workflows via `save_as` / `boiler plate save`.
