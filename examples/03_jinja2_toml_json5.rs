#!/usr/bin/env boiler
let ts_cfg = r#"
{
  // Allow comments and trailing commas cleanly
  compilerOptions: {
    target: "ES2023",
    strict: true,
  },
}
"#;
let parsed = json5_str(ts_cfg)?;

let controller = render_template(
    "class {{ name }}Controller {\n{% for m in methods %}  {{ m }}() {}\n{% endfor %}}",
    &json!({
        "name": parsed["compilerOptions"].str_at("target"),
        "methods": ["index", "show", "store"],
    }),
)?;

let raw_toml = "# Generated service manifest\n[package]\nname = \"billing\"\nversion = \"0.1.0\"\n";
let mut doc = raw_toml.parse::<toml_edit::DocumentMut>()?;
doc["package"]["version"] = toml_edit::value("0.2.0");

println!("--- Generated snippet ---\n{controller}");
println!("--- Comment-preserved TOML ---\n{}", doc.to_string().trim_end());
