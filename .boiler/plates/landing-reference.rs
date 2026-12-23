// Writes the command and helper sections of landing/index.html from `boiler docs --json`.
// With `--check` it writes nothing and fails when the page is out of date.
let check = env::args().any(|a| a == "--check");
let docs: Value = serde_json::from_str(&sh("./target/release/boiler docs --json")?)?;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Plain text for the page: code words in <code>, no dashes (a rule of `bundle-landing`).
fn prose(s: &str) -> Result<String> {
    let code = regex_cached(
        r"(^|[\s(])(--?[A-Za-z][\w-]*(?:=\w+)?|[A-Za-z_][\w.:]*\(\)|[\w.*]*\w(?:[@:_][\w.*]+)+(?:=\w+)?|(?:fs|text|lines|symbols|imports|deps|schema|pdf|docx|pptx|logs|env|git):\w*)",
    )?;
    let dash = regex_cached(r"\s+[-\x{2013}\x{2014}]+\s+")?;
    let mut out = String::new();
    for (i, part) in s.split('`').enumerate() {
        if i % 2 == 1 {
            out += &format!("<code>{}</code>", esc(part));
            continue;
        }
        let mut last = 0;
        let mut plain = |t: &str| esc(&dash.replace_all(t, ", ")).replace(['-', '\u{2013}', '\u{2014}', '\u{b7}'], " ");
        for c in code.captures_iter(part) {
            let word = c.get(2).unwrap();
            let text = word.as_str().trim_end_matches('.');
            out += &plain(&part[last..word.start()]);
            out += &format!("<code>{}</code>", esc(text));
            last = word.start() + text.len();
        }
        out += &plain(&part[last..]);
    }
    Ok(out)
}

fn params(rows: &[(String, String)]) -> Result<String> {
    let mut out = String::from("                <dl class=\"param-list\">\n");
    for (name, text) in rows {
        out += &format!(
            "                  <div><dt><code>{}</code></dt><dd>{}</dd></div>\n",
            if name.starts_with('-') { esc(name).replace(", ", "</code> <code>") } else { esc(name) },
            prose(text)?
        );
    }
    Ok(out + "                </dl>\n")
}

fn item(id: &str, open: bool, name: &str, short: &str, body: &str) -> String {
    let open = if open { " open" } else { "" };
    format!(
        "            <details class=\"ref-item\" id=\"{id}\"{open}>\n              <summary>{name}<span class=\"ref-sum\">{short}</span><span class=\"drawer-plus\" aria-hidden=\"true\">+</span></summary>\n              <div class=\"ref-body\">\n{body}              </div>\n            </details>\n"
    )
}

let rows_of = |category: &str| -> Vec<(String, String)> {
    docs.arr_at("entries")
        .iter()
        .filter(|e| e.str_at("category") == category)
        .map(|e| (e.str_at("signature").to_string(), e.str_at("summary").to_string()))
        .collect()
};
let env_category = "Environment Variables";

// Commands
let mut commands = String::new();
let mut group = String::new();
for c in docs.arr_at("commands") {
    if c.str_at("group") != group {
        if !group.is_empty() {
            commands += "          </div>\n";
        }
        group = c.str_at("group").to_string();
        commands += &format!("          <h3 class=\"ref-group\">{}</h3>\n          <div class=\"ref-list\">\n", prose(&group)?);
    }
    let name = c.str_at("name");
    let (short, rest) = c.str_at("summary").split_once(". ").unwrap_or((c.str_at("summary"), ""));
    let usage: Vec<String> = c
        .arr_at("usage")
        .iter()
        .filter_map(|u| u.as_str())
        .map(|u| esc(&format!("boiler {u}")))
        .collect();
    let mut body = String::new();
    if !rest.is_empty() {
        body += &format!("                <p>{}</p>\n", prose(rest)?);
    }
    body += &format!("                <pre class=\"code-block\"><code data-lang=\"sh\">{}</code></pre>\n", usage.join("\n"));
    let rows: Vec<(String, String)> = c
        .arr_at("params")
        .iter()
        .map(|p| (p.str_at("flag").to_string(), p.str_at("text").to_string()))
        .collect();
    if !rows.is_empty() {
        body += &params(&rows)?;
    }
    body += &format!(
        "                <p class=\"ref-label\">Example</p>\n                <pre class=\"code-block\"><code data-lang=\"sh\">{}</code></pre>\n",
        esc(c.str_at("example"))
    );
    commands += &item(
        &format!("cmd-{name}"),
        name == "run",
        &format!("<code>{name}</code>"),
        &prose(short.trim_end_matches('.'))?,
        &body,
    );
}
commands += &item(
    "cmd-env",
    false,
    "<strong>Environment variables</strong>",
    "Settings for every command",
    &params(&rows_of(env_category))?,
);
commands += "          </div>\n";

// Helpers: the name and what it does, for readers who do not write Rust. Signatures and examples
// are in `boiler docs` and the repository.
const HELPERS: &str = r#"
# Files and folders | Find, read, write and change files
read | Reads a text file.
read_lines | Reads a text file as a list of lines.
read_bytes | Reads a file that is not text.
read_text_auto | Reads a text file and finds out its encoding, for example from old Windows programs.
decode_bytes | Turns bytes into text with an encoding you name.
mmap_file | Opens a very large file without copying it into memory.
write | Writes a file and creates missing folders.
write_text | Writes a text file and creates missing folders.
write_lines | Writes a list of lines to a file.
append | Adds text to the end of a file.
edit_file | Replaces exact pieces of text in a file. If one piece does not fit, nothing changes.
replace_once | Replaces a piece of text that must occur exactly once.
with_temp_file | Gives you a private temporary file and deletes it afterwards.
glob_files | Finds files by a name pattern.
files | Finds files by a name pattern and skips what git ignores.
walk_files | Lists all files under a folder, filtered by ending.
show_lines | Prints chosen line ranges of several files, with line numbers.
line_refs | Finds every file and line that a text names, and shows what stands there now.
check_quotes | Makes sure that each quoted text stands in its file once and on the right line.
walk_repo | Lists the files of a repository and skips what git ignores.
rel_path | Gives the path from one folder to another.
grep | Finds the lines of a file that match a pattern.
around | Shows the text next to each match, for minified files with very long lines.
par_read_files | Reads many files at once, on all processor cores.
# JSON, YAML, TOML and CSV | Read, change and check data files
json_file | Reads a JSON file.
json_str | Reads JSON from text.
write_json | Writes data as a readable JSON file.
json_edit | Changes a JSON file and keeps its order and indentation.
json_set | Sets one value deep inside JSON data.
json_path | Finds values inside JSON data with a search path.
json_patch_diff | Lists the changes between two JSON values.
json_patch_apply | Applies such a list of changes.
json_schema_validate | Checks JSON data against a schema and lists the errors.
json_stream_file | Reads a file with several JSON values one after the other.
json_stream_str | Does the same for text.
jsonl_file | Reads a file with one JSON value per line.
json5_file | Reads JSON with comments and extra commas.
json5_str | Does the same for text.
summarize_json | Shows the structure of large JSON data in a few lines.
ValExt | Short ways to take texts, numbers and lists out of JSON data.
yaml_file | Reads a YAML file.
yaml_str | Reads YAML from text.
yaml_to_json | Turns YAML into JSON data.
toml_file | Reads a TOML file.
toml_str | Reads TOML from text.
toml_set | Changes one value in TOML and keeps the comments.
dotenv_file | Reads the settings of an env file.
csv_rows | Reads CSV text as rows, also with a semicolon or a tab as the separator.
csv_records | Reads CSV text as records named after the header row, and keeps the values of a row that is too long.
xml_texts | Takes the text out of all XML elements with a given name.
# Excel, Word, PowerPoint and PDF | Read office files without an office program
xlsx_sheets | Lists the sheets of a workbook.
xlsx_rows | Reads the rows of a sheet.
xlsx_write | Writes a new workbook.
xlsx_write_values | Writes a new workbook with text, numbers and true or false in the cells.
docx_text | Reads the text of a Word file.
pptx_slides | Reads slides with their text and speaker notes.
pptx_text | Reads only the text of all slides.
pptx_notes | Reads only the speaker notes.
pdf_text | Reads the text of a PDF.
pdf_pages | Counts the pages of a PDF.
# SQL on your data | Load files as tables and ask questions
mem_sql_load_file | Loads a file as a table, whatever its format.
mem_sql_load_csv | Loads a CSV file as a table, and warns when rows have too many values.
mem_sql_load_jsonl | Loads a JSONL file as a table.
mem_sql_load_xlsx | Loads an Excel sheet as a table.
mem_sql_query | Answers a question in SQL.
mem_sql_exec | Runs SQL that changes tables.
sqlite_open | Opens or creates a SQLite database file.
sqlite_memory | Creates a temporary SQLite database in memory.
# Keep values between runs | Remember results for the next script
store | Saves a value on disk for later runs.
load | Reads a saved value.
mem_set | Keeps a value in memory for this session.
mem_get | Reads it back.
mem_bytes_set | Keeps raw bytes in memory for this session.
mem_bytes_get | Reads them back.
mem_mmap | Reads large kept bytes without copying them.
mem_keys | Lists everything kept in this session.
mem_rm | Deletes one kept value.
mem_clear | Deletes all kept values and tables.
# Run other programs | Start commands, run checks, use Python
sh | Runs a shell command and returns its output.
sh_lines | Does the same and returns a list of lines.
sh_strict | Runs a shell command and fails if any part of it fails.
mutate | Breaks your code on purpose, one change at a time, to show whether your tests notice it. It puts the code back each time.
checks | Runs several checks, shows the result of each, and fails if one failed.
cmd | Runs a program without a shell.
cmd_status | Runs a program and returns its exit code, output and errors.
cmd_compact | Runs a program and removes the noise from its output.
shell_quote | Makes a text safe to use in a shell command.
args | Gives the arguments the script was started with.
env_var | Reads an environment variable.
read_stdin | Reads what was piped into the script.
py_run | Runs Python code, with packages if you need them.
py_json | Sends JSON data to Python and gets JSON back.
run_async | Runs several waiting tasks side by side.
# Git and code | Look at changes, history and source files
git_status | Shows what changed in the working copy.
git_diff_files | Lists changed files with added and removed lines.
git_log | Lists commits.
git_blame_lines | Shows who last changed each line.
git_hot_files | Finds the files that change most often.
changed_lines | Tells which lines of a file you changed.
only_changed_lines | Keeps only the linter messages about lines you changed.
git_show | Reads a file as it was in an earlier version.
stage_hunks | Puts only the changes you choose into the next commit.
stage_text | Puts a prepared version of a file into the next commit.
new_findings | Shows linter messages that were not there in an earlier version.
resolve_conflicts | Resolves all merge conflicts of a file by your rule.
code_symbols | Lists the functions and types of source files across common languages, with their enclosing type.
code_imports | Lists what source files import, including imports that span several lines.
code_outline | Gives a short overview of the source files in a folder.
code_find_refs | Finds where a name is used, and ignores comments and texts.
read_symbol | Reads only the lines of one function or type from a source file.
repo_overview | Summarizes a project folder with its manifests, stack, scripts and git state.
diff_text | Compares two texts line by line.
json_diff | Lists what differs between two JSON values, path by path.
diff_dirs | Compares two folders and lists the added, removed and changed files.
diff | Short name for the same comparison.
# Web and network | Fetch pages, call services, test servers
http_get | Fetches a web address as text.
http_get_json | Fetches JSON from a web address.
http_post_json | Sends JSON to a web address and returns the answer.
http_get_sync | Fetches text without async code.
http_get_json_sync | Fetches JSON without async code.
fetch_md | Fetches a web page as clean Markdown.
html_to_md | Turns HTML into clean Markdown.
html_select | Takes text out of HTML with a CSS selector.
html_select_attr | Takes links or other attributes out of HTML.
html_tables | Takes all tables out of HTML.
http_bench | Measures how fast a server answers under load.
port_open | Checks whether a port accepts connections.
dns_lookup | Finds the addresses of a host name.
url_encode | Makes a text safe to use in a web address.
url_decode | Turns it back into normal text.
ip_in_cidr | Checks whether an address belongs to a network range.
# Logs, secrets and privacy | Read server logs and hide sensitive text
parse_log_line | Splits a log line into time, level, path and other fields.
scan_secrets | Finds leaked keys and tokens in a file or folder.
redact_secrets | Hides keys and tokens in a text.
redact_pii | Hides email addresses, card numbers and other personal data.
jwt_decode | Shows what a login token contains. It does not check the signature.
x509_inspect_pem | Shows owner, issuer and expiry date of a certificate.
# Text and patterns | Search, compare and shape text
clip | Shortens a text to a length you choose.
regex_cached | Searches with a pattern and keeps it ready for the next use.
fancy_regex_cached | Does the same for patterns that look ahead or behind.
multi_match_counts | Counts many words in a text in one pass.
par_count_regex_matches | Counts matches in many files, on all processor cores.
fuzzy_score | Tells how similar two texts are.
strip_accents | Removes accents from letters.
graphemes | Splits text into the characters a reader sees.
render_template | Fills values into a text template.
md_to_html | Turns Markdown into HTML.
# Numbers, dates and lists | Count, calculate and sort
counter | Counts how often each value occurs.
top_n | Gives the most frequent values.
mean_std | Calculates the mean and the standard deviation.
percentile | Calculates a percentile, such as the median.
percentile_nearest | Does the same and always returns a value from your data.
dec | Calculates with exact decimals, for example for money.
parse_tz | Reads a time zone name such as Europe/Berlin.
cron_next | Lists the next times a cron schedule runs.
rand_range | Picks a random whole number in a range.
rand_f64 | Picks a random number between 0 and 1.
uuid_v4 | Creates a random unique ID.
uuid_v7 | Creates a unique ID that sorts by time.
Itertools | Extra tools for lists, such as group, sort and join.
AHashMap | A fast lookup table.
AHashSet | A fast set of unique values.
IndexMap | A lookup table that keeps its order.
IndexSet | A set that keeps its order.
# Tables, charts and images | Show results and change pictures
format_table | Lines up rows as a readable table.
print_table | Prints such a table.
table | Short name for the same.
svg_bar_chart | Draws a bar chart.
svg_line_chart | Draws a line chart.
qr_svg | Creates a QR code as an image.
qr_text | Shows a QR code in the terminal.
img_info | Reads the size and format of an image.
img_resize | Changes the size of an image.
img_convert | Changes the format of an image.
img_diff | Counts the pixels that differ between two images, such as two screenshots.
img_tile | Joins images into one grid image, for a side by side view.
# Archives and checksums | Pack, unpack and compare files
zip_list | Lists the files in a ZIP archive.
zip_read_entry | Reads one file from a ZIP archive.
gzip_compress | Packs data with gzip.
gzip_decompress | Unpacks gzip data.
zstd_compress | Packs data with Zstandard.
zstd_decompress | Unpacks Zstandard data.
brotli_compress | Packs data with Brotli.
brotli_decompress | Unpacks Brotli data.
par_gzip_sizes | Shows how small many files get with gzip.
sha256_hex | Creates a SHA 256 checksum.
blake3_hex | Creates a BLAKE3 checksum, which is faster.
md5_hex | Creates an MD5 checksum for older systems.
crc32_u32 | Creates a CRC32 checksum.
fnv1a_hex | Creates a short, fast checksum that is not for security.
hmac_sha256_hex | Signs a message with a secret, as webhooks do.
hex_encode | Writes bytes as hex text.
hex_decode | Turns hex text back into bytes.
b64_encode | Writes bytes as Base64 text.
b64_decode | Turns Base64 text back into bytes.
# AI models and other tools | Use a local model or another MCP server
local_llm | Asks an AI model that runs on your machine.
local_llm_with | Does the same with a model and instructions you name.
local_llm_opts | Sends a prompt to a local AI model with custom settings such as temperature, timeout and no thinking mode.
mcp_servers | Lists the other MCP servers you connected.
mcp_tools | Lists the tools of those servers.
mcp_call | Calls one of those tools and returns data.
mcp_call_text | Calls one of those tools and returns text.
"#;
let mut helpers = String::from("          <div class=\"ref-list\">\n");
let mut documented: Vec<&str> = Vec::new();
for (i, topic) in HELPERS.split("\n# ").skip(1).enumerate() {
    let mut lines = topic.lines().filter_map(|l| l.split_once(" | "));
    let (title, about) = lines.next().context("topic without a title")?;
    let rows: Vec<(String, String)> = lines.map(|(n, text)| (n.to_string(), text.to_string())).collect();
    documented.extend(topic.lines().skip(1).filter_map(|l| l.split_once(" | ")).map(|(n, _)| n));
    helpers += &item(&format!("helpers-{}", i + 1), false, &format!("<strong>{title}</strong>"), about, &params(&rows)?);
}
helpers += "          </div>\n";
let mut known: Vec<&str> = docs.arr_at("helpers").iter().filter_map(|h| h.as_str()).collect();
known.sort_unstable();
documented.sort_unstable();
if known != documented {
    let missing: Vec<_> = known.iter().filter(|n| !documented.contains(n)).collect();
    let extra: Vec<_> = documented.iter().filter(|n| !known.contains(n)).collect();
    bail!("HELPERS in .boiler/plates/landing-reference.rs: each helper needs exactly one line; missing {missing:?}, unknown {extra:?}");
}

// The same lists for landing/llms.txt, one line each.
let mut commands_md = String::new();
for c in docs.arr_at("commands") {
    commands_md += &format!("- `boiler {}`: {}\n", c.str_at("name"), c.str_at("summary"));
}
let mut helpers_md = String::new();
for line in HELPERS.trim().lines() {
    let (name, text) = line.split_once(" | ").with_context(|| format!("no ` | ` in `{line}`"))?;
    helpers_md += &match name.strip_prefix("# ") {
        Some(topic) => format!("{}### {topic}\n\n", if helpers_md.is_empty() { "" } else { "\n" }),
        None => format!("- `{name}`: {text}\n"),
    };
}

let mut stale = false;
for (path, commands, helpers) in [
    ("landing/index.html", &commands, &helpers),
    ("landing/llms.txt", &commands_md, &helpers_md),
] {
    let old = read(path)?;
    let mut page = old.clone();
    for (name, text) in [("commands", commands), ("helpers", helpers)] {
        let start = format!("<!-- {name}:start -->\n");
        let a = page.find(&start).with_context(|| format!("{path}: no {start}"))? + start.len();
        let marker = page.find(&format!("<!-- {name}:end -->")).with_context(|| format!("{path}: no end of {name}"))?;
        let b = page[..marker].rfind('\n').map_or(0, |i| i + 1);
        page.replace_range(a..b, text);
    }
    for (word, list) in [("commands", docs.arr_at("commands")), ("helpers", docs.arr_at("helpers"))] {
        let re = regex_cached(&format!(r"\b\d+ {word}\b"))?;
        page = re.replace_all(&page, format!("{} {word}", list.len())).into_owned();
    }
    if page == old {
        println!("ok=true {path} is up to date");
    } else if check {
        eprintln!("{path} is out of date");
        stale = true;
    } else {
        write(path, &page)?;
        println!("ok=true wrote {path}");
    }
}
if stale {
    bail!("run `./target/release/boiler plate landing-reference`");
}
