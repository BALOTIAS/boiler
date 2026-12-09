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
