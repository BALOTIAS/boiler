let data = read("bench/fixtures/laravel.log")?;
let (total, routes, excs) = data
    .par_lines()
    .filter(|l| {
        (l.starts_with("[2026-12-03 14:0")
            || l.starts_with("[2026-12-03 14:1")
            || l.starts_with("[2026-12-03 14:2"))
            && l.contains("production.ERROR:")
            && (l.contains("status=500 ") || l.contains("status=502 "))
    })
    .fold(
        || (0usize, HashMap::<String, usize>::new(), HashMap::<String, usize>::new()),
        |mut acc, l| {
            acc.0 += 1;
            if let Some(r) = l.split("route=").nth(1).and_then(|s| s.split_whitespace().next()) {
                *acc.1.entry(r.to_string()).or_default() += 1;
            }
            if let Some(e) = l.split("exception=").nth(1).and_then(|s| s.split_whitespace().next()) {
                *acc.2.entry(e.to_string()).or_default() += 1;
            }
            acc
        },
    )
    .reduce(
        || (0, HashMap::new(), HashMap::new()),
        |mut a, b| {
            a.0 += b.0;
            for (k, v) in b.1 { *a.1.entry(k).or_default() += v; }
            for (k, v) in b.2 { *a.2.entry(k).or_default() += v; }
            a
        },
    );

println!("total_errors: {total}");
for (r, c) in top_n(routes, 5) { println!("route {r}: {c}"); }
for (e, c) in top_n(excs, 0) { println!("exc {e}: {c}"); }
