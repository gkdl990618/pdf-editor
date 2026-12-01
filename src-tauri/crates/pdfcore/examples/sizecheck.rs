use lopdf::{Document, Object};
fn sums(d: &Document) -> (usize, usize, usize, usize) {
    let (mut s, mut n, mut un, mut unc) = (0, 0, 0, 0);
    for o in d.objects.values() {
        if let Object::Stream(st) = o { s += st.content.len(); n += 1; if st.dict.get(b"Filter").is_err() { un += 1; unc += st.content.len(); } }
    }
    (n, s, un, unc)
}
fn main() {
    let a = std::env::args().nth(1).unwrap();
    let b = std::env::args().nth(2).unwrap();
    let da = Document::load(&a).unwrap();
    let db = Document::load(&b).unwrap();
    println!("A objs {} streams/total/uncompressed {:?}", da.objects.len(), sums(&da));
    println!("B objs {} streams/total/uncompressed {:?}", db.objects.len(), sums(&db));
    // biggest differences by stream type
    let mut big: Vec<(usize, String)> = db.objects.iter().filter_map(|(id, o)| if let Object::Stream(st) = o { Some((st.content.len(), format!("{:?} {:?} {:?}", id, st.dict.get(b"Subtype").ok().and_then(|x| x.as_name().ok()).map(|n| String::from_utf8_lossy(n).into_owned()), st.dict.get(b"Filter").ok()))) } else { None }).collect();
    big.sort_by(|x, y| y.0.cmp(&x.0));
    for b in big.iter().take(5) { println!("B big {:?}", b); }
    let mut biga: Vec<(usize, String)> = da.objects.iter().filter_map(|(id, o)| if let Object::Stream(st) = o { Some((st.content.len(), format!("{:?} {:?} {:?}", id, st.dict.get(b"Subtype").ok().and_then(|x| x.as_name().ok()).map(|n| String::from_utf8_lossy(n).into_owned()), st.dict.get(b"Filter").ok()))) } else { None }).collect();
    biga.sort_by(|x, y| y.0.cmp(&x.0));
    for b in biga.iter().take(5) { println!("A big {:?}", b); }
}
