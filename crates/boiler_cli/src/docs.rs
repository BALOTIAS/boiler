use std::collections::{HashMap, HashSet};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const BUNDLED_CRATES: &[&str] = &[
    "ahash",
    "aho-corasick",
    "anyhow",
    "base64",
    "blake3",
    "brotli",
    "bstr",
    "bytes",
    "calamine",
    "chrono",
    "chrono-tz",
    "crc32fast",
    "cron",
    "csv",
    "dotenvy",
    "encoding_rs",
    "fancy-regex",
    "flate2",
    "futures-util",
    "globset",
    "hex",
    "hmac",
    "humantime",
    "ignore",
    "image",
    "indexmap",
    "ipnet",
    "itertools",
    "json-patch",
    "json5",
    "jsonschema",
    "lopdf",
    "md-5",
    "memchr",
    "memmap2",
    "minijinja",
    "pathdiff",
    "pem",
    "percent-encoding",
    "petgraph",
    "pulldown-cmark",
    "qrcode",
    "quick-xml",
    "rand",
    "rayon",
    "regex",
    "reqwest",
    "roxmltree",
    "rusqlite",
    "rust_decimal",
    "rust_xlsxwriter",
    "scraper",
    "semver",
    "serde",
    "serde_json",
    "serde_json_path",
    "serde_urlencoded",
    "serde_yaml",
    "sha2",
    "shell-words",
    "similar",
    "strsim",
    "tar",
    "tokio",
    "toml",
    "toml_edit",
    "unicode-normalization",
    "unicode-segmentation",
    "url",
    "uuid",
    "walkdir",
    "x509-cert",
    "zip",
    "zstd",
];

pub const BUNDLED_HELPERS: &[&str] = &[
    "read",
    "read_bytes",
    "read_stdin",
    "args",
    "env_var",
    "write",
    "write_lines",
    "json_file",
    "json_str",
    "toml_file",
    "toml_str",
    "toml_set",
    "jsonl_file",
    "yaml_file",
    "yaml_str",
    "yaml_to_json",
    "dotenv_file",
    "sh",
    "sh_lines",
    "grep",
    "around",
    "show_lines",
    "line_refs",
    "check_quotes",
    "diff_text",
    "json_diff",
    "diff_dirs",
    "csv_rows",
    "csv_records",
    "http_get",
    "http_get_json",
    "http_post_json",
    "http_get_sync",
    "http_get_json_sync",
    "html_select",
    "html_select_attr",
    "sqlite_open",
    "sqlite_memory",
    "mmap_file",
    "zip_list",
    "zip_read_entry",
    "sha256_hex",
    "blake3_hex",
    "hmac_sha256_hex",
    "hex_encode",
    "hex_decode",
    "b64_encode",
    "b64_decode",
    "gzip_compress",
    "gzip_decompress",
    "zstd_compress",
    "zstd_decompress",
    "uuid_v4",
    "fnv1a_hex",
    "rand_range",
    "rand_f64",
    "xlsx_sheets",
    "xlsx_rows",
    "xlsx_write",
    "xlsx_write_values",
    "docx_text",
    "img_info",
    "img_resize",
    "img_convert",
    "img_diff",
    "img_tile",
    "pdf_pages",
    "pdf_text",
    "md_to_html",
    "fuzzy_score",
    "qr_svg",
    "qr_text",
    "cron_next",
    "jwt_decode",
    "format_table",
    "print_table",
    "json5_file",
    "json5_str",
    "rel_path",
    "shell_quote",
    "local_llm",
    "local_llm_with",
    "local_llm_opts",
    "read_text_auto",
    "decode_bytes",
    "multi_match_counts",
    "ip_in_cidr",
    "render_template",
    "dec",
    "xml_texts",
    "parse_tz",
    "mcp_servers",
    "mcp_tools",
    "mcp_call",
    "mcp_call_text",
    "cmd",
    "cmd_status",
    "cmd_compact",
    "sh_strict",
    "checks",
    "mutate",
    "replace_once",
    "edit_file",
    "append",
    "with_temp_file",
    "changed_lines",
    "only_changed_lines",
    "git_show",
    "stage_hunks",
    "stage_text",
    "resolve_conflicts",
    "json_stream_str",
    "json_stream_file",
    "json_set",
    "json_edit",
    "glob_files",
    "read_lines",
    "write_json",
    "counter",
    "mean_std",
    "percentile",
    "percentile_nearest",
    "regex_cached",
    "par_read_files",
    "par_count_regex_matches",
    "par_gzip_sizes",
    "svg_bar_chart",
    "svg_line_chart",
    "mem_set",
    "mem_get",
    "mem_bytes_set",
    "mem_bytes_get",
    "mem_mmap",
    "mem_keys",
    "mem_rm",
    "mem_clear",
    "mem_sql_exec",
    "mem_sql_query",
    "mem_sql_load_csv",
    "mem_sql_load_jsonl",
    "mem_sql_load_xlsx",
    "mem_sql_load_file",
    "py_run",
    "py_json",
    "top_n",
    "walk_files",
    "walk_repo",
    "store",
    "load",
    "run_async",
    "ValExt",
    "Itertools",
    "AHashMap",
    "AHashSet",
    "write_text",
    "files",
    "table",
    "diff",
    "html_to_md",
    "fetch_md",
    "summarize_json",
    "git_status",
    "git_diff_files",
    "git_log",
    "git_blame_lines",
    "git_hot_files",
    "code_symbols",
    "code_imports",
    "read_symbol",
    "repo_overview",
    "code_outline",
    "code_find_refs",
    "pptx_slides",
    "pptx_text",
    "pptx_notes",
    "html_tables",
    "parse_log_line",
    "scan_secrets",
    "redact_secrets",
    "redact_pii",
    "http_bench",
    "port_open",
    "dns_lookup",
    "uuid_v7",
    "md5_hex",
    "crc32_u32",
    "url_encode",
    "url_decode",
    "fancy_regex_cached",
    "json_path",
    "json_patch_diff",
    "json_patch_apply",
    "json_schema_validate",
    "brotli_compress",
    "brotli_decompress",
    "strip_accents",
    "graphemes",
    "x509_inspect_pem",
    "IndexMap",
    "IndexSet",
    "clip",
    "new_findings",
];

pub struct DocEntry {
    pub category: &'static str,
    pub name: &'static str,
    pub signature: &'static str,
    pub summary: &'static str,
    pub example: &'static str,
}

pub const DOC_ENTRIES: &[DocEntry] = &[
    // File, Repo & Mmap
    DocEntry {
        category: "File, Repo & Mmap",
        name: "read",
        signature: "read(path) -> Result<String>",
        summary: "Read a UTF-8 file completely into a String. Paths: &str, String or PathBuf.",
        example: r#"let txt = read("README.md")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "read_bytes",
        signature: "read_bytes(path) -> Result<Vec<u8>>",
        summary: "Read raw bytes from a file.",
        example: r#"let raw = read_bytes("archive.bin")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "read_stdin",
        signature: "read_stdin() -> Result<String>",
        summary: "Read all of stdin as a UTF-8 String.",
        example: r#"let input = read_stdin()?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "write",
        signature: "write(path, data) -> Result<()>",
        summary: "Write bytes or string to a file, creating parent directories.",
        example: r#"write("out/report.txt", "done\n")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "write_lines",
        signature: "write_lines(path, &[String]) -> Result<()>",
        summary: "Write lines to a file using a buffered writer.",
        example: r#"write_lines("out/lines.txt", &lines)?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "walk_files",
        signature: "walk_files(dir, exts: &[&str]) -> Vec<PathBuf>",
        summary: "List the files of a directory and its subfolders, filtered by suffix. Prints one line to stderr when it cannot read a folder.",
        example: r#"let logs = walk_files("storage/logs", &[".log"]);"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "walk_repo",
        signature: "walk_repo(dir, exts: &[&str]) -> Vec<PathBuf>",
        summary: "Walk a repository respecting .gitignore and hidden rules. Returns paths, not text: p.display() prints one, p.to_string_lossy() is its text.",
        example: r#"let rs = walk_repo(".", &[".rs"]);"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "mmap_file",
        signature: "mmap_file(path) -> Result<memmap2::Mmap>",
        summary: "Memory-map a file read-only for zero-copy scanning.",
        example: r#"let mmap = mmap_file("large.jsonl")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "grep",
        signature: "grep(pattern, path) -> Result<Vec<(usize, String)>>",
        summary: "Search a file line-by-line by regex, returning (1-based line, text).",
        example: r#"let hits = grep(r"ERROR:", "app.log")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "around",
        signature: "around(path, pattern, before, after, max) -> Result<Vec<(usize, String)>>",
        summary: "The text next to each match of a regex, for files with very long lines such as minified JS or JSON on one line, where grep returns the whole file. before and after count characters; max limits the entries (0 is all). Returns (byte offset, text).",
        example: r#"for (at, text) in around("dist/app.min.js", r"showLoading", 80, 200, 5)? { println!("{at}: {text}"); }"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "show_lines",
        signature: "show_lines(&[(path, from, to)]) -> Result<String>",
        summary: "Numbered line ranges of several files as one text, to read many places in one call. Lines count from 1; a range may end after the last line.",
        example: r#"println!("{}", show_lines(&[("src/a.rs", 10, 40), ("src/b.rs", 1, 20)])?);"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "line_refs",
        signature: "line_refs(text, root) -> Result<Vec<(String, Option<String>)>>",
        summary: "Check the line numbers in a report, review or documentation: every path:line, path:from-to and path#Lline in a text with the current code of these lines, or None when the file or a line does not exist. Relative paths start at root. File names without an extension are not found.",
        example: r#"for (at, code) in line_refs(&read("REVIEW.md")?, ".")? { println!("{at}  {}", code.as_deref().unwrap_or("NOT FOUND")); }"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "check_quotes",
        signature: "check_quotes(&[(path, line, quote)]) -> Vec<String>",
        summary: "Check that each quote occurs exactly once in its file and starts on the given line (0 when the line is not known). Returns one sentence per wrong quote with the right line numbers; an empty list means that all are right.",
        example: r#"let wrong = check_quotes(&[("src/a.rs", 12, "let x = 1;")]); if !wrong.is_empty() { bail!("{}", wrong.join("\n")); }"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "sh",
        signature: "sh(cmd: &str or String) -> Result<String>",
        summary: "Run a shell command via `sh -c` and return trimmed stdout. A pipe hides the failure of its first command: use sh_strict or checks for that. It can wait as long as the run's timeout_secs (default 30), so raise timeout_secs for a slow command. The error has the exit status and the last 20 output lines. For the output and the exit code of a command that can fail, use cmd_status(\"sh\", &[\"-c\", cmd]).",
        example: r#"let branch = sh("git branch --show-current")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "sh_lines",
        signature: "sh_lines(cmd) -> Result<Vec<String>>",
        summary: "Run a shell command via `sh -c` and return stdout lines.",
        example: r#"let changed = sh_lines("git diff --name-only")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "args",
        signature: "args() -> Vec<String>",
        summary: "The command line arguments of the script, without the name of the script.",
        example: r#"let a = args();"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "env_var",
        signature: "env_var(key) -> Option<String>",
        summary: "Read an optional environment variable.",
        example: r#"let token = env_var("API_TOKEN");"#,
    },
    // Structured Data (JSON, TOML, YAML, CSV, XML, .env)
    DocEntry {
        category: "Structured Data",
        name: "json_file",
        signature: "json_file(path) -> Result<serde_json::Value>",
        summary: "Parse a JSON file into serde_json::Value.",
        example: r#"let cfg = json_file("package.json")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_str",
        signature: "json_str(s) -> Result<serde_json::Value>",
        summary: "Parse a JSON string into serde_json::Value.",
        example: r##"let v = json_str(r#"{"ok":true}"#)?;"##,
    },
    DocEntry {
        category: "Structured Data",
        name: "ValExt",
        signature: "v.str_at / i64_at / f64_at / bool_at / arr_at / as_str_or / has_str_in",
        summary: "Zero-boilerplate accessors on serde_json::Value.",
        example: r#"if v.has_str_in("tags", |s| s.starts_with("auth:")) { println!("{}", v.str_at("name")); }"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "toml_file",
        signature: "toml_file(path) -> Result<toml::Value>",
        summary: "Parse a TOML file into toml::Value.",
        example: r#"let cargo = toml_file("Cargo.toml")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "toml_str",
        signature: "toml_str(s) -> Result<toml::Value>",
        summary: "Parse a TOML string into toml::Value.",
        example: r#"let t = toml_str("port = 8080")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "toml_set",
        signature: "toml_set(&mut toml_edit::DocumentMut, path, value, after: Option<&str>) -> Result<()>",
        summary: "Comment-preserving TOML edit. path is dotted (\"server.port\", \"key\" for root). An existing value keeps its inline # comment and spacing; a new key goes right after sibling `after` (if present) or at the end of the table. Errors on a missing table or a table target.",
        example: r#"let mut doc: toml_edit::DocumentMut = read(&f)?.parse()?; toml_set(&mut doc, "database.pool_size", 32, None)?; toml_set(&mut doc, "server.timeout_secs", 30, Some("port"))?; write(&f, doc.to_string())?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "jsonl_file",
        signature: "jsonl_file(path) -> Result<Vec<Value>>",
        summary: "Load a JSON Lines file, parsing lines in parallel. Blank lines are skipped; the first bad line fails with `path:LINE: invalid JSON line` (1-based).",
        example: r#"let rows = jsonl_file("logs/api.jsonl")?; let slow = rows.iter().filter(|r| r.f64_at("ms") > 500.0).count();"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "yaml_file",
        signature: "yaml_file(path) -> Result<serde_yaml::Value>",
        summary: "Parse a YAML file into serde_yaml::Value.",
        example: r#"let y = yaml_file(".github/workflows/ci.yml")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "yaml_str",
        signature: "yaml_str(s) -> Result<serde_yaml::Value>",
        summary: "Parse a YAML string into serde_yaml::Value.",
        example: r#"let y = yaml_str("env: prod\n")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "yaml_to_json",
        signature: "yaml_to_json(s) -> Result<serde_json::Value>",
        summary: "Parse YAML directly into serde_json::Value so ValExt helpers work.",
        example: r#"let v = yaml_to_json(&read("config.yml")?)?; println!("{}", v.str_at("service"));"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "dotenv_file",
        signature: "dotenv_file(path) -> Result<HashMap<String, String>>",
        summary: "Parse a .env file into a HashMap without mutating process env.",
        example: r#"let env = dotenv_file(".env")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "csv_rows",
        signature: "csv_rows(text) -> Vec<Vec<String>>",
        summary: "Parse CSV text into rows of fields. The separator is a comma, or `;`, a tab or `|` when the rows show it. One line alone is always split at the comma.",
        example: r#"let rows = csv_rows(&read("data.csv")?);"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "csv_records",
        signature: "csv_records(text) -> Vec<HashMap<String, String>>",
        summary: "Parse CSV text keyed by the first header row, with the separator that csv_rows finds. When a row has more values than the header, the rest is in the key `_extra`, and a line on stderr says so.",
        example: r#"let recs = csv_records("name,role\nada,admin\n");"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "csv",
        signature: "csv::{Reader, Writer} (crate)",
        summary: "Streaming high-throughput CSV/TSV reader and writer crate.",
        example: r#"let mut rdr = csv::Reader::from_path("huge.csv")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "quick_xml",
        signature: "quick_xml::Reader (crate)",
        summary: "Fast streaming XML parser.",
        example: r#"let mut xr = quick_xml::Reader::from_str("<root/>");"#,
    },
    // HTTP & HTML
    DocEntry {
        category: "HTTP & HTML",
        name: "http_get",
        signature: "async fn http_get(url) -> Result<String>",
        summary: "Async HTTP GET returning UTF-8 body (checks error status).",
        example: r#"let body = http_get("https://example.com").await?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "http_get_json",
        signature: "async fn http_get_json(url) -> Result<Value>",
        summary: "Async HTTP GET parsing JSON response into serde_json::Value.",
        example: r#"let v = http_get_json("https://api.github.com").await?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "http_post_json",
        signature: "async fn http_post_json(url, &Value) -> Result<Value>",
        summary: "Send an async HTTP POST with a JSON body and return the JSON response.",
        example: r#"let res = http_post_json(url, &json!({"ok": true})).await?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "http_get_sync",
        signature: "http_get_sync(url) -> Result<String>",
        summary: "Blocking HTTP GET returning UTF-8 response body.",
        example: r#"let body = http_get_sync("https://example.com")?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "http_get_json_sync",
        signature: "http_get_json_sync(url) -> Result<Value>",
        summary: "Blocking HTTP GET parsing JSON response.",
        example: r#"let v = http_get_json_sync("https://api.github.com")?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "html_select",
        signature: "html_select(html, css) -> Result<Vec<String>>",
        summary: "Extract trimmed inner text of elements matching a CSS selector.",
        example: r#"let titles = html_select(&html, "h1, h2")?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "html_select_attr",
        signature: "html_select_attr(html, css, attr) -> Result<Vec<String>>",
        summary: "Extract an attribute value from elements matching a CSS selector.",
        example: r#"let links = html_select_attr(&html, "a[href]", "href")?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "reqwest",
        signature: "reqwest::{Client, blocking::Client} (crate)",
        summary: "Full pure-Rust TLS HTTP client with headers, cookies, and gzip.",
        example: r#"let client = reqwest::Client::builder().build()?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "scraper",
        signature: "scraper::{Html, Selector} (crate)",
        summary: "HTML5 DOM parser and CSS selector engine.",
        example: r#"let doc = scraper::Html::parse_document(&html);"#,
    },
    // SQLite
    DocEntry {
        category: "SQLite",
        name: "sqlite_open",
        signature: "sqlite_open(path) -> Result<rusqlite::Connection>",
        summary: "Open or create an on-disk SQLite database with built-in stats (`percentile`, `percentile_nearest`, `median`, `stddev`, `stddev_pop`), `REGEXP`, `sha256`, and HTML extractors (`html_select`, `html_select_all`, `html_attr`, `html_attr_all`, `html_count`).",
        example: r#"let conn = sqlite_open("app.db")?;"#,
    },
    DocEntry {
        category: "SQLite",
        name: "sqlite_memory",
        signature: "sqlite_memory() -> Result<rusqlite::Connection>",
        summary: "Open a fresh in-memory SQLite database with built-in stats (`percentile`, `percentile_nearest`, `median`, `stddev`, `stddev_pop`), `REGEXP`, `sha256`, and HTML extractors (`html_select`, `html_select_all`, `html_attr`, `html_attr_all`, `html_count`).",
        example: r#"let conn = sqlite_memory()?; conn.execute("CREATE TABLE t (x INT)", [])?;"#,
    },
    DocEntry {
        category: "SQLite",
        name: "rusqlite",
        signature: "rusqlite::{Connection, params} (crate)",
        summary: "Ergonomic SQLite API with bundled libsqlite3.",
        example: r#"let n: i64 = conn.query_row("SELECT count(*) FROM t", [], |r| r.get(0))?;"#,
    },
    // Archives & Compression
    DocEntry {
        category: "Archives & Compression",
        name: "zip_list",
        signature: "zip_list(path) -> Result<Vec<String>>",
        summary: "List all entry names inside a ZIP archive.",
        example: r#"let files = zip_list("bundle.zip")?;"#,
    },
    DocEntry {
        category: "Archives & Compression",
        name: "zip_read_entry",
        signature: "zip_read_entry(path, entry_name) -> Result<Vec<u8>>",
        summary: "Read raw bytes of a named entry from a ZIP archive.",
        example: r#"let bytes = zip_read_entry("bundle.zip", "manifest.json")?;"#,
    },
    DocEntry {
        category: "Archives & Compression",
        name: "tar",
        signature: "tar::{Archive, Builder} (crate)",
        summary: "Read and write POSIX .tar archives (combine with flate2 for .tar.gz).",
        example: r#"let mut ar = tar::Archive::new(fs::File::open("dist.tar")?);"#,
    },
    DocEntry {
        category: "Archives & Compression",
        name: "gzip_compress",
        signature: "gzip_compress(data) -> Result<Vec<u8>>",
        summary: "Gzip-compress bytes in memory: flate2 on the zlib-rs backend, level 6, 10-byte header with no file name (like gzip -n). zlib-rs follows zlib-ng's strategies, so byte counts differ slightly from the gzip CLI / C zlib at the same level (e.g. 141,001 vs 141,745 on a 250 KB JS bundle). Other levels: flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(9)) (still zlib-rs). For sizes that must match `gzip -6`, run the CLI as in the example.",
        example: r#"let gz = gzip_compress(b"hello")?; let cli_len: usize = sh(&format!("gzip -6 -n -c {} | wc -c", shell_quote("app.js")))?.trim().parse()?;"#,
    },
    DocEntry {
        category: "Archives & Compression",
        name: "gzip_decompress",
        signature: "gzip_decompress(data) -> Result<Vec<u8>>",
        summary: "Decompress gzip bytes in memory.",
        example: r#"let raw = gzip_decompress(&gz)?;"#,
    },
    DocEntry {
        category: "Archives & Compression",
        name: "zstd_compress",
        signature: "zstd_compress(data) -> Result<Vec<u8>>",
        summary: "Compress bytes with Zstandard (level 3).",
        example: r#"let compressed = zstd_compress(b"payload")?;"#,
    },
    DocEntry {
        category: "Archives & Compression",
        name: "zstd_decompress",
        signature: "zstd_decompress(data) -> Result<Vec<u8>>",
        summary: "Decompress Zstandard bytes.",
        example: r#"let raw = zstd_decompress(&compressed)?;"#,
    },
    // Crypto, Diff & Utilities
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "sha256_hex",
        signature: "sha256_hex(data) -> String",
        summary: "Compute lowercase hex SHA-256 digest.",
        example: r#"println!("{}", sha256_hex("abc"));"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "blake3_hex",
        signature: "blake3_hex(data) -> String",
        summary: "Compute lowercase hex BLAKE3 digest.",
        example: r#"println!("{}", blake3_hex(b"boiler"));"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "hmac_sha256_hex",
        signature: "hmac_sha256_hex(secret, data) -> Result<String>",
        summary: "Compute lowercase hex HMAC-SHA256 webhook/API signature.",
        example: r#"let sig = hmac_sha256_hex(b"secret", payload.as_bytes())?;"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "hex_encode",
        signature: "hex_encode(data) -> String",
        summary: "Lowercase hex-encode bytes.",
        example: r#"let h = hex_encode([0xde, 0xad]);"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "hex_decode",
        signature: "hex_decode(s) -> Result<Vec<u8>>",
        summary: "Decode a hex string into bytes.",
        example: r#"let raw = hex_decode("deadbeef")?;"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "b64_encode",
        signature: "b64_encode(data) -> String",
        summary: "Standard Base64 encode bytes.",
        example: r#"let s = b64_encode(b"boiler");"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "b64_decode",
        signature: "b64_decode(s) -> Result<Vec<u8>>",
        summary: "Standard Base64 decode string.",
        example: r#"let raw = b64_decode("cnVzdGpldA==")?;"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "fnv1a_hex",
        signature: "fnv1a_hex(s) -> String",
        summary: "Fast deterministic 64-bit FNV-1a hash as 16 hex chars.",
        example: r#"let id = fnv1a_hex("user@example.com");"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "uuid_v4",
        signature: "uuid_v4() -> String",
        summary: "Generate a random UUID v4 string.",
        example: r#"let id = uuid_v4();"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "rand_range",
        signature: "rand_range(low: i64, high: i64) -> i64",
        summary: "Generate a random integer in [low, high).",
        example: r#"let port = rand_range(8000, 9000);"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "rand_f64",
        signature: "rand_f64() -> f64",
        summary: "Generate a uniform random f64 in [0.0, 1.0).",
        example: r#"if rand_f64() < 0.1 { println!("sampled"); }"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "diff_text",
        signature: "diff_text(old, new) -> String",
        summary: "Produce a unified line diff between two strings, such as the texts of two files.",
        example: r#"print!("{}", diff_text("a\nold\n", "a\nnew\n"));"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "json_diff",
        signature: "json_diff(&a, &b) -> Vec<String>",
        summary: "List what differs between two JSON values, one line per path: `~ db.host: \"a\" -> \"b\"` (changed), `+ new: 1` (only in b), `- gone: 2` (only in a). Lists compare by position, and a long value is cut.",
        example: r#"for line in json_diff(&json_file("old.json")?, &json_file("new.json")?) { println!("{line}"); }"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "diff_dirs",
        signature: "diff_dirs(a, b) -> Result<(Vec<String>, Vec<String>, Vec<String>)>",
        summary: "Compare two folders by file content: (added, removed, changed) as sorted relative paths. Reads every file, also hidden ones and those that git ignores, such as build output.",
        example: r#"let (added, removed, changed) = diff_dirs("dist-old", "dist")?;"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "semver",
        signature: "semver::{Version, VersionReq} (crate)",
        summary: "Parse and compare semantic versions and requirements.",
        example: r#"let ok = semver::VersionReq::parse(">=1.0")?.matches(&semver::Version::parse("1.2.3")?);"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "globset",
        signature: "globset::Glob (crate)",
        summary: "Fast compiled glob matcher for file paths.",
        example: r#"let m = globset::Glob::new("**/*.ts")?.compile_matcher();"#,
    },
    // Parallelism, Collections & State
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "rayon",
        signature: ".par_iter() / .par_lines() (prelude)",
        summary: "Work-stealing data parallelism across all CPU cores.",
        example: r#"let count = text.par_lines().filter(|l| l.contains("ERR")).count();"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "Itertools",
        signature: ".unique() / .chunks() / .join() / .sorted() (trait)",
        summary: "Ergonomic iterator combinators from itertools.",
        example: r#"let s = ["a", "b", "a"].into_iter().unique().join(",");"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "AHashMap",
        signature: "AHashMap<K, V> (type)",
        summary: "Fast DoS-resistant hash map backed by ahash.",
        example: r#"let mut m = AHashMap::new(); m.insert("k", 1);"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "AHashSet",
        signature: "AHashSet<T> (type)",
        summary: "Fast hash set backed by ahash.",
        example: r#"let mut s = AHashSet::new(); s.insert("item");"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "top_n",
        signature: "top_n(map: HashMap<K, usize>, n) -> Vec<(K, usize)>",
        summary: "Sort frequency map descending by count then key, taking top n.",
        example: r#"for (k, n) in top_n(counts, 10) { println!("{n}\t{k}"); }"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "store",
        signature: "store(key, &Value) -> Result<()>",
        summary: "Persist JSON into .boiler_cache/state/<key>.json across runs.",
        example: r#"store("routes", &json!({"count": 42}))?;"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "load",
        signature: "load(key) -> Result<Value>",
        summary: "Load persisted JSON from .boiler_cache/state/<key>.json.",
        example: r#"let routes = load("routes")?;"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "run_async",
        signature: "run_async(async { ... }) (auto on .await)",
        summary: "Multi-threaded Tokio runtime wrapper (automatic when .await is used).",
        example: r#"tokio::time::sleep(Duration::from_millis(5)).await;"#,
    },
    // Office, PDF & Docs
    DocEntry {
        category: "Office, PDF & Docs",
        name: "xlsx_sheets",
        signature: "xlsx_sheets(path) -> Result<Vec<String>>",
        summary: "List worksheet names in an Excel/ODS file via calamine.",
        example: r#"let sheets = xlsx_sheets("sales.xlsx")?;"#,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "xlsx_rows",
        signature: "xlsx_rows(path, sheet) -> Result<Vec<Vec<String>>>",
        summary: "Read all rows from an Excel/ODS sheet (pass \"\" for first sheet).",
        example: r#"let rows = xlsx_rows("sales.xlsx", "")?;"#,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "xlsx_write",
        signature: "xlsx_write(path, sheet, &[Vec<String>]) -> Result<()>",
        summary: "Write rows of text to a .xlsx workbook with autofit columns via rust_xlsxwriter. For numbers and JSON values use xlsx_write_values.",
        example: r#"xlsx_write("out.xlsx", "Data", &rows)?;"#,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "xlsx_write_values",
        signature: "xlsx_write_values(path, sheet, &rows) -> Result<()>",
        summary: "Write rows of any cell type to a .xlsx workbook: text, numbers, bool, Option or Value, as Vec, array or json!([...]). A cell keeps its type, null is an empty cell, and an integer too long for Excel is written as text.",
        example: r#"xlsx_write_values("out.xlsx", "Data", &[json!(["name", "total"]), json!(["Ada", 12.5])])?;"#,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "docx_text",
        signature: "docx_text(path) -> Result<String>",
        summary: "Extract plain paragraph text from a Word .docx file.",
        example: r#"let body = docx_text("contract.docx")?;"#,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "pdf_pages",
        signature: "pdf_pages(path) -> Result<usize>",
        summary: "Count pages in a PDF file using pure-Rust lopdf.",
        example: r#"let pages = pdf_pages("invoice.pdf")?;"#,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "pdf_text",
        signature: "pdf_text(path) -> Result<String>",
        summary: "Extract text across all pages of a PDF file using lopdf. For a PDF with no text layer (image only) it returns an empty string and writes a note to stderr.",
        example: r#"let text = pdf_text("invoice.pdf")?;"#,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "md_to_html",
        signature: "md_to_html(md) -> String",
        summary: "Render CommonMark/GFM Markdown (tables, strikethrough, tasks) to HTML.",
        example: r##"let html = md_to_html("# Title\n\n| a | b |\n");"##,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "fuzzy_score",
        signature: "fuzzy_score(a, b) -> f64",
        summary: "Compute Jaro-Winkler fuzzy string similarity in [0.0, 1.0].",
        example: r#"if fuzzy_score(name, target) > 0.85 { println!("match"); }"#,
    },
    // Images, QR, Cron & Tables
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "img_info",
        signature: "img_info(path) -> Result<(u32, u32, String)>",
        summary: "Read the dimensions and the format of an image from its header, without decoding pixels: (width, height, format).",
        example: r#"let (w, h, fmt) = img_info("hero.png")?;"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "img_resize",
        signature: "img_resize(src, dst, width, height) -> Result<()>",
        summary: "Resize PNG/JPEG/WebP/GIF images with Lanczos3 aspect-ratio fit.",
        example: r#"img_resize("raw.png", "thumb.webp", 800, 600)?;"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "img_convert",
        signature: "img_convert(src, dst) -> Result<()>",
        summary: "Convert images across png, jpeg, webp, gif, bmp, and ico.",
        example: r#"img_convert("logo.png", "logo.webp")?;"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "img_diff",
        signature: "img_diff(a, b, fuzz) -> Result<u64>",
        summary: "Count the pixels that differ between two images, such as two screenshots. A pixel differs when a color or alpha value is more than fuzz (0-255) apart. With two sizes, the pixels that only one image has count too.",
        example: r#"let changed = img_diff("before.png", "after.png", 8)?;"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "img_tile",
        signature: "img_tile(&[paths], columns, dst) -> Result<(u32, u32)>",
        summary: "Join images into one grid image (a contact sheet) for a side by side view. Each cell has the size of the largest image, on white. Returns the size of the result.",
        example: r#"img_tile(&["before.png", "after.png"], 2, "compare.png")?;"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "qr_svg",
        signature: "qr_svg(data) -> Result<String>",
        summary: "Render a QR code as an SVG markup string.",
        example: r#"write("qr.svg", qr_svg("https://boiler.sh")?)?;"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "qr_text",
        signature: "qr_text(data) -> Result<String>",
        summary: "Render a QR code using Unicode half-blocks for terminal output.",
        example: r#"println!("{}", qr_text("https://boiler.sh")?);"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "cron_next",
        signature: "cron_next(expr, count) -> Result<Vec<DateTime<Utc>>>",
        summary: "Compute upcoming UTC run times for 5-, 6-, or 7-field cron specs.",
        example: r#"for ts in cron_next("*/15 * * * *", 3)? { println!("{ts}"); }"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "jwt_decode",
        signature: "jwt_decode(token) -> Result<(Value, Value)>",
        summary: "Decode unverified JWT header & payload JSON for local debugging.",
        example: r#"let (_hdr, claims) = jwt_decode(&token)?;"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "format_table",
        signature: "format_table(headers: &[&str], rows: &[Vec<String>]) -> String",
        summary: "Format headers and rows into an aligned Markdown/ASCII table.",
        example: r#"let md = format_table(&["Key", "Count"], &rows);"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "print_table",
        signature: "print_table(headers: &[&str], rows: &[Vec<String>])",
        summary: "Print an aligned Markdown/ASCII table directly to stdout.",
        example: r#"print_table(&["Route", "Hits"], &rows);"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json5_file",
        signature: "json5_file(path) -> Result<Value>",
        summary: "Parse a JSON5 / JSONC file (comments & trailing commas allowed) into serde_json::Value.",
        example: r#"let cfg = json5_file("tsconfig.json")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json5_str",
        signature: "json5_str(s) -> Result<Value>",
        summary: "Parse a JSON5 / JSONC string into serde_json::Value.",
        example: r#"let v = json5_str("{ a: 1, /* comment */ }")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "rel_path",
        signature: "rel_path(path, base) -> PathBuf",
        summary: "Compute a relative path from base directory to target path.",
        example: r#"let p = rel_path("src/lib.rs", "tests");"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "shell_quote",
        signature: "shell_quote(s) -> String",
        summary: "Safely POSIX-quote a single argument string for shell commands.",
        example: r#"let safe = shell_quote("file with spaces.txt");"#,
    },
    DocEntry {
        category: "Local LLM",
        name: "local_llm",
        signature: "local_llm(prompt) -> Result<String>",
        summary: "Send a prompt to a configured local OpenAI-compatible or Ollama endpoint (BOILER_LOCAL_LLM_URL / BOILER_LOCAL_LLM_MODEL).",
        example: r#"let summary = local_llm("Summarize these errors")?;"#,
    },
    DocEntry {
        category: "Local LLM",
        name: "local_llm_with",
        signature: "local_llm_with(url, model, system, prompt) -> Result<String>",
        summary: "Send a chat prompt with custom endpoint URL, model name, and system instruction. Honors BOILER_LOCAL_LLM_TIMEOUT_SECS (default 120), BOILER_LOCAL_LLM_TEMP, and BOILER_LOCAL_LLM_NO_THINK.",
        example: r#"let ans = local_llm_with("http://127.0.0.1:11434/v1/chat/completions", "qwen2.5:7b", "Be brief", "Classify")?;"#,
    },
    DocEntry {
        category: "Local LLM",
        name: "local_llm_opts",
        signature: "local_llm_opts(url, model, system, prompt, &opts) -> Result<String>",
        summary: "Call an OpenAI-compatible chat endpoint with JSON opts (`timeout_secs`, `no_think`, `api_key`, `messages`, plus passthrough keys like `temperature`, `max_tokens`, `stop`, `seed`, `response_format`).",
        example: r#"let ans = local_llm_opts(url, model, sys, prompt, &json!({"temperature": 0.0, "no_think": true}))?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "read_text_auto",
        signature: "read_text_auto(path) -> Result<String>",
        summary: "Read a file whose encoding is not known, for example when umlauts or accents look broken: UTF-8, UTF-16 with a BOM, else Windows-1252.",
        example: r#"let txt = read_text_auto("export.csv")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "decode_bytes",
        signature: "decode_bytes(bytes, label) -> Result<String>",
        summary: "Decode raw bytes using any encoding_rs label (windows-1252, utf-16le, shift_jis).",
        example: r#"let txt = decode_bytes(&raw, "windows-1252")?;"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "multi_match_counts",
        signature: "multi_match_counts(haystack, patterns) -> Result<HashMap<String, usize>>",
        summary: "Count matches of multiple literal patterns in one SIMD Aho-Corasick pass.",
        example: r#"let hits = multi_match_counts(&log, &["ERROR", "TIMEOUT"])?;"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "ip_in_cidr",
        signature: "ip_in_cidr(ip, cidr) -> Result<bool>",
        summary: "Check whether an IPv4 or IPv6 address belongs to a CIDR network block.",
        example: r#"if ip_in_cidr("10.0.4.9", "10.0.0.0/8")? { println!("internal"); }"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "render_template",
        signature: "render_template(template, &ctx) -> Result<String>",
        summary: "Render a Jinja2 template string (minijinja) using a serde_json::Value context.",
        example: r#"let out = render_template("Hello {{ name }}", &json!({"name": "boiler"}))?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "dec",
        signature: "dec(s) -> Result<Decimal>",
        summary: "Parse an exact base-10 Decimal (rust_decimal) without floating-point rounding drift.",
        example: r#"let total = dec("19.99")? + dec("0.01")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "xml_texts",
        signature: "xml_texts(xml, tag) -> Result<Vec<String>>",
        summary: "Extract trimmed non-empty text of all XML elements matching tag via roxmltree.",
        example: r#"let titles = xml_texts(&xml, "title")?;"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "chrono",
        signature: "chrono::{DateTime, NaiveDate, NaiveDateTime, Utc} (crate, in scope)",
        summary: "Dates and times: today, the days between two dates, and how to parse and format a timestamp.",
        example: r#"let days = (Utc::now().date_naive() - NaiveDate::parse_from_str("31.01.2026", "%d.%m.%Y")?).num_days(); println!("{} {days}", Utc::now().format("%Y-%m-%d %H:%M"));"#,
    },
    DocEntry {
        category: "Images, QR, Cron & Tables",
        name: "parse_tz",
        signature: "parse_tz(name) -> Result<chrono_tz::Tz>",
        summary: "Parse an IANA timezone name (e.g. \"Europe/Berlin\") for timezone-aware chrono conversions.",
        example: r#"let tz = parse_tz("Europe/Berlin")?; let local = Utc::now().with_timezone(&tz);"#,
    },
    DocEntry {
        category: "Local Code Mode (MCP Bridge)",
        name: "mcp_servers",
        signature: "mcp_servers() -> Result<Vec<String>>",
        summary: "List upstream MCP server names configured in .boiler/upstreams.json or global upstreams.",
        example: r#"for srv in mcp_servers()? { println!("{srv}"); }"#,
    },
    DocEntry {
        category: "Local Code Mode (MCP Bridge)",
        name: "mcp_tools",
        signature: "mcp_tools(server, query) -> Result<Vec<Value>>",
        summary: "List or search cached tool schemas from an upstream MCP server (or \"\" for all).",
        example: r#"let tools = mcp_tools("github", Some("pull"))?;"#,
    },
    DocEntry {
        category: "Local Code Mode (MCP Bridge)",
        name: "mcp_call",
        signature: "mcp_call(server, tool, &args) -> Result<Value>",
        summary: "Call an upstream MCP tool over the warm loopback bridge (auto-unwraps single JSON text responses).",
        example: r#"let prs = mcp_call("github", "list_pull_requests", &json!({"state": "open"}))?;"#,
    },
    DocEntry {
        category: "Local Code Mode (MCP Bridge)",
        name: "mcp_call_text",
        signature: "mcp_call_text(server, tool, &args) -> Result<String>",
        summary: "Call an upstream MCP tool over the warm loopback bridge and return plain text.",
        example: r#"let txt = mcp_call_text("postgres", "query", &json!({"sql": "SELECT 1"}))?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "sh_strict",
        signature: "sh_strict(cmd) -> Result<String>",
        summary: "Like sh, but with pipefail: `a | tail -2` fails when `a` fails. The error has the exit status and the last 20 output lines.",
        example: r#"let last = sh_strict("npm test 2>&1 | tail -3")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "checks",
        signature: "checks(&[cmd]) -> Result<()>",
        summary: "Run every shell command, such as the tests and a linter, with pipefail and print one line per command (ok or FAIL, exit code, time) plus its last output lines. All commands run; the result is an error if one failed, so a later step such as a commit does not run.",
        example: r#"edit_file("src/a.rs", &[("old", "new")])?; checks(&["cargo fmt --check", "cargo test -q 2>&1"])?; sh("git commit -qam 'fix a'")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "mutate",
        signature: "mutate(cmd, &[(path, from, to)]) -> Result<()>",
        summary: "Show that a test notices a change: apply each edit alone (from must match exactly once; if a formatter split the line, other white space and a trailing comma are fine), run cmd, restore the file. Prints caught and the reason when cmd fails, and MISSED and the last output lines when it still passes; an edit that was missed is an error. cmd must pass before any edit. Files are restored also after a panic or a timeout. cmd runs once more than there are edits, so raise timeout_secs (default 30) for a slow test.",
        example: r#"mutate("vendor/bin/pest --filter Total 2>&1", &[("app/Total.php", "$a + $b", "$a - $b"), ("app/Total.php", "> 0", ">= 0")])?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "replace_once",
        signature: "replace_once(&mut String, from, to) -> Result<()>",
        summary: "Replace exactly one occurrence of a literal text (no regex, no escaping). Errors and names the count on 0 or 2+ matches.",
        example: r#"let mut s = read("a.md")?; replace_once(&mut s, "v1.2", "v1.3")?; write("a.md", s)?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "edit_file",
        signature: "edit_file(path, &[(from, to)]) -> Result<()>",
        summary: "Apply literal (from, to) edits to a file, to replace, insert or delete text; each must match exactly once. Nothing is written unless all apply. Multi-line texts work as they are: use r#\"...\"# literals. To insert after a line, replace the anchor with anchor + new text.",
        example: r##"edit_file("app/Shape.php", &[("array{id: int}", "array{id: int, name: string}"), ("    // tail\n", "    // tail\n    // added\n")])?;"##,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "append",
        signature: "append(path, data) -> Result<()>",
        summary: "Append a string or bytes to a file; creates the file and its parent directories.",
        example: r#"append("notes.md", "\n- one more line\n")?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "with_temp_file",
        signature: "with_temp_file(suffix, content, |path| ...) -> Result<T>",
        summary: "Write content to a private temp file (mode 0600), call the closure with its path, and delete the file when the closure returns, fails or panics. For a script or input that holds a secret.",
        example: r#"let out = with_temp_file(".mjs", &script, |p| sh(&format!("node {}", p.display())))?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "changed_lines",
        signature: "changed_lines(path, base: Option<&str>) -> Result<Vec<(usize, usize)>>",
        summary: "1-based inclusive line ranges that the working copy of a file adds or changes against base (default HEAD), from git diff -U0. An untracked file is one range over all lines.",
        example: r#"for (a, b) in changed_lines("src/app.js", Some("main"))? { println!("{a}-{b}"); }"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "only_changed_lines",
        signature: "only_changed_lines(findings, base: Option<&str>) -> Result<Vec<String>>",
        summary: "Keep the lines of a `file:line...` listing (eslint -f unix, phpstan --error-format=raw, rustc --error-format=short, grep -n) that point at a line changed against base. Answers \"are there new problems on my lines\".",
        example: r#"let (_, out, _) = cmd_status("npx", &["eslint", "-f", "unix", "src"])?; for l in only_changed_lines(&out, Some("main"))? { println!("{l}"); }"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "git_show",
        signature: "git_show(rev, path) -> Result<String>",
        summary: "The text of a file at a git version (HEAD, main, a commit); an empty rev is the staged version. Works in a read_only run, where sh(\"git show ...\") is blocked, and for a file that is gone from the disk.",
        example: r#"println!("{}", diff_text(&git_show("main", "src/app.js")?, &read("src/app.js")?));"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "stage_hunks",
        signature: "stage_hunks(path, pattern) -> Result<(usize, usize)>",
        summary: "Stage only a part of a file for a commit, as git add -p does, but without a terminal: the changes that have an added or removed line matching the regex (\"\" takes all). A change is a group of touching lines, as in git diff -U0. The file on disk stays as it is. Returns (staged, left); no match is an error.",
        example: r#"let (staged, left) = stage_hunks("src/app.js", "parseDate|formatDate")?; sh("git commit -m 'fix dates'")?; println!("{staged} staged, {left} left");"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "stage_text",
        signature: "stage_text(path, text) -> Result<()>",
        summary: "Stage a prepared text as the content of a file and leave the file on disk as it is, for a commit that needs another version than the one on disk. Also for a file that git does not have yet.",
        example: r#"let mut t = git_show("", "src/app.js")?; replace_once(&mut t, "v1", "v2")?; stage_text("src/app.js", &t)?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "resolve_conflicts",
        signature: "resolve_conflicts(path, |ours, theirs| -> String) -> Result<usize>",
        summary: "Replace every git conflict block of a file with the closure's text and return the number of blocks. ours/theirs keep their line ends; the base part of a diff3 block is dropped.",
        example: r#"let n = resolve_conflicts("src/a.js", |ours, theirs| format!("{ours}{theirs}"))?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_stream_str",
        signature: "json_stream_str(s) -> Result<Vec<Value>>",
        summary: "All items of a text with one or more JSON values back to back; top-level arrays are flattened, so `[1,2][3]` gives 3 items. A JSON string that holds an object or array (the raw output of some tools) is unwrapped.",
        example: r#"let items = json_stream_str(&sh("glab api --paginate projects/1/merge_requests")?)?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_stream_file",
        signature: "json_stream_file(path) -> Result<Vec<Value>>",
        summary: "json_stream_str on a file: reads the pages that `glab api --paginate` or `cat a.json b.json` write into one file.",
        example: r#"let mrs = json_stream_file("mrs.json")?; println!("{}", mrs.len());"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_set",
        signature: "json_set(&mut Value, path, value) -> Result<()>",
        summary: "Set the value at a dotted path (\"hooks.Stop\", \"items.0.name\"), creating missing objects. A number indexes an existing array element.",
        example: r#"let mut v = json!({}); json_set(&mut v, "server.port", 8081)?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_edit",
        signature: "json_edit(path, |v| ...) -> Result<()>",
        summary: "Read a JSON file, change it in the closure and write it back pretty-printed. Key order, indentation and the final newline of the file stay; a new key goes to the end of its object (to its sorted place if the keys were sorted). Nothing is written when nothing changed.",
        example: r#"json_edit("settings.json", |v| json_set(v, "hooks.Stop", json!([])))?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "cmd",
        signature: "cmd(prog, &[args]) -> Result<String>",
        summary: "Execute a program directly (no shell) and return trimmed stdout. The error has the exit status and the last 20 output lines.",
        example: r#"let branch = cmd("git", &["branch", "--show-current"])?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "cmd_status",
        signature: "cmd_status(prog, &[args]) -> Result<(i32, String, String)>",
        summary: "Execute a program directly and return (exit_code, stdout, stderr); a failed program is no error. For a shell command: cmd_status(\"sh\", &[\"-c\", cmd]).",
        example: r#"let (code, out, err) = cmd_status("git", &["status", "--short"])?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "cmd_compact",
        signature: "cmd_compact(prog, &[args]) -> Result<String>",
        summary: "Execute a program and strip ANSI escapes, CR spinners, progress noise, repeated errors, and duplicate lines across test runners, linters, typecheckers, and builds.",
        example: r#"let log = cmd_compact("git", &["status"])?;"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "glob_files",
        signature: "glob_files(pattern) -> Result<Vec<PathBuf>>",
        summary: "The files whose path and name match a glob pattern (e.g. src/**/*.rs), sorted.",
        example: r#"for p in glob_files("crates/**/*.rs")? { println!("{}", p.display()); }"#,
    },
    DocEntry {
        category: "File, Repo & Mmap",
        name: "read_lines",
        signature: "read_lines(path) -> Result<Vec<String>>",
        summary: "Read a UTF-8 file directly into a Vec<String> of lines.",
        example: r#"let lines = read_lines("Cargo.toml")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "write_json",
        signature: "write_json(path, &val) -> Result<()>",
        summary: "Pretty-print a serde_json::Value and write it to disk with a trailing newline.",
        example: r#"write_json("out/summary.json", &json!({"ok": true}))?;"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "regex_cached",
        signature: "regex_cached(pattern) -> Result<Regex>",
        summary: "Compile and cache a Regex process-wide across warm worker runs.",
        example: r#"let re = regex_cached(r"ERROR\s+(\S+)")?;"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "par_read_files",
        signature: "par_read_files(paths) -> Vec<(PathBuf, String)>",
        summary: "Pre-monomorphized parallel UTF-8 file reader inside libboiler_prelude.",
        example: r#"let contents = par_read_files(&files);"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "par_count_regex_matches",
        signature: "par_count_regex_matches(paths, pattern) -> Result<usize>",
        summary: "Pre-monomorphized parallel regex match counter using regex_cached + rayon.",
        example: r#"let n = par_count_regex_matches(&files, r"className=")?;"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "par_gzip_sizes",
        signature: "par_gzip_sizes(paths) -> Result<Vec<(PathBuf, usize, usize, String)>>",
        summary: "Pre-monomorphized parallel (path, raw_len, gz_len, sha256_hex) asset audit emitting standard RFC 1952 zlib-rs level-6 gzip output.",
        example: r#"let stats = par_gzip_sizes(&assets)?;"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "counter",
        signature: "counter(iter) -> HashMap<T, usize>",
        summary: "Count occurrences of any hashable iterator items into a HashMap.",
        example: r#"let counts = counter(["ok", "err", "ok"]);"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "mean_std",
        signature: "mean_std(xs: &[f64], ddof) -> (f64, f64)",
        summary: "Mean and standard deviation. ddof as in numpy: 0 = population std (np.std default), 1 = sample std (pandas .std(), statistics.stdev). NaN for empty input (std NaN when len <= ddof).",
        example: r#"let (mean, std) = mean_std(&xs, 0); let outliers = xs.iter().filter(|x| (*x - mean).abs() > 4.0 * std).count();"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "percentile",
        signature: "percentile(xs: &[f64], p) -> f64",
        summary: "Percentile p in 0..=100 by linear interpolation between closest ranks: numpy's default np.percentile (method=\"linear\"), same arithmetic. Unsorted input is fine; NaN if empty. For nearest-rank use percentile_nearest.",
        example: r#"let p99 = percentile(&latencies, 99.0);"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "percentile_nearest",
        signature: "percentile_nearest(xs: &[f64], p) -> f64",
        summary: "Nearest-rank percentile p in 0..=100: sorted element ceil(p/100 * n) (1-based, p=0 gives the min), always a value from xs. NaN if empty.",
        example: r#"let p95 = percentile_nearest(&latencies, 95.0);"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_set",
        signature: "mem_set(key, &val) -> Result<()>",
        summary: "Store JSON in the live session KV store (shared in-RAM inside warm boiler_worker).",
        example: r#"mem_set("stats", &json!({"rows": 1000}))?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_get",
        signature: "mem_get(key) -> Result<Value>",
        summary: "Retrieve JSON stored via mem_set() across turns.",
        example: r#"let stats = mem_get("stats")?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_bytes_set",
        signature: "mem_bytes_set(key, &[u8]) -> Result<()>",
        summary: "Store raw bytes in the live session KV store.",
        example: r#"mem_bytes_set("blob", b"payload")?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_bytes_get",
        signature: "mem_bytes_get(key) -> Result<Vec<u8>>",
        summary: "Retrieve raw bytes stored via mem_bytes_set().",
        example: r#"let raw = mem_bytes_get("blob")?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_mmap",
        signature: "mem_mmap(key) -> Result<memmap2::Mmap>",
        summary: "Memory-map a session KV binary entry cleanly.",
        example: r#"let mm = mem_mmap("blob")?; println!("{}", mm.len());"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_keys",
        signature: "mem_keys() -> Result<Vec<String>>",
        summary: "List all keys in the live session KV store.",
        example: r#"println!("{:?}", mem_keys()?);"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_rm",
        signature: "mem_rm(key) -> Result<bool>",
        summary: "Remove a key from the live session KV store.",
        example: r#"mem_rm("stats")?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_clear",
        signature: "mem_clear() -> Result<()>",
        summary: "Clear all live session KV entries and in-memory SQLite tables.",
        example: r#"mem_clear()?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_sql_exec",
        signature: "mem_sql_exec(sql) -> Result<usize>",
        summary: "Execute SQL statements against the live session SQLite DB (in-RAM inside warm worker).",
        example: r#"mem_sql_exec("CREATE TABLE kv(k TEXT, v INT); INSERT INTO kv VALUES ('a', 1);")?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_sql_query",
        signature: "mem_sql_query(sql) -> Result<Vec<Value>>",
        summary: "Run a SELECT query against the live session SQLite DB, for example to sum a column, group rows or join tables (supports `percentile`, `percentile_nearest`, `median`, `stddev`, `stddev_pop`, `REGEXP`/`regexp`, `sha256`, `html_select`, `html_select_all`, `html_attr`, `html_attr_all`, `html_count`) and return JSON row objects.",
        example: r#"let rows = mem_sql_query("SELECT percentile(ms, 95) AS p95 FROM events")?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_sql_load_csv",
        signature: "mem_sql_load_csv(table, path) -> Result<usize>",
        summary: "Bulk-load a CSV/TSV file (with header and automatic numeric typing) into a session SQLite table in one transaction. The separator is found as in csv_rows. When a row has more values than the header, the rest is in the column `_extra`. A line on stderr says so, and also when numbers have a comma and stay text.",
        example: r#"let n = mem_sql_load_csv("sales", "data/sales.csv")?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_sql_load_jsonl",
        signature: "mem_sql_load_jsonl(table, path) -> Result<usize>",
        summary: "Bulk-load a JSONL file (parallel JSON parse) into a session SQLite table in one transaction. A bad line fails with its file and line number.",
        example: r#"let n = mem_sql_load_jsonl("events", "events.jsonl")?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_sql_load_xlsx",
        signature: "mem_sql_load_xlsx(table, path, sheet: Option<&str>) -> Result<usize>",
        summary: "Bulk-load an Excel worksheet (first sheet when sheet is None) with automatic numeric typing into a session SQLite table.",
        example: r#"let n = mem_sql_load_xlsx("ledger", "finance.xlsx", None)?;"#,
    },
    DocEntry {
        category: "Live Session Memory & SQLite",
        name: "mem_sql_load_file",
        signature: "mem_sql_load_file(table, path) -> Result<usize>",
        summary: "Auto-load JSONL, NDJSON, CSV, TSV, Excel (.xlsx[@Sheet]/.xls/.ods), JSON, YAML (.yaml/.yml), TOML (.toml), `git:log|files|blame|diff|show`, or scans (`fs:`, `text:`, `lines:`, `symbols:`, `imports:`, `deps:`, `schema:`, `pdf:`, `docx:`, `pptx:`, `logs:`, `env:`) into a session SQLite table.",
        example: r#"let n = mem_sql_load_file("assets", "fs:dist/assets")?;"#,
    },
    DocEntry {
        category: "Charts & Polyglot",
        name: "svg_bar_chart",
        signature: "svg_bar_chart(title, &[(&str, f64)]) -> String",
        summary: "Render a self-contained horizontal bar chart as clean SVG.",
        example: r#"write("bench.svg", svg_bar_chart("Latency ms", &[("py", 53.4), ("boiler", 1.2)]).as_bytes())?;"#,
    },
    DocEntry {
        category: "Charts & Polyglot",
        name: "svg_line_chart",
        signature: "svg_line_chart(title, &[(&str, &[(f64, f64)])]) -> String",
        summary: "Render a multi-series XY line chart as clean SVG.",
        example: r#"let svg = svg_line_chart("Throughput", &[("boiler", &[(1.0, 10.0), (2.0, 22.0)])]);"#,
    },
    DocEntry {
        category: "Charts & Polyglot",
        name: "py_run",
        signature: "py_run(code, &[packages]) -> Result<String>",
        summary: "Run Python via python3 (when packages empty) or `uv run --with ...` and return stdout.",
        example: r#"let out = py_run("import numpy as np; print(np.mean([1,2,3]))", &["numpy"])?;"#,
    },
    DocEntry {
        category: "Charts & Polyglot",
        name: "py_json",
        signature: "py_json(code, &[packages], &input) -> Result<Value>",
        summary: "Pass JSON to Python on stdin / $BOILER_PY_INPUT and parse JSON stdout.",
        example: r#"let res = py_json("import json,sys; print(json.dumps(json.load(sys.stdin)))", &[], &json!({"ok":1}))?;"#,
    },
    // boiler_mem / boiler mem sql: loaders and SQL functions (no compile)
    DocEntry {
        category: "boiler_mem SQL",
        name: "fs:",
        signature: "path=\"fs:<dir|glob>\" -> (path, name, ext, raw_bytes, gzip_bytes, sha256, img_width, img_height)",
        summary: "Parallel file inventory loader: sizes, gzip size, sha256, image dimensions.",
        example: r#"boiler_mem(action="sql", path="fs:dist", sql="SELECT ext, SUM(gzip_bytes) FROM dist GROUP BY ext")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "text:",
        signature: "path=\"text:<dir|glob>\" -> (path, name, ext, bytes, lines, content)",
        summary: "Load every text file of a directory or glob, one row per file.",
        example: r#"boiler_mem(action="sql", path="text:src/**/*.ts", table="src", sql="SELECT path FROM src WHERE content REGEXP 'TODO'")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "lines:",
        signature: "path=\"lines:<dir|glob>\" -> (path, line_no, line)",
        summary: "Search many files by line: one row per line, with blank lines and indentation kept. Binary files are skipped. `filter_regex` keeps only matching lines while loading.",
        example: r#"boiler_mem(action="sql", path="lines:src/**/*.ts", table="src", sql="SELECT path, line_no, line FROM src WHERE line REGEXP 'TODO'")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "fts5",
        signature: "CREATE VIRTUAL TABLE ft USING fts5(name, content); INSERT INTO ft SELECT ...; ... WHERE ft MATCH 'q' ORDER BY rank",
        summary: "FTS5 full-text search (bundled SQLite). Build and query in one call or several: a `sql` batch runs statement by statement and returns the rows of its last statement that returns rows, or `affected=<n>` when none does. `snippet(ft, col, '[', ']', '...', 8)` and `bm25(ft)` work.",
        example: r#"boiler mem --session s sql --load 'text:docs/*.md' "CREATE VIRTUAL TABLE ft USING fts5(name, content); INSERT INTO ft SELECT name, content FROM docs" && boiler mem --session s sql "SELECT name, snippet(ft, 1, '[', ']', '...', 8) FROM ft WHERE ft MATCH 'sqlite' ORDER BY rank""#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "attach",
        signature: "ATTACH DATABASE '<file.db>' AS ext  (then ext.<table>); 'file:<f>?mode=ro' for read-only",
        summary: "Join a real SQLite file against loaded tables. A relative path resolves from the working dir of the call that runs ATTACH. The attachment lasts for the session: MCP `boiler_mem` and the CLI default session keep it on their open connection; a CLI session that opens a new connection per call (`--session <name>`, or the default session without the daemon) stores the alias, absolute path and read-only flag and re-attaches on every call. `DETACH ext` forgets it, `mem clear` forgets all; a stored file that no longer exists is named with its path in a message and forgotten, not recreated.",
        example: r#"boiler mem --session s sql --load stock.csv "ATTACH DATABASE 'ext.db' AS ext" && boiler mem --session s sql "SELECT s.sku, s.qty*p.usd FROM stock s JOIN ext.price p USING(sku)""#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "pdf:",
        signature: "path=\"pdf:<file|glob>\" -> (path, name, pages, bytes, content)",
        summary: "Load PDF text, one row per file.",
        example: r#"boiler_mem(action="sql", path="pdf:docs/*.pdf", table="pdfs", sql="SELECT name, pages FROM pdfs")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "docx:",
        signature: "path=\"docx:<file|glob>\" -> (path, name, bytes, content)",
        summary: "Load Word .docx text, one row per file.",
        example: r#"boiler_mem(action="sql", path="docx:contracts", sql="SELECT name FROM contracts WHERE content LIKE '%renewal%'")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "git:",
        signature: "path=\"git:[log|files] [git log args]\" or \"git:blame [version] [-- paths]\" -> log: (hash, date, author, email, subject, merge, files, insertions, deletions) | files: (hash, date, author, path, insertions, deletions) | blame: (path, line_no, hash, date, author, line)",
        summary: "Load git history: one row per commit (git:log, table git_log) or per commit and path (git:files, table git_files). Extra words go to git log (--since=2026-01-01, main..HEAD, -- src). Author and email follow .mailmap, so one person is one row. git:blame (table git_blame) gives one row per line of every text file that git tracks, with the commit that wrote it; it takes git blame options such as -w. Without a version it reads the files on disk, and a line that is not committed has a hash of zeros.",
        example: r#"boiler_mem(action="sql", path="git:log --since=2026-01-01", sql="SELECT strftime('%Y-%m', date) m, author, COUNT(*) n, SUM(merge) merges FROM git_log GROUP BY 1, 2 ORDER BY 1, n DESC")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "git:diff",
        signature: "path=\"git:diff [git diff args]\" -> (path, status, old_line, new_line, kind, line), table git_diff",
        summary: "Load a diff as rows, one per changed line: review a branch in SQL in place of reading `git diff`. Extra words go to git diff (main...HEAD, --cached, -- src).",
        example: r#"boiler_mem(action="sql", path="git:diff main...HEAD", sql="SELECT path, COUNT(*) n FROM git_diff WHERE kind = 'add' GROUP BY path ORDER BY n DESC")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "git:show",
        signature: "path=\"git:show <version>:<file> [<version>:<file> ...]\" -> (rev, path, line_no, line), table git_show",
        summary: "Read files of another branch or commit with line numbers, without a checkout or a copy: one row per line. git:show:<version>:<file> works too, and an empty version is the staged file. In a script, git_show(rev, path) gives the text.",
        example: r#"boiler_mem(action="sql", path="git:show origin/main:src/app.js", sql="SELECT line_no, line FROM git_show WHERE line LIKE '%fetch%'")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "deps:",
        signature: "path=\"deps:<dir|file|glob>\" -> (manifest, ecosystem, name, version, section, dev)",
        summary: "Load dependencies. A folder gives the manifests (package.json, composer.json, Cargo.toml with workspace members, pyproject.toml, requirements*.txt, go.mod). A lock file named directly gives the installed versions: composer.lock, package-lock.json, yarn.lock, pnpm-lock.yaml, Cargo.lock, poetry.lock, uv.lock. Two lock files and one join show what an update changed.",
        example: r#"boiler_mem(action="sql", load=[{"path": "deps:old/composer.lock", "table": "a"}, {"path": "deps:composer.lock", "table": "b"}], sql="SELECT b.name, a.version was, b.version now FROM b JOIN a USING (name) WHERE a.version <> b.version")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "symbols:",
        signature: "path=\"symbols:<dir|glob>\" -> (path, kind, name, parent, line, end_line, lines, visibility, signature)",
        summary: "Load the functions, classes, methods and types of a code base, one row each (Rust, TS/JS, Python, Go, PHP, Java, C#, Kotlin, Ruby, Swift, Vue/Svelte).",
        example: r#"boiler_mem(action="sql", path="symbols:src", sql="SELECT path, name, lines FROM symbols ORDER BY lines DESC LIMIT 10")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "imports:",
        signature: "path=\"imports:<dir|glob>\" -> (path, target, raw)",
        summary: "Load the imports of a code base, one row per import: who uses a module, and which file nobody imports.",
        example: r#"boiler_mem(action="sql", path="imports:src", sql="SELECT target, COUNT(*) n FROM imports GROUP BY target ORDER BY n DESC LIMIT 10")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "schema:",
        signature: "path=\"schema:<dir|glob|file>\" -> (table_name, column_name, col_type, nullable, primary_key, indexed, fk_table, fk_col, source_file, line)",
        summary: "Load a database schema from SQL DDL, Prisma or Laravel migrations, one row per column.",
        example: r#"boiler_mem(action="sql", path="schema:database/migrations", sql="SELECT table_name, column_name FROM schema WHERE fk_table <> '' AND indexed = 0")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "json@path",
        signature: "path=\"file.json@key.path\" (or sheet=\"key.path\") -> one row per item below the path",
        summary: "Load nested JSON rows. Arrays on the way are flattened and each row inherits the scalar fields of its parents (strings up to 512 bytes). A file with several JSON values back to back (glab api --paginate) loads as one table.",
        example: r#"boiler_mem(action="sql", path="eslint.json@messages", table="lint", sql="SELECT ruleId, COUNT(*) n, COUNT(DISTINCT filePath) files FROM lint GROUP BY 1 ORDER BY n DESC")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "env:",
        signature: "path=\"env:<file|glob>\" -> (path, name, key, value, masked)",
        summary: "Load .env files, one row per key. Secrets are masked (masked = 1): for a key such as PASSWORD, SECRET, TOKEN or KEY the value is only its length, with 4 characters when it is long, and a password in a URL is ***. For the real values load env:raw:<file|glob>, or use dotenv_file(p)? in boiler_run.",
        example: r#"boiler_mem(action="sql", path="env:.", table="envs", sql="SELECT key, COUNT(DISTINCT value) FROM envs GROUP BY key")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "xlsx@",
        signature: "path=\"book.xlsx@Sheet\" | \"book.xlsx@*\" (all sheets + _sheet column)",
        summary: "Load one Excel sheet (first by default) or every sheet into one table. Loading multiple concrete sheets from the same workbook without explicit table names derives distinct table names from each sheet, and both sheet names and loaded filenames resolve directly in FROM/JOIN.",
        example: r#"boiler_mem(action="sql", path="book.xlsx@*", sql="SELECT _sheet, COUNT(*) FROM book GROUP BY _sheet")"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "percentile (SQL)",
        signature: "percentile(x, p) | percentile_nearest(x, p) | median(x) (SQL aggregates)",
        summary: "numpy-linear / nearest-rank percentile (p in 0..=100) and median.",
        example: r#"SELECT svc, percentile(ms, 99) AS p99, median(ms) FROM ev GROUP BY svc"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "stddev (SQL)",
        signature: "stddev(x) (sample) | stddev_pop(x) (population) (SQL aggregates)",
        summary: "Standard deviation aggregates.",
        example: r#"SELECT AVG(ms), stddev(ms) FROM ev"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "REGEXP (SQL)",
        signature: "x REGEXP 'pattern' (SQL)",
        summary: "Rust regex match operator.",
        example: r#"SELECT COUNT(*) FROM logs WHERE msg REGEXP '^(WARN|ERROR)'"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "sha256 (SQL)",
        signature: "sha256(x) -> hex TEXT (SQL)",
        summary: "SHA-256 of text or blob, e.g. for duplicate detection or pseudonymizing.",
        example: r#"SELECT sha256(content) AS h, COUNT(*) FROM src GROUP BY h HAVING COUNT(*) > 1"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "html_select (SQL)",
        signature: "html_select(html, css) -> first text | html_select_all(html, css) -> JSON array (SQL)",
        summary: "CSS-select element text from an HTML column; iterate arrays with json_each.",
        example: r#"SELECT name, html_select(content, 'title') FROM pages"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "html_attr (SQL)",
        signature: "html_attr(html, css, attr) -> first | html_attr_all(html, css, attr) -> JSON array (SQL)",
        summary: "CSS-select attribute values from an HTML column; iterate arrays with json_each.",
        example: r#"SELECT j.value FROM pages, json_each(html_attr_all(content, 'a[href]', 'href')) j"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "html_count (SQL)",
        signature: "html_count(html, css) -> INTEGER (SQL)",
        summary: "Count elements matching a CSS selector.",
        example: r#"SELECT name FROM pages WHERE html_count(content, 'img:not([alt])') > 0"#,
    },
    // AI Ergonomics, Git & Code Structure
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "write_text",
        signature: "write_text(path, text: &str) -> Result<()>",
        summary: "Write UTF-8 text to disk (creating parent dirs; honors --read-only / --dry-run).",
        example: r##"write_text("out/summary.md", "# Done\n")?;"##,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "files",
        signature: "files(pattern: &str) -> Result<Vec<PathBuf>>",
        summary: "Match repository files respecting .gitignore via globset.",
        example: r#"let ts = files("src/**/*.ts")?;"#,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "table / diff",
        signature: "table(&headers, &rows) | diff(old, new) -> String",
        summary: "Terse aliases for print_table and diff_text.",
        example: r#"table(&["file", "lines"], &rows); println!("{}", diff(a, b));"#,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "html_to_md / fetch_md",
        signature: "html_to_md(html) -> String | fetch_md(url) -> Result<String>",
        summary: "Fetch web pages and strip HTML scripts/navs/styles into clean Markdown.",
        example: r#"let md = fetch_md("https://example.com")?;"#,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "summarize_json",
        signature: "summarize_json(&val: &Value) -> Value",
        summary: "Collapse large JSON payloads into a compact structural schema with array lengths.",
        example: r#"println!("{}", summarize_json(&json_file("big.json")?));"#,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "git_status / git_diff_files",
        signature: "git_status() -> Result<Vec<Value>> | git_diff_files(rev_range) -> Result<Vec<Value>>",
        summary: "The files changed since the last commit (git status), and the added and removed lines per file (git diff), as structured data.",
        example: r#"for f in git_diff_files(Some("HEAD~1..HEAD"))? { println!("{f}"); }"#,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "git_log / git_blame_lines / git_hot_files",
        signature: "git_log(n, path) | git_blame_lines(path) | git_hot_files(days, limit)",
        summary: "Read-only structured git commits, who changed each line last (blame), and the files with the most changes.",
        example: r#"for (p, n) in git_hot_files(30, 10)? { println!("{n:>3}x {p}"); }"#,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "code_symbols / code_imports / code_outline / code_find_refs",
        signature: "code_symbols(p) | code_imports(p) | code_outline(dir, exts) | code_find_refs(dir, sym, exts)",
        summary: "The functions, classes and other symbols of source files (with parent), multi-line imports, and reference search, without hits in comments and strings, across Rust/TS/JS/Vue/Svelte/Py/Go/PHP/Java/C#/Kotlin/Ruby/Swift.",
        example: r#"for hit in code_find_refs("src", "compile", &["rs"])? { println!("{hit}"); }"#,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "read_symbol",
        signature: "read_symbol(path, name) -> Result<String>",
        summary: "Read only the lines of one symbol (`name` or `Parent::name` / `Parent.name`) from a source file.",
        example: r#"println!("{}", read_symbol("src/lib.rs", "code_symbols")?);"#,
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "repo_overview",
        signature: "repo_overview(dir) -> Result<Value>",
        summary: "Produce a compact deterministic overview of a repository (manifests, stack, scripts, git branch and dirty count).",
        example: r#"println!("{}", repo_overview(".")?);"#,
    },
    DocEntry {
        category: "Office, PDF & Docs",
        name: "pptx_slides / pptx_notes / pptx_text",
        signature: "pptx_slides(path) -> Result<Vec<String>> | pptx_notes(path) -> Result<Vec<String>> | pptx_text(path) -> Result<String>",
        summary: "Read .pptx slides in presentation order (pure-Rust zip + quick_xml + roxmltree): slide text, speaker notes aligned with the slides (\"\" when a slide has none; body placeholder only, no slide number), or both as `--- Slide N ---` blocks with a `--- Slide N notes ---` block after each slide that has notes.",
        example: r#"println!("{}", pptx_text("deck.pptx")?);"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "html_tables",
        signature: "html_tables(html: &str) -> Vec<Vec<Vec<String>>>",
        summary: "The rows and cells of every <table> of a web page (HTML).",
        example: r#"for t in html_tables(&html) { println!("rows={}", t.len()); }"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "parse_log_line",
        signature: "parse_log_line(line: &str) -> Value",
        summary: "Parse JSON, logfmt, Laravel/Monolog, Nginx/Apache access, Syslog, or timestamped log lines into structured fields.",
        example: r#"let v = parse_log_line(&line); println!("{}", v["status"]);"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "scan_secrets / redact_secrets / redact_pii",
        signature: "scan_secrets(path) -> Result<Vec<Value>> | redact_secrets(s) | redact_pii(s)",
        summary: "Detect leaked keys/tokens/JWTs (masked only) and redact secrets, emails, SSNs, and card numbers.",
        example: r#"let safe = redact_pii(&read("app.log")?);"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "http_bench / port_open / dns_lookup",
        signature: "http_bench(url, reqs, conc) | port_open(host, port, ms) | dns_lookup(host)",
        summary: "Concurrent HTTP load benchmarking with p50/p95/p99 latencies, TCP port checks, and DNS lookups (honors --no-net).",
        example: r#"println!("{}", http_bench("http://127.0.0.1:8080/health", 50, 8)?);"#,
    },
    DocEntry {
        category: "boiler_mem SQL",
        name: "pptx: / logs:",
        signature: "path=\"pptx:<file|glob>\" | path=\"logs:<file|glob>\"",
        summary: "Load PowerPoint decks, one row per file (path, name, slides, bytes, content, notes: slide text and speaker notes as `--- Slide N ---` / `--- Slide N notes ---` blocks), or parsed Nginx/JSON/Syslog rows (status, latency_ms, ip, msg) into SQLite.",
        example: r#"boiler_mem(action="sql", path="logs:access.log", sql="SELECT status, COUNT(*) FROM access GROUP BY status")"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_path",
        signature: "json_path(val: &Value, expr: &str) -> Result<Vec<Value>>",
        summary: "Query nested JSON with RFC 9535 JSONPath expressions (`serde_json_path`).",
        example: r#"let names = json_path(&doc, "$.items[*].name")?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_patch_diff",
        signature: "json_patch_diff(left: &Value, right: &Value) -> Value",
        summary: "Compute an RFC 6902 JSON Patch array transforming `left` into `right` (`json-patch`).",
        example: r#"let patch = json_patch_diff(&before, &after);"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_patch_apply",
        signature: "json_patch_apply(doc: &Value, patch: &Value) -> Result<Value>",
        summary: "Apply an RFC 6902 JSON Patch array to `doc` without mutating the input.",
        example: r#"let updated = json_patch_apply(&doc, &patch)?;"#,
    },
    DocEntry {
        category: "Structured Data",
        name: "json_schema_validate",
        signature: "json_schema_validate(schema: &Value, instance: &Value) -> Result<Vec<String>>",
        summary: "Validate JSON against Draft 4..2020-12 JSON Schema (`jsonschema`); empty Vec means valid.",
        example: r#"let errs = json_schema_validate(&schema, &payload)?;"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "uuid_v7",
        signature: "uuid_v7() -> String",
        summary: "Generate a time-ordered UUID v7 string.",
        example: r#"let id = uuid_v7();"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "md5_hex",
        signature: "md5_hex(data) -> String",
        summary: "Compute lowercase hex MD5 digest (`md5::Md5`, useful for S3 ETags and legacy manifests).",
        example: r#"println!("{}", md5_hex(b"hello"));"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "crc32_u32",
        signature: "crc32_u32(data) -> u32",
        summary: "Compute CRC32 checksum using `crc32fast`.",
        example: r#"println!("{:08x}", crc32_u32(b"123456789"));"#,
    },
    DocEntry {
        category: "Crypto, Diff & Utilities",
        name: "x509_inspect_pem",
        signature: "x509_inspect_pem(pem: &str) -> Result<Value>",
        summary: "Parse an X.509 PEM certificate (`x509-cert`) and return subject, issuer, serial, and expiry.",
        example: r#"let info = x509_inspect_pem(&read("cert.pem")?)?;"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "url_encode",
        signature: "url_encode(s: &str) -> String",
        summary: "Percent-encode a string using RFC 3986 unreserved characters (`percent-encoding`).",
        example: r#"let q = url_encode("hello world");"#,
    },
    DocEntry {
        category: "HTTP & HTML",
        name: "url_decode",
        signature: "url_decode(s: &str) -> Result<String>",
        summary: "Decode a percent-encoded UTF-8 string (`percent-encoding`).",
        example: r#"let s = url_decode("hello%20world")?;"#,
    },
    DocEntry {
        category: "Archives & Compression",
        name: "brotli_compress",
        signature: "brotli_compress(bytes) -> Result<Vec<u8>>",
        summary: "Compress bytes with Brotli (`brotli`, quality 6).",
        example: r#"let br = brotli_compress(raw.as_bytes())?;"#,
    },
    DocEntry {
        category: "Archives & Compression",
        name: "brotli_decompress",
        signature: "brotli_decompress(bytes) -> Result<Vec<u8>>",
        summary: "Decompress Brotli-compressed bytes (`brotli`).",
        example: r#"let raw = brotli_decompress(&read_bytes("data.br")?)?;"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "fancy_regex_cached",
        signature: "fancy_regex_cached(pattern: &str) -> Result<fancy_regex::Regex>",
        summary: "Compile and cache regex supporting lookahead, lookbehind, and backreferences (`fancy-regex`).",
        example: r#"let re = fancy_regex_cached(r"(\w+)=\1(?=;)")?;"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "strip_accents",
        signature: "strip_accents(s: &str) -> String",
        summary: "Normalize text to NFD and strip combining diacritical marks (`unicode-normalization`).",
        example: r#"assert_eq!(strip_accents("Café"), "Cafe");"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "graphemes",
        signature: "graphemes(s: &str) -> Vec<String>",
        summary: "Split text into extended Unicode grapheme clusters (`unicode-segmentation`).",
        example: r#"let gs = graphemes("a👨‍👩‍👧‍👦b");"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "IndexMap / IndexSet",
        signature: "IndexMap::new() | IndexSet::new()",
        summary: "Insertion-order hash map and set (`indexmap`) plus `bstr`, `petgraph`, `futures_util`, `pem`, `serde_urlencoded`.",
        example: r#"let mut m: IndexMap<&str, i32> = IndexMap::new(); m.insert("b", 1);"#,
    },
    DocEntry {
        category: "Parallelism, Collections & State",
        name: "clip",
        signature: "clip(s: &str, max: usize) -> String",
        summary: "The first `max` characters of a text, with `...` at the end when something was cut.",
        example: "println!(\"{}\", clip(&body, 200));",
    },
    DocEntry {
        category: "Code, Git & Ergonomics",
        name: "new_findings",
        signature: "new_findings(path, base: Option<&str>, cmd: &str) -> Result<Vec<String>>",
        summary: "Linter findings that a file has now and did not have at a git version (default HEAD). The command reads the file text from stdin and runs once per version; `{file}` stands for the path, so config and imports still resolve. Line numbers are ignored in the comparison.",
        example: "let new = new_findings(\"src/app.ts\", Some(\"main\"), \"npx eslint --stdin --stdin-filename {file}\")?;",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_NO_GAIN",
        signature: "BOILER_NO_GAIN=1",
        summary: "Keep no records for `boiler gain`.",
        example: "BOILER_NO_GAIN=1 boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_OFFLINE",
        signature: "BOILER_OFFLINE=1",
        summary: "Never use the network to build packs or install plates and bundles.",
        example: "BOILER_OFFLINE=1 boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_NO_DAEMON",
        signature: "BOILER_NO_DAEMON=1",
        summary: "Run each command line script in its own process, without the background worker.",
        example: "BOILER_NO_DAEMON=1 boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_NO_WORKER",
        signature: "BOILER_NO_WORKER=1",
        summary: "Turn the warm worker off everywhere, also for MCP. `boiler_mem` SQL needs the worker.",
        example: "BOILER_NO_WORKER=1 boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_NO_UPDATE_CHECK",
        signature: "BOILER_NO_UPDATE_CHECK=1",
        summary: "Do not ask once a day whether to install a new release.",
        example: "BOILER_NO_UPDATE_CHECK=1 boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_BACKEND",
        signature: "BOILER_BACKEND=auto|llvm|cranelift",
        summary: "Default compiler backend.",
        example: "BOILER_BACKEND=auto boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_ALLOW_MCP_PACK_ADD",
        signature: "BOILER_ALLOW_MCP_PACK_ADD=1",
        summary: "Let an assistant add packs with crates from crates.io over MCP.",
        example: "BOILER_ALLOW_MCP_PACK_ADD=1 boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_HOME",
        signature: "BOILER_HOME=<dir>",
        summary: "Where the compiler bundle lives. Default: ~/.cache/boiler.",
        example: "BOILER_HOME=/tmp/boiler boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_GLOBAL_PLATES_DIR",
        signature: "BOILER_GLOBAL_PLATES_DIR=<dir>",
        summary: "Where global plates are saved.",
        example: "BOILER_GLOBAL_PLATES_DIR=/tmp/boiler boiler doctor",
    },
    DocEntry {
        category: "Environment Variables",
        name: "BOILER_GLOBAL_PACKS_DIR",
        signature: "BOILER_GLOBAL_PACKS_DIR=<dir>",
        summary: "Where global packs are saved.",
        example: "BOILER_GLOBAL_PACKS_DIR=/tmp/boiler boiler doctor",
    },
];

/// Everything the landing page and other tools need: commands, helpers and crates.
pub fn to_json() -> serde_json::Value {
    let entries: Vec<serde_json::Value> = DOC_ENTRIES
        .iter()
        .map(|e| {
            serde_json::json!({"category": e.category, "name": e.name, "signature": e.signature,
                "summary": e.summary, "example": e.example})
        })
        .collect();
    serde_json::json!({"commands": crate::commands::to_json(), "entries": entries,
        "helpers": BUNDLED_HELPERS, "crates": BUNDLED_CRATES})
}

/// Words with one meaning: the entries use one of them, and people ask with another.
const SAME_MEANING: &[&str] = &[
    "xlsx excel spreadsheet workbook",
    "pptx powerpoint presentation",
    "image img picture photo screenshot png jpg jpeg",
    "folder directory dir",
    "cmd command",
    "env environment dotenv",
    "args argument flag parameter",
    "hash checksum digest",
    "clip shorten truncate",
    "http request url download website web",
    "sql sqlite database query",
    "store remember persist save",
    "count counter frequency frequent common",
    "top most",
    "tile grid montage collage",
    "temp temporary tmp",
    "size large largest big biggest",
    "check verify validate",
    "regex regexp pattern",
    "delete remove",
    "symbol function method class",
    "diff differ difference compare",
    "secret password credential",
    "zip unzip archive",
    "chart graph plot",
    "decimal money",
    "mean average",
    "cidr subnet",
];

/// Words that do not say what someone needs.
const FILLER: &[&str] = &[
    "a", "an", "and", "any", "all", "are", "as", "at", "be", "by", "can", "do", "does", "each",
    "find", "for", "from", "get", "give", "how", "i", "if", "in", "into", "is", "it", "its",
    "make", "me", "my", "need", "no", "not", "of", "on", "one", "or", "per", "some", "take",
    "that", "the", "this", "to", "two", "use", "want", "was", "what", "when", "where", "which",
    "with",
];

/// A word without its ending, so that `images` and `resizing` find `image` and `resize`.
fn stem(word: &str) -> &str {
    let mut stem = word;
    for endings in [&["ies", "s"][..], &["ing", "ed", "ion"], &["e", "y"]] {
        let cut = endings.iter().find_map(|e| stem.strip_suffix(e));
        stem = cut.filter(|c| c.len() > 2).unwrap_or(stem);
    }
    stem
}

/// The entries that answer `q` (lower case), best first, and the words of `q` that no entry has.
///
/// One word is mostly a name or a part of it. Everything else describes the need of someone who
/// does not know the name ("git file version" is `git_show`), see `search_words`.
fn search_entries(q: &str) -> (Vec<&'static DocEntry>, Vec<&str>) {
    if !q.contains(char::is_whitespace) {
        let hits = search_name(q);
        if !hits.is_empty() {
            return (hits, Vec::new());
        }
    }
    search_words(q)
}

/// The entries with a word of `q`, or a word with the same meaning. A word counts more when few
/// entries have it, and more in a name than in an example. A text with all of `q` counts like one
/// more word. The result is the best 3 to 8 entries, without those far behind the first.
fn search_words(q: &str) -> (Vec<&'static DocEntry>, Vec<&str>) {
    const WEIGHTS: [f64; 4] = [3.0, 2.0, 1.0, 0.5];
    const CUT: f64 = 0.5;
    let mut same: HashMap<&str, &str> = HashMap::new();
    for group in SAME_MEANING {
        let first = group.split(' ').next().unwrap_or(group);
        same.extend(group.split(' ').map(|w| (stem(w), stem(first))));
    }
    let key = |word: &str| {
        let stem = stem(word);
        same.get(stem).copied().unwrap_or(stem).to_string()
    };
    let not_word = |c: char| !c.is_alphanumeric();
    let texts: Vec<[String; 4]> = DOC_ENTRIES
        .iter()
        .map(|e| [e.name, e.summary, e.signature, e.example].map(str::to_lowercase))
        .collect();
    let words: Vec<[Vec<String>; 4]> = texts
        .iter()
        .map(|fields| {
            fields
                .each_ref()
                .map(|t| t.split(not_word).map(key).collect())
        })
        .collect();
    let mut scores = vec![0.0; DOC_ENTRIES.len()];
    // Adds what each entry has of one word, and tells whether any entry has it.
    let mut add = |part: &dyn Fn(usize, usize) -> f64| {
        let found: Vec<f64> = (0..scores.len())
            .map(|e| (0..4).map(|f| WEIGHTS[f] * part(e, f)).fold(0.0, f64::max))
            .collect();
        let hits = found.iter().filter(|s| **s > 0.0).count();
        let rare = (1.0 + found.len() as f64 / hits.max(1) as f64).ln();
        for (score, s) in scores.iter_mut().zip(&found) {
            *score += rare * s;
        }
        hits > 0
    };
    if q.contains(char::is_whitespace) {
        add(&|e, f| f64::from(u8::from(texts[e][f].contains(q))));
    }
    let mut unknown = Vec::new();
    let mut seen = HashSet::new();
    for word in q.split(not_word) {
        let k = key(word);
        if word.is_empty() || FILLER.contains(&word) || !seen.insert(k.clone()) {
            continue;
        }
        let part = |e: usize, f: usize| {
            let words: &[String] = &words[e][f];
            if words.contains(&k) {
                1.0
            } else if k.len() > 3 && words.iter().any(|w| w.starts_with(&k)) {
                0.5
            } else {
                0.0
            }
        };
        if !add(&part) {
            unknown.push(word);
        }
    }
    let best = scores.iter().copied().fold(0.0, f64::max);
    let mut hits: Vec<(f64, &DocEntry)> = scores.into_iter().zip(DOC_ENTRIES).collect();
    hits.retain(|(score, _)| *score > 0.0);
    hits.sort_by(|a, b| b.0.total_cmp(&a.0));
    let near = hits
        .iter()
        .filter(|(score, _)| *score >= CUT * best)
        .count();
    hits.truncate(near.clamp(3, 8));
    (hits.into_iter().map(|(_, e)| e).collect(), unknown)
}

/// The entries with the text `q`: as the name, in the name, in the signature, then in the other
/// text, and a whole word before a part of one. None when no name has it and no signature has it as
/// a whole word ("lock" is only in "blocking").
fn search_name(q: &str) -> Vec<&'static DocEntry> {
    const PART_OF_SIGNATURE: usize = 4;
    fn whole(text: &str, q: &str) -> bool {
        text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|w| w == q)
    }
    let mut hits: Vec<(usize, &DocEntry)> = Vec::new();
    for e in DOC_ENTRIES {
        let name = e.name.to_ascii_lowercase();
        let fields = [
            name.clone(),
            e.signature.to_ascii_lowercase(),
            format!("{} {} {}", e.category, e.summary, e.example).to_ascii_lowercase(),
        ];
        if name == q || name.trim_end_matches(" (sql)") == q {
            hits.push((0, e));
        } else if let Some(at) = fields.iter().position(|f| f.contains(q)) {
            hits.push((1 + 2 * at + usize::from(!whole(&fields[at], q)), e));
        }
    }
    hits.sort_by_key(|(rank, _)| *rank);
    if hits
        .first()
        .is_some_and(|(rank, _)| *rank >= PART_OF_SIGNATURE)
    {
        return Vec::new();
    }
    hits.into_iter().map(|(_, e)| e).collect()
}

/// Compact one-line-per-entry search for `boiler_info(query=...)`, see `search_entries`.
pub fn format_docs_brief(query: &str) -> String {
    const MAX: usize = 15;
    let q = query.trim().to_ascii_lowercase();
    let (hits, unknown) = search_entries(&q);
    let crates: Vec<&str> = BUNDLED_CRATES
        .iter()
        .copied()
        .filter(|c| c.to_ascii_lowercase().contains(&q))
        .collect();
    let command = command_help(&q);
    if hits.is_empty() && crates.is_empty() && command.is_none() {
        return format!("No helpers, SQL functions or crates match `{query}`.\n");
    }
    let mut out = command.map_or(String::new(), |help| format!("{help}\n"));
    for e in hits.iter().take(MAX) {
        let short = e
            .summary
            .split(". ")
            .next()
            .unwrap_or(e.summary)
            .trim_end_matches('.');
        out.push_str(&format!("{}  // {short}\n", e.signature));
    }
    if hits.len() > MAX {
        out.push_str(&format!("(+{} more; narrow the query)\n", hits.len() - MAX));
    }
    out.push_str(&not_found_line(&unknown));
    if !crates.is_empty() {
        out.push_str(&format!("crates: {}\n", crates.join(", ")));
    }
    out
}

/// Without this line, the entries for the other words look like the answer.
fn not_found_line(unknown: &[&str]) -> String {
    if unknown.is_empty() {
        return String::new();
    }
    format!("(no entry has: {})\n", unknown.join(", "))
}

/// The help of a command, for a query such as `pack` or `boiler pack`.
fn command_help(query: &str) -> Option<String> {
    crate::commands::help_for(query.strip_prefix("boiler ").unwrap_or(query).trim())
}

pub fn format_docs(query: Option<&str>) -> String {
    match query.map(str::trim).filter(|q| !q.is_empty()) {
        None => {
            let mut categories: Vec<&'static str> = Vec::new();
            for e in DOC_ENTRIES {
                if !categories.contains(&e.category) {
                    categories.push(e.category);
                }
            }

            let mut out = format!("Boiler (boiler {VERSION}) Prelude Reference\n");
            for cat in categories {
                out.push_str(&format!("\n== {cat} ==\n"));
                for e in DOC_ENTRIES.iter().filter(|d| d.category == cat) {
                    out.push_str(&format!("  {:<20} {}\n", e.name, e.signature));
                    out.push_str(&format!("  {:<20} {}\n", "", e.summary));
                }
            }
            out.push_str(&format!(
                "\nBundled crates ({}): {}\n",
                BUNDLED_CRATES.len(),
                BUNDLED_CRATES.join(", ")
            ));
            out.push_str("Tip: Run `boiler docs <query>` to filter with examples.\n");
            out
        }
        Some(raw_q) => {
            let q = raw_q.to_ascii_lowercase();
            let (matching_entries, unknown) = search_entries(&q);

            let matching_crates: Vec<&&str> = BUNDLED_CRATES
                .iter()
                .filter(|c| c.to_ascii_lowercase().contains(&q))
                .collect();

            let command = command_help(&q);
            if matching_entries.is_empty() && matching_crates.is_empty() && command.is_none() {
                return format!(
                    "No prelude docs or bundled crates matched `{raw_q}`.\n\
                     Run `boiler docs` to view all categories and the {} bundled crates.\n",
                    BUNDLED_CRATES.len()
                );
            }

            let mut out = command.map_or(String::new(), |help| format!("{help}\n"));
            if !matching_entries.is_empty() {
                out.push_str(&format!("Matches for `{raw_q}`:\n"));
                for e in matching_entries {
                    out.push_str(&format!("\n[{}] {}\n", e.category, e.name));
                    out.push_str(&format!("  sig:     {}\n", e.signature));
                    out.push_str(&format!("  summary: {}\n", e.summary));
                    out.push_str(&format!("  example: {}\n", e.example));
                }
                if !unknown.is_empty() {
                    out.push_str(&format!("\n{}", not_found_line(&unknown)));
                }
            }
            if !matching_crates.is_empty() {
                let crate_names: Vec<&str> = matching_crates.into_iter().copied().collect();
                out.push_str(&format!(
                    "\nMatching crates ({}): {}\n",
                    crate_names.len(),
                    crate_names.join(", ")
                ));
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bundled_crate_count() {
        assert_eq!(BUNDLED_CRATES.len(), 74);
        assert_eq!(BUNDLED_HELPERS.len(), 202);
    }

    #[test]
    fn test_format_docs_overview_and_filter() {
        let all = format_docs(None);
        assert!(all.contains("File, Repo & Mmap"));
        assert!(all.contains("Structured Data"));
        assert!(all.contains("HTTP & HTML"));
        assert!(all.contains("SQLite"));
        assert!(all.contains("Archives & Compression"));
        assert!(all.contains("Crypto, Diff & Utilities"));
        assert!(all.contains("Parallelism, Collections & State"));
        assert!(all.contains("Office, PDF & Docs"));
        assert!(all.contains("Images, QR, Cron & Tables"));
        assert!(all.contains("Bundled crates (74)"));

        let yaml = format_docs(Some("yaml"));
        assert!(yaml.contains("yaml_to_json"));
        assert!(yaml.contains("example:"));

        let xlsx = format_docs(Some("xlsx"));
        assert!(xlsx.contains("xlsx_rows"));

        let pdf = format_docs(Some("pdf"));
        assert!(pdf.contains("pdf_text"));

        let none = format_docs(Some("zzz_nonexistent"));
        assert!(none.contains("No prelude docs or bundled crates matched"));
    }

    #[test]
    fn test_format_docs_brief() {
        let gz = format_docs_brief("gzip");
        assert!(
            gz.starts_with("gzip_compress(data) -> Result<Vec<u8>>  // "),
            "{gz}"
        );
        assert!(gz.lines().all(|l| l.len() < 300), "{gz}");
        let html = format_docs_brief("html_attr_all");
        assert!(html.contains("html_attr(html, css, attr)"), "{html}");
        let pct = format_docs_brief("percentile");
        assert!(
            pct.contains("percentile(xs: &[f64], p)") && pct.contains("percentile(x, p)"),
            "{pct}"
        );
        assert!(format_docs_brief("fs:").starts_with("path=\"fs:"));
        assert!(format_docs_brief("pdf:").starts_with("path=\"pdf:"));
        assert!(format_docs_brief("sqlite").contains("crates: rusqlite"));
        let many = format_docs_brief("e");
        assert_eq!(many.lines().filter(|l| l.contains("  // ")).count(), 15);
        assert!(many.contains("more; narrow the query"));
        assert!(format_docs_brief("zzz_nonexistent").starts_with("No "));
    }

    #[test]
    fn test_docs_search_takes_words_and_prefers_whole_words() {
        let at = |text: &str, part: &str| {
            text.find(part)
                .unwrap_or_else(|| panic!("`{part}` is not in:\n{text}"))
        };
        // A whole word and not a part of one: "lock" is also in "blocking".
        let lock = format_docs_brief("lock");
        assert!(lock.starts_with("path=\"deps:"), "{lock}");
        assert!(!lock.contains("http_get_sync("), "{lock}");
        // In a name, a part counts too, after the whole word.
        let clip = format_docs_brief("text");
        assert!(
            at(&clip, "path=\"text:") < at(&clip, "write_text("),
            "{clip}"
        );
        // An agent describes what it needs and does not know the name: every word counts, in
        // any order and any place.
        for (query, entry) in [
            ("git file version", "git_show(rev, path)"),
            ("version file git", "git_show(rev, path)"),
            ("lock versions", "path=\"deps:"),
            ("review branch diff", "path=\"git:diff"),
            ("stage changes regex", "stage_hunks(path, pattern)"),
            ("join images", "img_tile("),
        ] {
            let brief = format_docs_brief(query);
            assert!(brief.contains(entry), "{query}:\n{brief}");
            let full = format_docs(Some(query));
            assert!(full.contains(entry), "{query}:\n{full}");
        }
        // The whole text of the query still wins over its words.
        let phrase = format_docs_brief("side by side");
        assert!(phrase.starts_with("img_tile("), "{phrase}");
        // Words of 1 or 2 letters carry no meaning: "a" is in every entry.
        let short = format_docs_brief("a file at a git version");
        assert!(short.contains("git_show(rev, path)"), "{short}");
        assert!(short.lines().count() < 6, "{short}");
        // Also when only one word of the query is left.
        let one = format_docs_brief("of screenshots");
        assert!(one.contains("img_diff("), "{one}");
        assert!(one.lines().count() <= 8, "{one}");
        // Not every word is known: the entries with the most of them, and no long list.
        let part = format_docs_brief("compare screenshots pixelwise");
        assert!(part.starts_with("img_diff("), "{part}");
        assert!(part.lines().count() <= 6, "{part}");
        // The answer names the unknown words, or the other entries look like the answer.
        assert!(part.ends_with("(no entry has: pixelwise)\n"), "{part}");
        let full = format_docs(Some("rename class in all files"));
        assert!(full.contains("\n(no entry has: rename)\n"), "{full}");
        // A guess at a name.
        let guess = format_docs_brief("read_xlsx");
        assert!(guess.starts_with("xlsx_rows("), "{guess}");
        assert!(format_docs_brief("zzz_nonexistent qqq_nowhere").starts_with("No "));
        assert!(format_docs(Some("zzz_nonexistent qqq_nowhere")).contains("No prelude docs"));
    }

    #[test]
    fn test_docs_search_answers_everyday_questions() {
        // People and agents ask in their own words. Each line has a question and the entries that
        // answer it.
        let names = |e: &'static DocEntry| e.name.trim_end_matches(" (SQL)").split(" / ");
        let mut missed = String::new();
        for line in include_str!("../tests/search_questions.txt").lines() {
            let (question, answers) = line.split_once(" = ").unwrap();
            for answer in answers.split(' ') {
                let known = DOC_ENTRIES.iter().flat_map(names).any(|n| n == answer);
                assert!(known, "`{answer}` is no entry: {line}");
            }
            let (hits, _) = search_entries(question);
            assert!(hits.len() <= 8 || !question.contains(' '), "{question}");
            let first: Vec<&str> = hits.into_iter().take(5).flat_map(names).collect();
            if !answers.split(' ').any(|a| first.contains(&a)) {
                missed += &format!("\n{line}\n  found: {}", first.join(", "));
            }
        }
        assert!(
            missed.is_empty(),
            "no answer in the first 5 entries. Use the words of the question in the summary, or add the new answer:{missed}"
        );
        let mut seen = HashSet::new();
        for group in SAME_MEANING {
            assert!(!search_words(group).0.is_empty(), "no entry has: {group}");
            for word in group.split(' ') {
                assert!(seen.insert(stem(word)), "`{word}` is in two groups");
            }
        }
    }
}
