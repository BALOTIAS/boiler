#!/usr/bin/env boiler
let dir = std::env::temp_dir().join(format!("boiler_ex2_{}", std::process::id()));
fs::create_dir_all(&dir)?;

let src_png = dir.join("badge.png");
let thumb_png = dir.join("thumb.png");
let bundle_zip = dir.join("bundle.zip");

let img = image::RgbaImage::from_fn(64, 64, |x, y| {
    if (x + y) % 2 == 0 {
        image::Rgba([225, 92, 48, 255])
    } else {
        image::Rgba([250, 249, 246, 255])
    }
});
img.save(&src_png)?;
img_resize(&src_png, &thumb_png, 24, 24)?;
let (w, h, fmt) = img_info(&thumb_png)?;

let html = md_to_html("# Release Kit\n\n- Bundled SVG QR\n- Resized PNG badge\n");
let qr = qr_svg("https://boiler.sh")?;

{
    let file = fs::File::create(&bundle_zip)?;
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    zw.start_file("notes.html", opts)?;
    zw.write_all(html.as_bytes())?;
    zw.start_file("qr.svg", opts)?;
    zw.write_all(qr.as_bytes())?;
    zw.start_file("thumb.png", opts)?;
    zw.write_all(&read_bytes(&thumb_png)?)?;
    zw.finish()?;
}

let entries = zip_list(&bundle_zip)?;
let qr_back = zip_read_entry(&bundle_zip, "qr.svg")?;
let _ = fs::remove_dir_all(&dir);

println!("Thumbnail: {w}x{h} ({fmt})");
println!("ZIP entries: {entries:?}");
println!("QR SVG bytes: {}", qr_back.len());
