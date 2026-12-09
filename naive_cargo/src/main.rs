#![allow(unused_imports, dead_code, unused_variables)]
use anyhow::{Context, Result};
use rayon::prelude::*;
use regex::Regex;
use serde_json::{self, json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

trait ValExt {
    fn str_at(&self, key: &str) -> &str;
    fn has_str_in(&self, key: &str, pred: impl Fn(&str) -> bool) -> bool;
}
impl ValExt for Value {
    fn str_at(&self, key: &str) -> &str {
        self.get(key).and_then(|v| v.as_str()).unwrap_or("")
    }
    fn has_str_in(&self, key: &str, pred: impl Fn(&str) -> bool) -> bool {
        self.get(key).and_then(|v| v.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
            .iter().any(|v| v.as_str().map(&pred).unwrap_or(false))
    }
}
fn read(path: impl AsRef<Path>) -> Result<String> {
    let p = path.as_ref();
    fs::read_to_string(p).with_context(|| format!("failed to read {}", p.display()))
}
fn json_file(path: impl AsRef<Path>) -> Result<Value> {
    Ok(serde_json::from_str(&read(path)?)?)
}
fn write_lines(path: impl AsRef<Path>, lines: &[String]) -> Result<()> {
    let file = fs::File::create(path.as_ref())?;
    let mut writer = BufWriter::new(file);
    for line in lines {
        writer.write_all(line.as_bytes())?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    Ok(())
}
fn top_n<K: Ord + Clone>(map: HashMap<K, usize>, n: usize) -> Vec<(K, usize)> {
    let mut vec: Vec<(K, usize)> = map.into_iter().collect();
    vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if n > 0 && vec.len() > n { vec.truncate(n); }
    vec
}
fn walk_files(dir: impl AsRef<Path>, exts: &[&str]) -> Vec<PathBuf> {
    WalkDir::new(dir.as_ref())
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            exts.iter().any(|ext| name.ends_with(ext))
        })
        .collect()
}
fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

// bench_18_True
fn main() -> Result<()> {
let data = read("bench/fixtures/users.jsonl")?;
let lines: Vec<&str> = data.lines().collect();
let results: Vec<(String, u64)> = lines
    .par_iter()
    .map(|line| {
        let mut obj: Value = serde_json::from_str(line).unwrap();
        let eh = fnv1a_hex(obj.str_at("email"));
        let ph = fnv1a_hex(obj.str_at("phone"));
        let masked = match obj.str_at("name").chars().next() {
            Some(c) => format!("{c}***"),
            None => "***".to_string(),
        };
        obj["email"] = json!(eh);
        obj["phone"] = json!(ph);
        obj["name"] = json!(masked);
        let cs = u64::from_str_radix(&eh, 16).unwrap_or(0);
        (serde_json::to_string(&obj).unwrap(), cs)
    })
    .collect();

let rows: Vec<String> = results.iter().map(|(s, _)| s.clone()).collect();
let checksum: u64 = results.iter().map(|(_, cs)| *cs).fold(0, |a, b| a ^ b);
write_lines("/tmp/boiler_bench_out.jsonl", &rows)?;
println!("rows: {}\nchecksum: {checksum:016x}", rows.len());

Ok(())
}
