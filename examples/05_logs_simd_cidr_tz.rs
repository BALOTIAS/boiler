#!/usr/bin/env boiler
let logs = "\
2026-12-04T12:00:00Z ip=10.24.0.9 ERR db timeout on /checkout
2026-12-04T12:00:05Z ip=203.0.113.42 WARN slow query on /search
2026-12-04T12:00:11Z ip=10.24.0.15 ERR upstream 502 on /checkout
";

let counts = multi_match_counts(logs, &["ERR", "WARN", "/checkout"])?;
let first_timeout = memchr::memmem::find(logs.as_bytes(), b"timeout");
let is_internal = ip_in_cidr("10.24.0.9", "10.0.0.0/8")?;

let tz = parse_tz("Europe/Berlin")?;
let utc_ts = chrono::DateTime::parse_from_rfc3339("2026-12-04T12:00:00Z")?.with_timezone(&Utc);
let berlin_ts = utc_ts.with_timezone(&tz);
let next_runs = cron_next("0 */15 * * * *", 2)?;

println!("SIMD pattern counts: {counts:?}");
println!("timeout byte offset: {first_timeout:?}");
println!("10.24.0.9 in 10.0.0.0/8: {is_internal}");
println!("UTC {utc_ts} -> Berlin {berlin_ts}");
println!("Next 2 cron ticks: {} | {}", next_runs[0], next_runs[1]);
