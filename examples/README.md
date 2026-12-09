# Boiler (`boiler`) Examples

Self-contained examples showcasing Boiler's **57 precompiled crates**, **89 prelude helpers**, **Toolbelt v2**, and **Crate Packs (`boiler pack`)**. Run any `.rs` file directly via shebang (`#!/usr/bin/env boiler`) or `boiler <file>`:

| Example | What it demonstrates | Command |
| :--- | :--- | :--- |
| [01_excel_decimal_invoice.rs](01_excel_decimal_invoice.rs) | Excel `.xlsx` read/write (`calamine` / `rust_xlsxwriter`), exact `Decimal` math (`rust_decimal`), Windows-1252 decoding (`encoding_rs`), tables | `boiler examples/01_excel_decimal_invoice.rs` |
| [02_image_markdown_qr_zip.rs](02_image_markdown_qr_zip.rs) | Image creation & resize (`image`), Markdown HTML (`pulldown-cmark`), SVG QR (`qrcode`), ZIP archives (`zip`) | `boiler examples/02_image_markdown_qr_zip.rs` |
| [03_jinja2_toml_json5.rs](03_jinja2_toml_json5.rs) | Jinja2 templates (`minijinja`), comment-preserving TOML edits (`toml_edit`), JSON5 parsing (`json5`) | `boiler examples/03_jinja2_toml_json5.rs` |
| [04_html_sqlite_query.rs](04_html_sqlite_query.rs) | CSS HTML extraction (`scraper`) + in-memory SQLite (`rusqlite`) + `print_table` | `boiler examples/04_html_sqlite_query.rs` |
| [05_logs_simd_cidr_tz.rs](05_logs_simd_cidr_tz.rs) | SIMD multi-pattern scan (`aho-corasick` + `memchr`), IPv4 CIDR checks (`ipnet`), IANA timezones (`chrono-tz`), `cron` | `boiler examples/05_logs_simd_cidr_tz.rs` |
| [06_xml_diff_jwt_zstd.rs](06_xml_diff_jwt_zstd.rs) | DOM XML (`roxmltree`), unified diff (`similar`), JWT decode, `blake3`, `zstd` | `boiler examples/06_xml_diff_jwt_zstd.rs` |
| [07_toolbelt_and_pack.sh](07_toolbelt_and_pack.sh) | Project helper pack (`boiler pack add`), `--pack` / `// boiler:pack` activation, `boiler tool save/search/run` | `bash examples/07_toolbelt_and_pack.sh` |
| [08_local_llm_triage.rs](08_local_llm_triage.rs) | Parallel `rayon` log dedup + optional `local_llm()` bridge | `boiler examples/08_local_llm_triage.rs` |
