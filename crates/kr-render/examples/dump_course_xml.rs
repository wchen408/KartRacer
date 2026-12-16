use kr_rho::{ReObject, ReObjectKind, Vfs};
use kr_rho::reobject::ReXmlNode;
fn find<'a>(n: &'a ReXmlNode, name: &str) -> Option<&'a ReXmlNode> {
    if n.name.eq_ignore_ascii_case(name) { return Some(n); }
    for c in &n.children { if let Some(x) = find(c, name) { return Some(x); } }
    None
}
fn walk(n: &ReXmlNode, d: usize, out: &mut String) {
    out.push_str(&"  ".repeat(d));
    out.push_str(&format!("<{}", n.name));
    for (k,v) in &n.attrs { out.push_str(&format!(" {k}={v:?}")); }
    out.push_str(">\n");
    for c in &n.children { walk(c, d+1, out); }
}
fn visit(o: &ReObject, out: &mut Vec<String>) {
    match &o.kind {
        ReObjectKind::TrackObject { extra_xml: Some(x), .. } => { if let Some(c) = find(x, "course") { let mut s=String::new(); walk(c,0,&mut s); out.push(s); } }
        ReObjectKind::TrackContainer { objects, scene, .. } => { visit(scene, out); for c in objects { visit(c, out); } }
        _ => {}
    }
}
fn main(){
    let vfs=Vfs::open_data_dir(kr_rho::default_data_dir()).expect("vfs");
    let b=vfs.read("KartRider/track/village_C110/track.1s").unwrap();
    let root=kr_rho::parse_reobject(&b).unwrap();
    let mut out=Vec::new(); visit(&root,&mut out);
    for s in &out { println!("{}", s); }
    println!("count {}", out.len());
}
