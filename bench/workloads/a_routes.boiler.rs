let routes = json_file("bench/fixtures/routes.json")?;
let mut counts: BTreeMap<String, usize> = BTreeMap::new();
for r in routes.as_array().unwrap() {
    if r.str_at("uri").starts_with("/api/")
        && r.has_str_in("middleware", |s| s == "auth" || s.starts_with("auth:"))
    {
        *counts.entry(r.str_at("method").to_string()).or_default() += 1;
    }
}
for (method, cnt) in &counts {
    println!("{method}: {cnt}");
}
