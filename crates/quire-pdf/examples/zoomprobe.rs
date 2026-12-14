use quire_pdf::{PdfDoc, TileRect};
fn rss_mb() -> f64 {
    let out =
        std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap_or(0.0) / 1024.0
}
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let d = PdfDoc::open(std::path::Path::new(&path)).unwrap();
    for scale in [2.0, 8.0, 16.0, 24.0, 32.0, 40.0] {
        objc2::rc::autoreleasepool(|_| {
            let t = std::time::Instant::now();
            let r = d.render_tile(0, scale, &TileRect { x: 0, y: 0, w: 1024, h: 1024 });
            println!(
                "scale {scale}: ok={} {:.0} ms rss={:.0} MB",
                r.is_ok(),
                t.elapsed().as_secs_f64() * 1000.0,
                rss_mb()
            );
        });
    }
}
