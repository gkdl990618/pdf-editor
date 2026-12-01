//! Small helpers for building PDF content streams and form XObjects.

use crate::geom::Matrix;
use crate::util::{fmt, name, rect_obj};
use anyhow::Result;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

#[derive(Default, Clone)]
pub struct Content {
    pub s: String,
}

const K: f32 = 0.552_284_8;

impl Content {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn op(&mut self, s: &str) -> &mut Self {
        self.s.push_str(s);
        self.s.push('\n');
        self
    }
    pub fn q(&mut self) -> &mut Self {
        self.op("q")
    }
    pub fn qq(&mut self) -> &mut Self {
        self.op("Q")
    }
    pub fn cm(&mut self, m: &Matrix) -> &mut Self {
        let s = format!("{} {} {} {} {} {} cm", fmt(m[0]), fmt(m[1]), fmt(m[2]), fmt(m[3]), fmt(m[4]), fmt(m[5]));
        self.op(&s)
    }
    pub fn fill_color(&mut self, c: [f32; 3]) -> &mut Self {
        let s = format!("{} {} {} rg", fmt(c[0]), fmt(c[1]), fmt(c[2]));
        self.op(&s)
    }
    pub fn stroke_color(&mut self, c: [f32; 3]) -> &mut Self {
        let s = format!("{} {} {} RG", fmt(c[0]), fmt(c[1]), fmt(c[2]));
        self.op(&s)
    }
    pub fn line_width(&mut self, w: f32) -> &mut Self {
        let s = format!("{} w", fmt(w));
        self.op(&s)
    }
    pub fn round_caps(&mut self) -> &mut Self {
        self.op("1 J 1 j")
    }
    pub fn dash(&mut self, on: f32, off: f32) -> &mut Self {
        let s = format!("[{} {}] 0 d", fmt(on), fmt(off));
        self.op(&s)
    }
    pub fn gs(&mut self, n: &str) -> &mut Self {
        let s = format!("/{n} gs");
        self.op(&s)
    }
    pub fn m(&mut self, x: f32, y: f32) -> &mut Self {
        let s = format!("{} {} m", fmt(x), fmt(y));
        self.op(&s)
    }
    pub fn l(&mut self, x: f32, y: f32) -> &mut Self {
        let s = format!("{} {} l", fmt(x), fmt(y));
        self.op(&s)
    }
    pub fn c(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) -> &mut Self {
        let s = format!("{} {} {} {} {} {} c", fmt(x1), fmt(y1), fmt(x2), fmt(y2), fmt(x3), fmt(y3));
        self.op(&s)
    }
    pub fn h(&mut self) -> &mut Self {
        self.op("h")
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) -> &mut Self {
        let s = format!("{} {} {} {} re", fmt(x), fmt(y), fmt(w), fmt(h));
        self.op(&s)
    }
    pub fn rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) -> &mut Self {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        if r <= 0.01 {
            return self.rect(x, y, w, h);
        }
        let k = r * K;
        self.m(x + r, y);
        self.l(x + w - r, y);
        self.c(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        self.l(x + w, y + h - r);
        self.c(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        self.l(x + r, y + h);
        self.c(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        self.l(x, y + r);
        self.c(x, y + r - k, x + r - k, y, x + r, y);
        self.h()
    }
    pub fn ellipse(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) -> &mut Self {
        let cx = (x0 + x1) / 2.0;
        let cy = (y0 + y1) / 2.0;
        let rx = (x1 - x0).abs() / 2.0;
        let ry = (y1 - y0).abs() / 2.0;
        let (kx, ky) = (rx * K, ry * K);
        self.m(cx + rx, cy);
        self.c(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
        self.c(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
        self.c(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
        self.c(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
        self.h()
    }
    pub fn polyline(&mut self, pts: &[[f32; 2]], close: bool) -> &mut Self {
        if let Some(p0) = pts.first() {
            self.m(p0[0], p0[1]);
            for p in &pts[1..] {
                self.l(p[0], p[1]);
            }
            if close {
                self.h();
            }
        }
        self
    }
    /// Smooth freehand stroke through the points (quadratic midpoint smoothing).
    pub fn smooth_path(&mut self, pts: &[[f32; 2]]) -> &mut Self {
        match pts.len() {
            0 => self,
            1 => {
                let p = pts[0];
                self.m(p[0], p[1]).l(p[0] + 0.01, p[1])
            }
            2 => self.m(pts[0][0], pts[0][1]).l(pts[1][0], pts[1][1]),
            _ => {
                self.m(pts[0][0], pts[0][1]);
                let mut prev = pts[0];
                for i in 1..pts.len() - 1 {
                    let p = pts[i];
                    let mid = [(p[0] + pts[i + 1][0]) / 2.0, (p[1] + pts[i + 1][1]) / 2.0];
                    // quadratic (prev->p->mid) converted to cubic
                    let start = if i == 1 { prev } else { [(prev[0] + p[0]) / 2.0, (prev[1] + p[1]) / 2.0] };
                    let c1 = [start[0] + 2.0 / 3.0 * (p[0] - start[0]), start[1] + 2.0 / 3.0 * (p[1] - start[1])];
                    let c2 = [mid[0] + 2.0 / 3.0 * (p[0] - mid[0]), mid[1] + 2.0 / 3.0 * (p[1] - mid[1])];
                    self.c(c1[0], c1[1], c2[0], c2[1], mid[0], mid[1]);
                    prev = p;
                }
                let last = pts[pts.len() - 1];
                self.l(last[0], last[1])
            }
        }
    }
    pub fn stroke(&mut self) -> &mut Self {
        self.op("S")
    }
    pub fn fill(&mut self) -> &mut Self {
        self.op("f")
    }
    pub fn fill_stroke(&mut self) -> &mut Self {
        self.op("B")
    }
    pub fn do_xobject(&mut self, n: &str) -> &mut Self {
        let s = format!("/{n} Do");
        self.op(&s)
    }
    pub fn bytes(&self) -> Vec<u8> {
        self.s.as_bytes().to_vec()
    }
}

/// Resources for a form XObject / appearance stream.
#[derive(Default)]
pub struct Res {
    pub ext_g: Vec<(String, Dictionary)>,
    pub fonts: Vec<(String, ObjectId)>,
    pub xobjects: Vec<(String, ObjectId)>,
}

impl Res {
    pub fn alpha(&mut self, stroke: f32, fill: f32, multiply: bool) -> String {
        let n = format!("GS{}", self.ext_g.len());
        let mut d = Dictionary::new();
        d.set("Type", name("ExtGState"));
        d.set("CA", Object::Real(stroke.clamp(0.0, 1.0)));
        d.set("ca", Object::Real(fill.clamp(0.0, 1.0)));
        if multiply {
            d.set("BM", name("Multiply"));
        }
        self.ext_g.push((n.clone(), d));
        n
    }
    pub fn to_dict(&self) -> Dictionary {
        let mut r = Dictionary::new();
        if !self.ext_g.is_empty() {
            let mut d = Dictionary::new();
            for (n, g) in &self.ext_g {
                d.set(n.as_bytes().to_vec(), Object::Dictionary(g.clone()));
            }
            r.set("ExtGState", d);
        }
        if !self.fonts.is_empty() {
            let mut d = Dictionary::new();
            for (n, id) in &self.fonts {
                d.set(n.as_bytes().to_vec(), *id);
            }
            r.set("Font", d);
        }
        if !self.xobjects.is_empty() {
            let mut d = Dictionary::new();
            for (n, id) in &self.xobjects {
                d.set(n.as_bytes().to_vec(), *id);
            }
            r.set("XObject", d);
        }
        r.set("ProcSet", Object::Array(vec![name("PDF"), name("Text"), name("ImageB"), name("ImageC")]));
        r
    }
}

pub fn flate(data: &[u8]) -> Vec<u8> {
    use flate2::write::ZlibEncoder;
    use std::io::Write;
    let mut e = ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

/// Stream compressed with FlateDecode.
pub fn flate_stream(mut dict: Dictionary, data: &[u8]) -> Stream {
    dict.set("Filter", name("FlateDecode"));
    Stream::new(dict, flate(data)).with_compression(false)
}

pub fn add_form(lo: &mut Document, bbox: [f32; 4], content: &Content, res: &Res, matrix: Option<Matrix>, extra: Option<Dictionary>) -> ObjectId {
    let mut d = Dictionary::new();
    d.set("Type", name("XObject"));
    d.set("Subtype", name("Form"));
    d.set("FormType", 1);
    d.set("BBox", rect_obj(bbox));
    if let Some(m) = matrix {
        d.set("Matrix", Object::Array(m.iter().map(|v| Object::Real(*v)).collect()));
    }
    d.set("Resources", res.to_dict());
    if let Some(e) = extra {
        for (k, v) in e.iter() {
            d.set(k.clone(), v.clone());
        }
    }
    lo.add_object(flate_stream(d, content.s.as_bytes()))
}

/// Read the full (decoded) content of a page as bytes.
pub fn page_content(lo: &Document, page_id: ObjectId) -> Vec<u8> {
    lo.get_page_content(page_id)
}

pub fn content_ids(lo: &Document, page_id: ObjectId) -> Result<Vec<Object>> {
    let page = crate::util::get_dict(lo, page_id)?;
    Ok(match page.get(b"Contents") {
        Ok(Object::Reference(id)) => match lo.get_object(*id) {
            Ok(Object::Array(a)) => a.clone(),
            _ => vec![Object::Reference(*id)],
        },
        Ok(Object::Array(a)) => a.clone(),
        _ => Vec::new(),
    })
}

pub fn set_contents(lo: &mut Document, page_id: ObjectId, items: Vec<Object>) -> Result<()> {
    let page = crate::util::get_dict_mut(lo, page_id)?;
    page.set("Contents", Object::Array(items));
    Ok(())
}

/// Wrap the existing page content in q/Q once so appended content starts from a clean state.
pub fn ensure_wrapped(lo: &mut Document, page_id: ObjectId) -> Result<()> {
    {
        let page = crate::util::get_dict(lo, page_id)?;
        if page.get(b"PEWrapped").is_ok() {
            return Ok(());
        }
    }
    let mut items = content_ids(lo, page_id)?;
    let mut qd = Dictionary::new();
    qd.set("PEWrap", true);
    let q = lo.add_object(Stream::new(qd.clone(), b"q\n".to_vec()));
    let qq = lo.add_object(Stream::new(qd, b"\nQ\n".to_vec()));
    items.insert(0, Object::Reference(q));
    items.push(Object::Reference(qq));
    set_contents(lo, page_id, items)?;
    crate::util::get_dict_mut(lo, page_id)?.set("PEWrapped", true);
    Ok(())
}

/// Get (creating if needed) a page's direct resources dictionary, resolving references.
pub fn page_resources_mut<'a>(lo: &'a mut Document, page_id: ObjectId) -> Result<&'a mut Dictionary> {
    let res_obj = crate::util::get_dict(lo, page_id)?.get(b"Resources").ok().cloned();
    let resolved = match res_obj {
        Some(Object::Reference(id)) => match lo.get_object(id) {
            Ok(Object::Dictionary(d)) => d.clone(),
            _ => Dictionary::new(),
        },
        Some(Object::Dictionary(d)) => d,
        _ => Dictionary::new(),
    };
    // Copy-on-write: resources may be shared between pages, so give this page its own copy.
    let page = crate::util::get_dict_mut(lo, page_id)?;
    page.set("Resources", resolved);
    match page.get_mut(b"Resources")? {
        Object::Dictionary(d) => Ok(d),
        _ => unreachable!(),
    }
}

/// Add an XObject to a page's resources under `res_name`.
pub fn add_page_xobject(lo: &mut Document, page_id: ObjectId, res_name: &str, xobj: ObjectId) -> Result<()> {
    let xdict_obj = {
        let res = page_resources_mut(lo, page_id)?;
        res.get(b"XObject").ok().cloned()
    };
    let mut xd = match xdict_obj {
        Some(Object::Reference(id)) => match lo.get_object(id) {
            Ok(Object::Dictionary(d)) => d.clone(),
            _ => Dictionary::new(),
        },
        Some(Object::Dictionary(d)) => d,
        _ => Dictionary::new(),
    };
    xd.set(res_name.as_bytes().to_vec(), xobj);
    let res = page_resources_mut(lo, page_id)?;
    res.set("XObject", xd);
    Ok(())
}

pub fn remove_page_xobject(lo: &mut Document, page_id: ObjectId, res_name: &str) -> Result<()> {
    let xdict_obj = {
        let res = page_resources_mut(lo, page_id)?;
        res.get(b"XObject").ok().cloned()
    };
    let mut xd = match xdict_obj {
        Some(Object::Reference(id)) => match lo.get_object(id) {
            Ok(Object::Dictionary(d)) => d.clone(),
            _ => return Ok(()),
        },
        Some(Object::Dictionary(d)) => d,
        _ => return Ok(()),
    };
    xd.remove(res_name.as_bytes());
    let res = page_resources_mut(lo, page_id)?;
    res.set("XObject", xd);
    Ok(())
}
