use std::collections::BTreeMap;
use std::env;
use std::path::PathBuf;
use std::process;
use std::time::Instant;

use kr_rho::{BinXmlNode, Vfs};

fn main() {
    let data_dir = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from("/Users/t/.gemini/antigravity/scratch/KartRider-Native/data")
        });

    let t0 = Instant::now();
    let vfs = match Vfs::open_data_dir(&data_dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("failed to open {}: {e}", data_dir.display());
            process::exit(1);
        }
    };
    let mount_ms = t0.elapsed().as_millis();

    let mut total_files: usize = 0;
    let mut total_bytes: u64 = 0;
    let mut ext_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut errors: Vec<String> = Vec::new();

    for pack in vfs.packs() {
        for entry in pack.archive.files() {
            match pack.archive.read_entry(entry) {
                Ok(bytes) => {
                    if bytes.len() != entry.size as usize {
                        errors.push(format!(
                            "{}:{}: size {} != {}",
                            pack.meta.file_name,
                            entry.rel_path,
                            bytes.len(),
                            entry.size
                        ));
                    } else if entry.ext.eq_ignore_ascii_case("png")
                        && !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                    {
                        errors.push(format!(
                            "{}:{}: invalid PNG signature",
                            pack.meta.file_name, entry.rel_path
                        ));
                    } else if entry.ext.eq_ignore_ascii_case("bml") {
                        if let Err(e) = BinXmlNode::parse(&bytes) {
                            errors.push(format!(
                                "{}:{}: BinXml parse error: {e}",
                                pack.meta.file_name, entry.rel_path
                            ));
                        }
                    }
                    *ext_counts.entry(entry.ext.to_ascii_lowercase()).or_default() += 1;
                    total_bytes += entry.size as u64;
                    total_files += 1;
                }
                Err(e) => {
                    errors.push(format!(
                        "{}:{}: {e}",
                        pack.meta.file_name, entry.rel_path
                    ));
                }
            }
        }
    }

    let elapsed_s = t0.elapsed().as_secs_f64();
    println!(
        "kr-asset-audit: packs={} mounted_in={}ms total_files={} total_mib={:.2} elapsed={:.2}s errors={}",
        vfs.packs().len(),
        mount_ms,
        total_files,
        (total_bytes as f64) / (1024.0 * 1024.0),
        elapsed_s,
        errors.len()
    );
    for (ext, count) in &ext_counts {
        println!("  ext .{ext:6}: {count}");
    }
    for err in errors.iter().take(20) {
        eprintln!("ERROR: {err}");
    }
    if !errors.is_empty() {
        process::exit(1);
    }
}
