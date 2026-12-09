#!/usr/bin/env boiler
let page = r#"
<html><body>
  <nav>
    <a href="/api/users" data-team="core">Users</a>
    <a href="/api/orders" data-team="billing">Orders</a>
    <a href="/api/invoices" data-team="billing">Invoices</a>
  </nav>
</body></html>
"#;

let labels = html_select(page, "nav a")?;
let hrefs = html_select_attr(page, "nav a", "href")?;
let teams = html_select_attr(page, "nav a", "data-team")?;

let conn = sqlite_memory()?;
conn.execute_batch(
    "CREATE TABLE routes (label TEXT NOT NULL, path TEXT NOT NULL, team TEXT NOT NULL);",
)?;
for ((label, path), team) in labels.iter().zip(hrefs.iter()).zip(teams.iter()) {
    conn.execute(
        "INSERT INTO routes (label, path, team) VALUES (?1, ?2, ?3)",
        [label, path, team],
    )?;
}

let mut stmt = conn.prepare(
    "SELECT team, COUNT(*) AS total FROM routes GROUP BY team ORDER BY total DESC, team ASC",
)?;
let rows: Vec<Vec<String>> = stmt
    .query_map([], |r| {
        let team: String = r.get(0)?;
        let count: i64 = r.get(1)?;
        Ok(vec![team, count.to_string()])
    })?
    .collect::<rusqlite::Result<_>>()?;

print_table(&["Team", "Routes"], &rows);
