#!/usr/bin/env boiler
let log_chunk = "\
ERROR db connection refused host=10.0.1.5
ERROR db connection refused host=10.0.1.8
WARN retry budget 80% used
ERROR redis READONLY replica
";

// Pre-filter and deduplicate noisy errors natively in parallel before hitting an LLM
let error_lines: Vec<String> = log_chunk
    .par_lines()
    .filter(|l| l.starts_with("ERROR"))
    .map(|l| l.split(" host=").next().unwrap_or(l).to_string())
    .collect();

let unique: Vec<&String> = error_lines.iter().unique().collect();
let prompt = format!("Summarize root causes in 2 bullets:\n{unique:?}");

if env_var("BOILER_LOCAL_LLM_URL").is_some() {
    let summary = local_llm(&prompt)?;
    println!("{summary}");
} else {
    println!("Set BOILER_LOCAL_LLM_URL (e.g. http://127.0.0.1:1234/v1/chat/completions) & BOILER_LOCAL_LLM_MODEL to summarize via local LLM.");
    println!("Filtered prompt ready ({} unique errors):\n{prompt}", unique.len());
}
