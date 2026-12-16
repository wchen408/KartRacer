use kr_rho::Vfs;
fn main(){
    let vfs=Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    for p in vfs.packs(){
        if p.meta.file_name.to_lowercase().contains("village_c110") {
            println!("== {} ==", p.meta.file_name);
            let mut v: Vec<String> = p.archive.files().map(|f| f.rel_path.clone()).collect(); v.sort();
            for f in &v { println!("  {f}"); }
        }
    }
}
