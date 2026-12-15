let cli = args();
let landing_dir = PathBuf::from("landing");
let out_path = PathBuf::from(
    cli.first()
        .map(String::as_str)
        .unwrap_or(".boiler_cache/boiler_landing_bundle.html"),
);

let index_path = landing_dir.join("index.html");
let css_path = landing_dir.join("styles.css");
let js_path = landing_dir.join("app.js");
let svg_path = landing_dir.join("assets/logo.svg");

let index_html = read(&index_path)?;
let styles_css = read(&css_path)?;
let app_js = read(&js_path)?;
let logo_svg = read(&svg_path)?;

let doc = scraper::Html::parse_document(&index_html);

// Check 1: Zero external CDN/network assets in CSS/JS or HTML asset tags; validate external <a href>
let url_re = regex_cached(r#"https?://[^\s"'<>)]+"#)?;
let mut bad_urls = Vec::new();
for (label, content) in [("landing/styles.css", &styles_css), ("landing/app.js", &app_js)] {
    for m in url_re.find_iter(content) {
        let u = m.as_str();
        if u != "http://www.w3.org/2000/svg" {
            bad_urls.push(format!("{label}: {u}"));
        }
    }
}

for (sel_str, attr) in [
    ("script[src]", "src"),
    ("link[href]", "href"),
    ("img[src]", "src"),
    ("source[src]", "src"),
    ("iframe[src]", "src"),
    ("video[src]", "src"),
    ("audio[src]", "src"),
] {
    let sel = scraper::Selector::parse(sel_str).map_err(|e| anyhow!("{e:?}"))?;
    for el in doc.select(&sel) {
        let val = el.value().attr(attr).unwrap_or("");
        if val.starts_with("http://") || val.starts_with("https://") {
            bad_urls.push(format!("external asset {sel_str}: {val}"));
        }
    }
}

let a_sel = scraper::Selector::parse("a[href]").map_err(|e| anyhow!("{e:?}"))?;
let mut external_link_count = 0usize;
for el in doc.select(&a_sel) {
    let href = el.value().attr("href").unwrap_or("");
    if href.starts_with("http://") {
        bad_urls.push(format!("insecure http link forbidden: {href}"));
    } else if href.starts_with("https://") {
        external_link_count += 1;
        let rel = el.value().attr("rel").unwrap_or("");
        if !rel.contains("noopener") || !rel.contains("noreferrer") {
            bad_urls.push(format!("external link missing noopener noreferrer: {href}"));
        }
    }
}

if !bad_urls.is_empty() {
    bail!("URL guardrail failure: {:?}", bad_urls);
}

// Check 2: Zero unintended dashes, middle dots, or bullets in visible HTML prose & title
let mut slop_hits = Vec::new();
let mut stack = vec![(doc.tree.root(), false)];
while let Some((node, skip)) = stack.pop() {
    let mut next_skip = skip;
    match node.value() {
        scraper::Node::Element(el) => {
            if matches!(el.name(), "code" | "pre" | "script" | "style" | "svg") {
                next_skip = true;
            }
        }
        scraper::Node::Text(txt) if !skip => {
            let s: &str = txt.as_ref();
            if s.contains('-')
                || s.contains('\u{2013}')
                || s.contains('\u{2014}')
                || s.contains('\u{00B7}')
                || s.contains('\u{2022}')
            {
                let compact: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
                slop_hits.push(compact.chars().take(100).collect::<String>());
            }
        }
        _ => {}
    }
    let children: Vec<_> = node.children().collect();
    for child in children.into_iter().rev() {
        stack.push((child, next_skip));
    }
}
if !slop_hits.is_empty() {
    bail!("unintended prose dash/dot/bullet found: {:?}", slop_hits);
}

// Check 3: Validate Modern Web Guidance tab/panel aria-labelledby and [popovertarget] wiring
let id_sel = scraper::Selector::parse("[id]").map_err(|e| anyhow!("{e:?}"))?;
let tab_sel = scraper::Selector::parse("[role=\"tab\"]").map_err(|e| anyhow!("{e:?}"))?;
let panel_sel = scraper::Selector::parse("[role=\"tabpanel\"]").map_err(|e| anyhow!("{e:?}"))?;
let pop_sel = scraper::Selector::parse("[popovertarget]").map_err(|e| anyhow!("{e:?}"))?;

let all_ids: AHashSet<String> = doc
    .select(&id_sel)
    .filter_map(|el| el.value().id().map(str::to_string))
    .collect();
let tab_ids: AHashSet<String> = doc
    .select(&tab_sel)
    .filter_map(|el| el.value().id().map(str::to_string))
    .collect();

let mut panel_count = 0usize;
for el in doc.select(&panel_sel) {
    panel_count += 1;
    let owner = el.value().attr("aria-labelledby").unwrap_or("");
    if !tab_ids.contains(owner) {
        bail!("tabpanel aria-labelledby=\"{owner}\" has no matching [role=\"tab\"] id");
    }
}
if tab_ids.is_empty() || tab_ids.len() != panel_count {
    bail!(
        "tab/tabpanel mismatch: {} tabs vs {} panels",
        tab_ids.len(),
        panel_count
    );
}
let mut popover_count = 0usize;
for el in doc.select(&pop_sel) {
    popover_count += 1;
    let target = el.value().attr("popovertarget").unwrap_or("");
    if !all_ids.contains(target) {
        bail!("popovertarget=\"{target}\" has no matching element id");
    }
}

// Bundle self-contained HTML
let svg_trimmed = logo_svg.trim();
let mut encoded_svg = String::with_capacity(svg_trimmed.len() * 2);
for &b in svg_trimmed.as_bytes() {
    if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~' | b'/') {
        encoded_svg.push(b as char);
    } else {
        encoded_svg.push_str(&format!("%{b:02X}"));
    }
}

let icon_target = "<link rel=\"icon\" type=\"image/svg+xml\" href=\"assets/logo.svg\">";
let css_target = "<link rel=\"stylesheet\" href=\"styles.css\">";
let js_target = "<script src=\"app.js\"></script>";

for (name, needle) in [
    ("icon link", icon_target),
    ("stylesheet link", css_target),
    ("script tag", js_target),
] {
    if !index_html.contains(needle) {
        bail!("missing expected {name} placeholder `{needle}` in landing/index.html");
    }
}

let icon_repl = format!(
    "<link rel=\"icon\" type=\"image/svg+xml\" href=\"data:image/svg+xml,{encoded_svg}\">"
);
let bundled = index_html
    .replacen(icon_target, &icon_repl, 1)
    .replacen(css_target, &format!("<style>\n{styles_css}\n</style>"), 1)
    .replacen(js_target, &format!("<script>\n{app_js}\n</script>"), 1);

write(&out_path, &bundled)?;

let summary = json!({
    "ok": true,
    "out_path": out_path.display().to_string(),
    "bytes": bundled.len(),
    "tabs": tab_ids.len(),
    "panels": panel_count,
    "popovers": popover_count,
    "external_asset_urls": 0,
    "external_links": external_link_count,
    "prose_dashes_or_dots": 0
});
println!("{}", serde_json::to_string_pretty(&summary)?);
// Last line on its own, so `| tail -1` shows the result.
println!(
    "ok=true external_asset_urls=0 prose_dashes_or_dots=0 bytes={} out={}",
    bundled.len(),
    out_path.display()
);
