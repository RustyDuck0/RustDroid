
use rustdroid_firmware::{catalog, download::Downloader, ipsw};
use std::{fs, path::Path, sync::atomic::AtomicBool};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        Some("inspect") => inspect_command(&args[1..]),
        Some("download") => download_command(&args[1..]),
        _ => {
            print_usage();
            Ok(())
        }
    }
}

fn inspect_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let path = args
        .first()
        .ok_or("usage: rustdroid-firmware inspect <file.ipsw>")?;

    let info = ipsw::inspect_ipsw(path)?;

    println!("IPSW information");
    println!("----------------");
    println!("iOS version    : {}", info.product_version);
    println!("Build          : {}", info.build_version);
    println!("Product types  : {}", info.product_types.join(", "));
    println!("Device classes : {}", info.device_classes.join(", "));
    println!("Chip IDs       : {}", info.chip_ids.join(", "));
    println!("Board IDs      : {}", info.board_ids.join(", "));
    println!("Identities     : {}", info.identity_count);
    println!("Components     : {}", info.component_count);

    Ok(())
}

fn download_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let device = args
        .first()
        .ok_or("usage: rustdroid-firmware download <device> [download-dir]")?;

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

            let dest = Path::new(dir)
                .join(format!("{}_{}.ipsw", fw.device, fw.build));

            let mut last = 0u64;

            Downloader::new()?.download(
                &fw.url,
                &fw.sha1,
                &dest,
                &AtomicBool::new(false),
                &mut |p| {
                    if p.done.abs_diff(last) > 50_000_000 {
                        last = p.done;

                        let eta = p.total.saturating_sub(p.done) as f64
                            / p.bytes_per_sec.max(1.0);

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

fn print_usage() {
    println!("RustDroid Firmware CLI");
    println!();
    println!("Commands:");
    println!("  download <device> [download-dir]");
    println!("  inspect <file.ipsw>");
    println!();
    println!("Examples:");
    println!("  rustdroid-firmware download iPhone14,7 ./firmware");
    println!("  rustdroid-firmware inspect ./firmware/example.ipsw");
}
