#!/usr/bin/env boiler
let tmp = std::env::temp_dir().join(format!("boiler_ex1_{}.xlsx", std::process::id()));

let invoice_rows = vec![
    vec!["Item".into(), "Qty".into(), "UnitPrice".into()],
    vec!["API Audit".into(), "2".into(), "149.95".into()],
    vec!["Log Forensics".into(), "3".into(), "19.99".into()],
    vec!["CLI Pack".into(), "1".into(), "0.10".into()],
];
xlsx_write(&tmp, "Invoice", &invoice_rows)?;

let read_back = xlsx_rows(&tmp, "Invoice")?;
let mut grand_total = Decimal::ZERO;
let mut report = Vec::new();

for row in read_back.iter().skip(1) {
    let qty = dec(&row[1])?;
    let unit = dec(&row[2])?;
    let line_total = qty * unit;
    grand_total += line_total;
    report.push(vec![
        row[0].clone(),
        qty.to_string(),
        format!("${unit}"),
        format!("${line_total}"),
    ]);
}

let legacy_note = decode_bytes(b"Caf\xE9 & Bakery client", "windows-1252")?;
let _ = fs::remove_file(&tmp);

println!("Client: {legacy_note}");
print_table(&["Item", "Qty", "Unit", "Total"], &report);
println!("Exact Decimal Grand Total: ${grand_total}");
