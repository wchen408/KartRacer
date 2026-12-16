use kr_rho::Vfs;
fn main(){
    let vfs=Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    for p in vfs.packs(){
        for f in p.archive.files(){
            let l=f.rel_path.to_lowercase();
            if (l.contains("license")||l.contains("school")||l.contains("exam")||l.contains("mission")) && !l.ends_with(".png")&&!l.ends_with(".jpg")&&!l.ends_with(".tga") {
                println!("{} :: {}", p.meta.file_name, f.rel_path);
            }
        }
    }
}
