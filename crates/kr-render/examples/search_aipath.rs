use kr_rho::Vfs;
fn main(){
    let vfs=Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    let b=vfs.read("KartRider/track/village_C110/track.1s").unwrap();
    println!("track.1s {} bytes", b.len());
    for kw in ["aipath","AiPath","AIPath","ai_path","path"] {
        let a: Vec<u8> = kw.as_bytes().to_vec();
        let u: Vec<u8> = kw.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        println!("{kw}: ascii {} u16 {}", b.windows(a.len()).filter(|w| *w==a).count(), b.windows(u.len()).filter(|w| *w==u).count());
    }
    std::fs::write("/tmp/vc110_track.1s",&b).unwrap();
}
