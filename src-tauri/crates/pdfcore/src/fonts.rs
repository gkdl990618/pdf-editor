//! System fonts (every font installed in Windows) + subset embedding as Type0/CID fonts.

use crate::content::{flate_stream, Content};
use crate::util::{fmt, name, random_tag};
use anyhow::{anyhow, Result};
use fontdb::{Database, Family, Query, Source, Style, Weight};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use subsetter::GlyphRemapper;

struct FontStore {
    db: Database,
    files: HashMap<String, Arc<Vec<u8>>>,
}

static STORE: OnceLock<Mutex<FontStore>> = OnceLock::new();

fn store() -> &'static Mutex<FontStore> {
    STORE.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        Mutex::new(FontStore { db, files: HashMap::new() })
    })
}

/// Start loading the font list in the background (it takes a moment on Windows).
pub fn warm_up() {
    std::thread::spawn(|| {
        let _ = store();
    });
}

#[derive(Serialize, Clone, Debug)]
pub struct FontFamilyInfo {
    /// Name used to select the font (English / primary family name)
    pub name: String,
    /// Localized (Korean) family name, if the font has one
    pub local: Option<String>,
    pub bold: bool,
    pub italic: bool,
}

fn is_korean(lang: fontdb::Language) -> bool {
    matches!(lang, fontdb::Language::Korean_Korea)
}

pub fn list_families() -> Vec<FontFamilyInfo> {
    let st = store().lock().unwrap();
    let mut map: BTreeMap<String, FontFamilyInfo> = BTreeMap::new();
    for f in st.db.faces() {
        let Some((primary, _)) = f.families.iter().find(|(_, l)| matches!(l, fontdb::Language::English_UnitedStates)).or(f.families.first()) else {
            continue;
        };
        if primary.starts_with('.') || primary.is_empty() {
            continue;
        }
        let local = f.families.iter().find(|(_, l)| is_korean(*l)).map(|(n, _)| n.clone()).filter(|n| n != primary);
        let e = map.entry(primary.clone()).or_insert(FontFamilyInfo { name: primary.clone(), local: None, bold: false, italic: false });
        if e.local.is_none() {
            e.local = local;
        }
        if f.weight.0 >= 600 {
            e.bold = true;
        }
        if f.style != Style::Normal {
            e.italic = true;
        }
    }
    let mut v: Vec<FontFamilyInfo> = map.into_values().collect();
    let is_hangul = |s: &str| s.chars().next().map(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c)).unwrap_or(false);
    v.sort_by(|a, b| {
        let an = a.local.clone().unwrap_or_else(|| a.name.clone());
        let bn = b.local.clone().unwrap_or_else(|| b.name.clone());
        (!is_hangul(&an), an.to_lowercase()).cmp(&(!is_hangul(&bn), bn.to_lowercase()))
    });
    v
}

#[derive(Clone)]
pub struct FaceData {
    pub data: Arc<Vec<u8>>,
    pub index: u32,
    pub ps_name: String,
    pub synthetic_bold: bool,
    pub synthetic_italic: bool,
    pub key: String,
}

fn load_source(st: &mut FontStore, src: &Source) -> Option<Arc<Vec<u8>>> {
    match src {
        Source::File(p) => {
            let k = p.to_string_lossy().into_owned();
            if let Some(d) = st.files.get(&k) {
                return Some(d.clone());
            }
            let d = Arc::new(std::fs::read(p).ok()?);
            st.files.insert(k, d.clone());
            Some(d)
        }
        Source::Binary(b) => Some(Arc::new(b.as_ref().as_ref().to_vec())),
        Source::SharedFile(p, b) => {
            let k = p.to_string_lossy().into_owned();
            if let Some(d) = st.files.get(&k) {
                return Some(d.clone());
            }
            let d = Arc::new(b.as_ref().as_ref().to_vec());
            st.files.insert(k, d.clone());
            Some(d)
        }
    }
}

pub fn resolve(family: &str, bold: bool, italic: bool) -> Option<FaceData> {
    let mut st = store().lock().unwrap();
    let fam = [Family::Name(family)];
    let q = Query { families: &fam, weight: if bold { Weight::BOLD } else { Weight::NORMAL }, style: if italic { Style::Italic } else { Style::Normal }, ..Default::default() };
    let id = st.db.query(&q).or_else(|| {
        let lower = family.to_lowercase();
        st.db.faces().find(|f| f.families.iter().any(|(n, _)| n.to_lowercase() == lower)).map(|f| f.id)
    })?;
    let face = st.db.face(id)?.clone();
    // fontdb may answer with another family; make sure the family matches.
    let lower = family.to_lowercase();
    if !face.families.iter().any(|(n, _)| n.to_lowercase() == lower) {
        return None;
    }
    let data = load_source(&mut st, &face.source)?;
    Some(FaceData {
        key: format!("{}#{}#{}#{}", face.post_script_name, face.index, bold, italic),
        data,
        index: face.index,
        ps_name: face.post_script_name.clone(),
        synthetic_bold: bold && face.weight.0 < 600,
        synthetic_italic: italic && face.style == Style::Normal,
    })
}

pub fn family_exists(family: &str) -> bool {
    let st = store().lock().unwrap();
    let lower = family.to_lowercase();
    let found = st.db.faces().any(|f| f.families.iter().any(|(n, _)| n.to_lowercase() == lower));
    found
}

#[cfg(windows)]
pub const DEFAULT_FAMILY: &str = "Malgun Gothic";
#[cfg(not(windows))]
pub const DEFAULT_FAMILY: &str = "Noto Sans CJK KR";

#[cfg(windows)]
const FALLBACKS: &[&str] = &["Malgun Gothic", "Segoe UI", "Segoe UI Symbol", "Microsoft YaHei", "Yu Gothic", "Nirmala UI", "Segoe UI Emoji", "Arial"];
#[cfg(not(windows))]
const FALLBACKS: &[&str] = &["Noto Sans CJK KR", "DejaVu Sans", "Noto Sans", "Noto Sans Symbols", "Liberation Sans"];

/// A font being embedded: tracks used glyphs for subsetting.
pub struct EmbedFont {
    pub face: FaceData,
    remapper: GlyphRemapper,
    /// new gid -> (unicode text, advance in 1/1000 em)
    used: BTreeMap<u16, (String, f32)>,
    pub upem: f32,
    pub ascent: f32,
    pub descent: f32,
    pub cap_height: f32,
    pub bbox: [f32; 4],
    pub italic_angle: f32,
    pub is_cff: bool,
    cache: HashMap<char, Option<(u16, f32)>>,
}

impl EmbedFont {
    pub fn new(face: FaceData) -> Result<EmbedFont> {
        let f = ttf_parser::Face::parse(&face.data, face.index).map_err(|e| anyhow!("글꼴을 읽을 수 없음 ({}): {e}", face.ps_name))?;
        let upem = f.units_per_em() as f32;
        let s = 1000.0 / upem;
        let bb = f.global_bounding_box();
        let is_cff = f.tables().cff.is_some() || f.tables().cff2.is_some();
        let mut remapper = GlyphRemapper::new();
        remapper.remap(0);
        Ok(EmbedFont {
            ascent: f.ascender() as f32 * s,
            descent: f.descender() as f32 * s,
            cap_height: f.capital_height().map(|v| v as f32 * s).unwrap_or(f.ascender() as f32 * s * 0.7),
            bbox: [bb.x_min as f32 * s, bb.y_min as f32 * s, bb.x_max as f32 * s, bb.y_max as f32 * s],
            italic_angle: f.italic_angle(),
            upem,
            is_cff,
            face,
            remapper,
            used: BTreeMap::new(),
            cache: HashMap::new(),
        })
    }

    fn lookup(&mut self, c: char) -> Option<(u16, f32)> {
        if let Some(v) = self.cache.get(&c) {
            return *v;
        }
        let f = ttf_parser::Face::parse(&self.face.data, self.face.index).ok();
        let r = f.and_then(|f| {
            let gid = f.glyph_index(c)?;
            if gid.0 == 0 {
                return None;
            }
            let adv = f.glyph_hor_advance(gid).unwrap_or(0) as f32 * 1000.0 / f.units_per_em() as f32;
            Some((gid.0, adv))
        });
        self.cache.insert(c, r);
        r
    }

    pub fn has(&mut self, c: char) -> bool {
        self.lookup(c).is_some()
    }

    /// Advance (1/1000 em) without registering the glyph.
    pub fn advance(&mut self, c: char) -> Option<f32> {
        self.lookup(c).map(|v| v.1)
    }

    /// Register the glyph for `c`; returns (cid, advance).
    pub fn use_char(&mut self, c: char) -> (u16, f32) {
        match self.lookup(c) {
            Some((gid, adv)) => {
                let new = self.remapper.remap(gid);
                self.used.entry(new).or_insert_with(|| (c.to_string(), adv));
                (new, adv)
            }
            None => {
                let new = self.remapper.remap(0);
                (new, 500.0)
            }
        }
    }

    pub fn write(&self, lo: &mut Document) -> Result<ObjectId> {
        let sub = subsetter::subset(&self.face.data, self.face.index, &self.remapper).map_err(|e| anyhow!("글꼴 서브셋 생성 실패 ({}): {e:?}", self.face.ps_name))?;
        let ps: String = self.face.ps_name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        let ps = if ps.is_empty() { "Font".to_string() } else { ps };
        let base = format!("{}+{}", random_tag(), ps);
        let is_cff_out = sub.len() > 4 && &sub[0..4] == b"OTTO";
        let mut fdict = Dictionary::new();
        let file_key: &str;
        if is_cff_out || self.is_cff {
            fdict.set("Subtype", name("OpenType"));
            file_key = "FontFile3";
        } else {
            fdict.set("Length1", sub.len() as i64);
            file_key = "FontFile2";
        }
        let file_id = lo.add_object(flate_stream(fdict, &sub));
        let mut desc = Dictionary::new();
        desc.set("Type", name("FontDescriptor"));
        desc.set("FontName", name(&base));
        desc.set("Flags", 4);
        desc.set("FontBBox", Object::Array(self.bbox.iter().map(|v| Object::Integer(v.round() as i64)).collect()));
        desc.set("ItalicAngle", Object::Real(self.italic_angle));
        desc.set("Ascent", Object::Integer(self.ascent.round() as i64));
        desc.set("Descent", Object::Integer(self.descent.round() as i64));
        desc.set("CapHeight", Object::Integer(self.cap_height.round() as i64));
        desc.set("StemV", 80);
        desc.set(file_key, file_id);
        let desc_id = lo.add_object(desc);

        // W array: [c [w1 w2 ...]] for consecutive CIDs
        let mut w_arr: Vec<Object> = Vec::new();
        let mut run_start: Option<u16> = None;
        let mut run: Vec<Object> = Vec::new();
        let mut prev: Option<u16> = None;
        for (&cid, (_, adv)) in &self.used {
            if let Some(p) = prev {
                if cid != p + 1 {
                    w_arr.push(Object::Integer(run_start.unwrap() as i64));
                    w_arr.push(Object::Array(std::mem::take(&mut run)));
                    run_start = None;
                }
            }
            if run_start.is_none() {
                run_start = Some(cid);
            }
            run.push(Object::Integer(adv.round() as i64));
            prev = Some(cid);
        }
        if let Some(s) = run_start {
            w_arr.push(Object::Integer(s as i64));
            w_arr.push(Object::Array(run));
        }
        let mut sysinfo = Dictionary::new();
        sysinfo.set("Registry", Object::string_literal("Adobe"));
        sysinfo.set("Ordering", Object::string_literal("Identity"));
        sysinfo.set("Supplement", 0);
        let mut cid = Dictionary::new();
        cid.set("Type", name("Font"));
        cid.set("Subtype", name(if is_cff_out || self.is_cff { "CIDFontType0" } else { "CIDFontType2" }));
        cid.set("BaseFont", name(&base));
        cid.set("CIDSystemInfo", sysinfo);
        cid.set("FontDescriptor", desc_id);
        cid.set("DW", 1000);
        cid.set("W", Object::Array(w_arr));
        if !(is_cff_out || self.is_cff) {
            cid.set("CIDToGIDMap", name("Identity"));
        }
        let cid_id = lo.add_object(cid);

        let tu = lo.add_object(flate_stream(Dictionary::new(), self.to_unicode_cmap().as_bytes()));
        let mut t0 = Dictionary::new();
        t0.set("Type", name("Font"));
        t0.set("Subtype", name("Type0"));
        t0.set("BaseFont", name(&base));
        t0.set("Encoding", name("Identity-H"));
        t0.set("DescendantFonts", Object::Array(vec![Object::Reference(cid_id)]));
        t0.set("ToUnicode", tu);
        Ok(lo.add_object(t0))
    }

    fn to_unicode_cmap(&self) -> String {
        let mut s = String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
        let entries: Vec<(&u16, &(String, f32))> = self.used.iter().collect();
        for chunk in entries.chunks(100) {
            s.push_str(&format!("{} beginbfchar\n", chunk.len()));
            for (cid, (text, _)) in chunk {
                let hex: String = text.encode_utf16().map(|u| format!("{u:04X}")).collect();
                s.push_str(&format!("<{:04X}> <{}>\n", cid, hex));
            }
            s.push_str("endbfchar\n");
        }
        s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        s
    }
}

/// A glyph placed by the layout engine.
#[derive(Clone, Debug)]
pub struct Glyph {
    pub ch: char,
    pub font: usize,
    pub adv: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub glyphs: Vec<Glyph>,
    /// width in 1/1000 em (without trailing spaces)
    pub width: f32,
}

#[derive(Clone, Debug, serde::Deserialize, Serialize)]
pub struct TextStyle {
    #[serde(default = "default_family")]
    pub family: String,
    #[serde(default = "default_size")]
    pub size: f32,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default = "default_color")]
    pub color: String,
    /// "left" | "center" | "right"
    #[serde(default = "default_align")]
    pub align: String,
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    #[serde(default)]
    pub underline: bool,
}

fn default_family() -> String {
    DEFAULT_FAMILY.to_string()
}
fn default_size() -> f32 {
    12.0
}
fn default_color() -> String {
    "#000000".into()
}
fn default_align() -> String {
    "left".into()
}
fn default_line_height() -> f32 {
    1.25
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle { family: default_family(), size: 12.0, bold: false, italic: false, color: default_color(), align: default_align(), line_height: 1.25, underline: false }
    }
}

/// Fonts used by one appearance / content generation, with fallback handling.
#[derive(Default)]
pub struct FontSet {
    pub fonts: Vec<EmbedFont>,
    keys: HashMap<String, usize>,
    fallback_idx: Vec<usize>,
    fallbacks_loaded: bool,
}

impl FontSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&mut self, family: &str, bold: bool, italic: bool) -> Result<usize> {
        let face = resolve(family, bold, italic).or_else(|| resolve(DEFAULT_FAMILY, bold, italic)).or_else(|| FALLBACKS.iter().find_map(|f| resolve(f, bold, italic)));
        let face = face.ok_or_else(|| anyhow!("사용할 수 있는 글꼴이 없음: {family}"))?;
        if let Some(&i) = self.keys.get(&face.key) {
            return Ok(i);
        }
        let i = self.fonts.len();
        self.keys.insert(face.key.clone(), i);
        self.fonts.push(EmbedFont::new(face)?);
        Ok(i)
    }

    pub fn style_font(&mut self, st: &TextStyle) -> Result<usize> {
        self.get(&st.family, st.bold, st.italic)
    }

    fn load_fallbacks(&mut self) {
        if self.fallbacks_loaded {
            return;
        }
        self.fallbacks_loaded = true;
        for f in FALLBACKS {
            if let Some(face) = resolve(f, false, false) {
                if let Some(&i) = self.keys.get(&face.key) {
                    self.fallback_idx.push(i);
                    continue;
                }
                if let Ok(ef) = EmbedFont::new(face.clone()) {
                    let i = self.fonts.len();
                    self.keys.insert(face.key.clone(), i);
                    self.fonts.push(ef);
                    self.fallback_idx.push(i);
                }
            }
        }
    }

    /// Pick the font for each char (primary, else first fallback that has it).
    pub fn glyphs(&mut self, primary: usize, text: &str) -> Vec<Glyph> {
        let mut out = Vec::with_capacity(text.len());
        for ch in text.chars() {
            if ch == '\r' {
                continue;
            }
            let ch = if ch == '\t' { ' ' } else { ch };
            if let Some(adv) = self.fonts[primary].advance(ch) {
                out.push(Glyph { ch, font: primary, adv });
                continue;
            }
            if ch.is_whitespace() {
                out.push(Glyph { ch: ' ', font: primary, adv: 250.0 });
                continue;
            }
            self.load_fallbacks();
            let mut found = None;
            for &fi in &self.fallback_idx.clone() {
                if let Some(adv) = self.fonts[fi].advance(ch) {
                    found = Some((fi, adv));
                    break;
                }
            }
            let (font, adv) = found.unwrap_or((primary, 500.0));
            out.push(Glyph { ch, font, adv });
        }
        out
    }

    pub fn measure(&mut self, primary: usize, text: &str) -> f32 {
        self.glyphs(primary, text).iter().map(|g| g.adv).sum()
    }

    /// Break text into lines. `max_width` in 1/1000 em units (None = no wrapping).
    pub fn layout(&mut self, primary: usize, text: &str, max_width: Option<f32>) -> Vec<Line> {
        let mut lines = Vec::new();
        for para in text.split('\n') {
            let gl = self.glyphs(primary, para);
            if gl.is_empty() {
                lines.push(Line::default());
                continue;
            }
            let Some(maxw) = max_width else {
                let width = trimmed_width(&gl);
                lines.push(Line { glyphs: gl, width });
                continue;
            };
            let mut cur: Vec<Glyph> = Vec::new();
            let mut cur_w = 0.0f32;
            let mut last_break: Option<usize> = None; // index in cur after which we may break
            for g in gl {
                let is_space = g.ch == ' ';
                let cjk = is_cjk(g.ch);
                if cjk && !cur.is_empty() {
                    last_break = Some(cur.len());
                }
                cur_w += g.adv;
                cur.push(g);
                if is_space {
                    last_break = Some(cur.len());
                    continue;
                }
                if cur_w > maxw && cur.len() > 1 {
                    let cut = match last_break {
                        Some(b) if b > 0 && b < cur.len() => b,
                        _ => cur.len() - 1,
                    };
                    let rest = cur.split_off(cut);
                    let width = trimmed_width(&cur);
                    lines.push(Line { glyphs: std::mem::take(&mut cur), width });
                    cur = rest.into_iter().skip_while(|g| g.ch == ' ').collect();
                    cur_w = cur.iter().map(|g| g.adv).sum();
                    last_break = None;
                }
            }
            let width = trimmed_width(&cur);
            lines.push(Line { glyphs: cur, width });
        }
        lines
    }

    pub fn ascent(&self, font: usize) -> f32 {
        let a = self.fonts[font].ascent;
        if a > 100.0 && a < 1500.0 {
            a
        } else {
            880.0
        }
    }

    pub fn descent(&self, font: usize) -> f32 {
        let d = self.fonts[font].descent;
        if d < 0.0 && d > -800.0 {
            d
        } else {
            -220.0
        }
    }

    /// Embed every font used so far. Returns (resource name, object id) pairs.
    pub fn write_all(&self, lo: &mut Document) -> Result<Vec<(String, ObjectId)>> {
        let mut out = Vec::new();
        for (i, f) in self.fonts.iter().enumerate() {
            if f.used.is_empty() {
                continue;
            }
            out.push((format!("F{i}"), f.write(lo)?));
        }
        Ok(out)
    }

    /// Show `text` on one line starting at (x, base), horizontally scaled to exactly `width` points.
    /// Call between BT and ET (used for the invisible OCR text layer).
    pub fn show_fitted(&mut self, c: &mut Content, primary: usize, text: &str, size: f32, x: f32, base: f32, width: f32) {
        let gl = self.glyphs(primary, text);
        let natural: f32 = gl.iter().map(|g| g.adv).sum::<f32>() / 1000.0 * size;
        let tz = if natural > 0.01 { (width / natural * 100.0).clamp(5.0, 2000.0) } else { 100.0 };
        c.op(&format!("{} Tz 1 0 0 1 {} {} Tm", fmt(tz), fmt(x), fmt(base)));
        let mut idx = 0;
        while idx < gl.len() {
            let font = gl[idx].font;
            let mut hex = String::new();
            while idx < gl.len() && gl[idx].font == font {
                let (cid, _) = self.fonts[font].use_char(gl[idx].ch);
                hex.push_str(&format!("{cid:04X}"));
                idx += 1;
            }
            c.op(&format!("/F{font} {} Tf <{hex}> Tj", fmt(size)));
        }
    }

    /// Emit text lines into `c`. Coordinates: (x, top) of the text block in the current space.
    /// `box_w`: block width for alignment (points). Returns the block height.
    pub fn draw_lines(&mut self, c: &mut Content, primary: usize, lines: &[Line], st: &TextStyle, x: f32, top: f32, box_w: f32) -> f32 {
        let size = st.size;
        let color = crate::util::parse_color(&st.color).unwrap_or([0.0, 0.0, 0.0]);
        let lh = size * st.line_height.max(0.5);
        let asc = self.ascent(primary) / 1000.0 * size;
        let synth_bold = self.fonts[primary].face.synthetic_bold;
        let synth_italic = self.fonts[primary].face.synthetic_italic;
        c.op("BT");
        c.fill_color(color);
        if synth_bold {
            c.stroke_color(color);
            c.line_width(size * 0.03);
            c.op("2 Tr");
        }
        let mut underline_segments: Vec<(f32, f32, f32)> = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let w = line.width / 1000.0 * size;
            let dx = match st.align.as_str() {
                "center" => (box_w - w) / 2.0,
                "right" => box_w - w,
                _ => 0.0,
            };
            let base = top - asc - i as f32 * lh;
            let shear = if synth_italic { 0.21 } else { 0.0 };
            c.op(&format!("1 0 {} 1 {} {} Tm", fmt(shear), fmt(x + dx), fmt(base)));
            if st.underline && w > 0.0 {
                underline_segments.push((x + dx, x + dx + w, base - size * 0.12));
            }
            // group consecutive glyphs by font
            let mut idx = 0;
            while idx < line.glyphs.len() {
                let font = line.glyphs[idx].font;
                let mut hex = String::new();
                while idx < line.glyphs.len() && line.glyphs[idx].font == font {
                    let g = &line.glyphs[idx];
                    let (cid, _) = self.fonts[font].use_char(g.ch);
                    hex.push_str(&format!("{cid:04X}"));
                    idx += 1;
                }
                c.op(&format!("/F{font} {} Tf <{hex}> Tj", fmt(size)));
            }
        }
        c.op("ET");
        if !underline_segments.is_empty() {
            c.stroke_color(color);
            c.line_width((size * 0.06).max(0.5));
            for (x0, x1, y) in underline_segments {
                c.m(x0, y).l(x1, y).stroke();
            }
        }
        if lines.is_empty() {
            0.0
        } else {
            asc + (lines.len() as f32 - 1.0) * lh + (-self.descent(primary) / 1000.0 * size)
        }
    }
}

fn trimmed_width(gl: &[Glyph]) -> f32 {
    let end = gl.iter().rposition(|g| g.ch != ' ').map(|i| i + 1).unwrap_or(0);
    gl[..end].iter().map(|g| g.adv).sum()
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x3000..=0x303F | 0x20000..=0x2FFFF)
}

/// Lay out and measure a text block; returns (lines, width pt, height pt).
pub fn measure_block(fs: &mut FontSet, primary: usize, text: &str, st: &TextStyle, max_width_pt: Option<f32>) -> (Vec<Line>, f32, f32) {
    let max_em = max_width_pt.map(|w| (w / st.size * 1000.0).max(1.0));
    let lines = fs.layout(primary, text, max_em);
    let w = lines.iter().map(|l| l.width).fold(0.0f32, f32::max) / 1000.0 * st.size;
    let lh = st.size * st.line_height.max(0.5);
    let asc = fs.ascent(primary) / 1000.0 * st.size;
    let desc = -fs.descent(primary) / 1000.0 * st.size;
    let h = if lines.is_empty() { 0.0 } else { asc + desc + (lines.len() as f32 - 1.0) * lh };
    (lines, w, h)
}

pub fn _unused(_: Stream) {}


/// Installed family that best matches a font name found in a PDF ("ABCDEF+MalgunGothic-Bold" → "Malgun Gothic").
pub fn match_family(pdf_name: &str) -> String {
    let base = pdf_name.split_once('+').map(|(p, rest)| if p.len() == 6 && p.chars().all(|c| c.is_ascii_uppercase()) { rest } else { pdf_name }).unwrap_or(pdf_name);
    let norm = |s: &str| -> String {
        let mut t = s.to_lowercase();
        for suffix in ["bolditalic", "boldoblique", "semibold", "extrabold", "bold", "italic", "oblique", "regular", "medium", "light", "black", "heavy", "psmt", "mt", "ps"] {
            if let Some(i) = t.rfind(suffix) {
                if i > 2 {
                    t.truncate(i);
                }
            }
        }
        t.chars().filter(|c| c.is_alphanumeric()).collect()
    };
    let key = norm(base.split([',', '-']).next().unwrap_or(base));
    if key.is_empty() {
        return default_family();
    }
    let fams = list_families();
    let mut best: Option<(usize, String)> = None;
    for f in &fams {
        for cand in std::iter::once(&f.name).chain(f.local.iter()) {
            let c = norm(cand);
            if c.is_empty() {
                continue;
            }
            let score = if c == key {
                3
            } else if c.starts_with(&key) || key.starts_with(&c) {
                2
            } else if c.contains(&key) || key.contains(&c) {
                1
            } else {
                0
            };
            if score > 0 && best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                best = Some((score, f.name.clone()));
            }
        }
    }
    best.map(|b| b.1).unwrap_or_else(default_family)
}
