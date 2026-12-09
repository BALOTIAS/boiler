#!/usr/bin/env boiler
let manifest_xml = r#"
<project>
  <name>billing-api</name>
  <dependency>sqlparser</dependency>
  <dependency>tokio</dependency>
</project>
"#;
let deps = xml_texts(manifest_xml, "dependency")?;

let before = "workers=2\ntimeout=15s\n";
let after = "workers=8\ntimeout=15s\n";
let diff = diff_text(before, after);

let hdr = b64_encode(br#"{"alg":"HS256","typ":"JWT"}"#).replace('=', "");
let pay = b64_encode(br#"{"sub":"agent_01","scope":"project"}"#).replace('=', "");
let (_h, claims) = jwt_decode(&format!("{hdr}.{pay}.sig"))?;

let compressed = zstd_compress(diff.as_bytes())?;
let restored = String::from_utf8(zstd_decompress(&compressed)?)?;

println!("XML dependencies: {deps:?}");
println!("JWT subject: {}", claims.str_at("sub"));
println!("BLAKE3(diff): {}", &blake3_hex(restored.as_bytes())[..16]);
println!("Diff bytes raw={} zstd={}", diff.len(), compressed.len());
