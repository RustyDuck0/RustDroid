use rustdroid_firmware::{catalog, download::Downloader};
use std::{fs, path::Path, sync::atomic::AtomicBool};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let device = args
        .first()
        .ok_or("usage: rustdroid-firmware <device, e.g. iPhone14,7> [download-dir]")?;
    let found = catalog::fetch(device)?;
    if found.is_empty() {
        println!("no firmware listed for {device}");
    }
    for fw in found {
        println!(
            "{} ({}) size={:?}\n{}",
            fw.version,
            fw.build,
            catalog::remote_size(&fw.url),
            fw.url
        );
        if let Some(dir) = args.get(1) {
            fs::create_dir_all(dir)?;
            let dest = Path::new(dir).join(format!("{}_{}.ipsw", fw.device, fw.build));
            let mut last = 0u64;
            Downloader::new()?.download(
                &fw.url,
                &fw.sha1,
                &dest,
                &AtomicBool::new(false),
                &mut |p| {
                    if p.done.abs_diff(last) > 50_000_000 {
                        last = p.done;
                        let eta = p.total.saturating_sub(p.done) as f64 / p.bytes_per_sec.max(1.0);
                        eprintln!(
                            "{}/{} bytes, {:.1} MB/s, {eta:.0}s left",
                            p.done,
                            p.total,
                            p.bytes_per_sec / 1e6
                        );
                    }
                },
            )?;
            println!("verified: {}", dest.display());
        }
    }
    Ok(())
}
