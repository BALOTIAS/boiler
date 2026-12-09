let lang = json_file("bench/fixtures/monorepo/lang/en.json")?;
let keys: HashSet<String> = lang.as_object().unwrap().keys().cloned().collect();
let pat = Regex::new(r"(?:__|t)\('([^']+)'\)")?;
let used: HashSet<String> = walk_files("bench/fixtures/monorepo/src", &[".php", ".blade.php", ".vue", ".ts"])
    .par_iter()
    .flat_map_iter(|p| {
        read(p).ok().into_iter().flat_map(|t| {
            pat.captures_iter(&t).map(|c| c[1].to_string()).collect::<Vec<_>>()
        })
    })
    .collect();

let mut unused: Vec<_> = keys.difference(&used).cloned().collect();
unused.sort();
println!("unused_count: {}", unused.len());
for k in &unused { println!("{k}"); }
