use anyhow::{anyhow, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};

/// "#RRGGBB" / "#RGB" -> (r, g, b) in 0..1
pub fn parse_color(s: &str) -> Option<[f32; 3]> {
    let s = s.trim().trim_start_matches('#');
    let v: Vec<u8> = match s.len() {
        3 => s.chars().map(|c| u8::from_str_radix(&format!("{c}{c}"), 16).ok()).collect::<Option<Vec<_>>>()?,
        6 | 8 => (0..3).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    Some([v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0])
}

pub fn color_to_hex(c: &[f32]) -> String {
    let to = |v: f32| ((v.clamp(0.0, 1.0) * 255.0).round()) as u8;
    match c.len() {
        1 => format!("#{:02X}{:02X}{:02X}", to(c[0]), to(c[0]), to(c[0])),
        3 => format!("#{:02X}{:02X}{:02X}", to(c[0]), to(c[1]), to(c[2])),
        4 => {
            let k = c[3];
            let r = (1.0 - c[0]) * (1.0 - k);
            let g = (1.0 - c[1]) * (1.0 - k);
            let b = (1.0 - c[2]) * (1.0 - k);
            format!("#{:02X}{:02X}{:02X}", to(r), to(g), to(b))
        }
        _ => "#000000".into(),
    }
}

/// Compact number formatting for content streams.
pub fn fmt(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = (v * 1000.0).round() / 1000.0;
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        let s = format!("{r:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn pdf_date_now() -> String {
    let now = chrono::Local::now();
    let off = now.offset().local_minus_utc();
    let sign = if off >= 0 { '+' } else { '-' };
    let off = off.abs();
    format!("D:{}{}{:02}'{:02}'", now.format("%Y%m%d%H%M%S"), sign, off / 3600, (off % 3600) / 60)
}

/// Encode a text string as a PDF text string (PDFDocEncoding for ASCII, UTF-16BE otherwise).
pub fn text_obj(s: &str) -> Object {
    if s.chars().all(|c| (c as u32) >= 0x20 && (c as u32) < 0x7f || c == '\n' || c == '\r' || c == '\t') {
        Object::String(s.as_bytes().to_vec(), lopdf::StringFormat::Literal)
    } else {
        let mut v = vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            v.extend_from_slice(&u.to_be_bytes());
        }
        Object::String(v, lopdf::StringFormat::Hexadecimal)
    }
}

/// Decode a PDF text string (UTF-16BE/LE with BOM, UTF-8 with BOM, or PDFDocEncoding).
pub fn decode_text(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u: Vec<u16> = bytes[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u: Vec<u16> = bytes[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    // PDFDocEncoding: mostly Latin-1 compatible for our purposes
    bytes.iter().map(|&b| pdfdoc_char(b)).collect()
}

fn pdfdoc_char(b: u8) -> char {
    match b {
        0x18 => '\u{02D8}',
        0x19 => '\u{02C7}',
        0x1A => '\u{02C6}',
        0x1B => '\u{02D9}',
        0x1C => '\u{02DD}',
        0x1D => '\u{02DB}',
        0x1E => '\u{02DA}',
        0x1F => '\u{02DC}',
        0x80 => '\u{2022}',
        0x81 => '\u{2020}',
        0x82 => '\u{2021}',
        0x83 => '\u{2026}',
        0x84 => '\u{2014}',
        0x85 => '\u{2013}',
        0x86 => '\u{0192}',
        0x87 => '\u{2044}',
        0x88 => '\u{2039}',
        0x89 => '\u{203A}',
        0x8A => '\u{2212}',
        0x8B => '\u{2030}',
        0x8C => '\u{201E}',
        0x8D => '\u{201C}',
        0x8E => '\u{201D}',
        0x8F => '\u{2018}',
        0x90 => '\u{2019}',
        0x91 => '\u{201A}',
        0x92 => '\u{2122}',
        0x93 => '\u{FB01}',
        0x94 => '\u{FB02}',
        0x95 => '\u{0141}',
        0x96 => '\u{0152}',
        0x97 => '\u{0160}',
        0x98 => '\u{0178}',
        0x99 => '\u{017D}',
        0x9A => '\u{0131}',
        0x9B => '\u{0142}',
        0x9C => '\u{0153}',
        0x9D => '\u{0161}',
        0x9E => '\u{017E}',
        0xA0 => '\u{20AC}',
        _ => b as char,
    }
}

pub fn obj_text(doc: &Document, o: &Object) -> Option<String> {
    match deref(doc, o) {
        Object::String(b, _) => Some(decode_text(b)),
        Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
        _ => None,
    }
}

pub fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    let mut cur = o;
    for _ in 0..32 {
        match cur {
            Object::Reference(id) => match doc.get_object(*id) {
                Ok(next) => cur = next,
                Err(_) => return &Object::Null,
            },
            _ => return cur,
        }
    }
    &Object::Null
}

pub fn dict_get<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    d.get(key).ok().map(|o| deref(doc, o)).filter(|o| !matches!(o, Object::Null))
}

pub fn get_num(doc: &Document, d: &Dictionary, key: &[u8]) -> Option<f32> {
    dict_get(doc, d, key).and_then(|o| o.as_float().ok())
}

pub fn get_name(doc: &Document, d: &Dictionary, key: &[u8]) -> Option<String> {
    dict_get(doc, d, key).and_then(|o| o.as_name().ok()).map(|n| String::from_utf8_lossy(n).into_owned())
}

pub fn get_rect(doc: &Document, d: &Dictionary, key: &[u8]) -> Option<[f32; 4]> {
    let arr = dict_get(doc, d, key)?.as_array().ok()?;
    if arr.len() < 4 {
        return None;
    }
    let v: Vec<f32> = arr.iter().take(4).map(|o| deref(doc, o).as_float().unwrap_or(0.0)).collect();
    Some(crate::geom::norm_rect([v[0], v[1], v[2], v[3]]))
}

pub fn get_floats(doc: &Document, d: &Dictionary, key: &[u8]) -> Option<Vec<f32>> {
    let arr = dict_get(doc, d, key)?.as_array().ok()?;
    Some(arr.iter().map(|o| deref(doc, o).as_float().unwrap_or(0.0)).collect())
}

pub fn rect_obj(r: [f32; 4]) -> Object {
    Object::Array(r.iter().map(|v| Object::Real(round3(*v))).collect())
}

pub fn floats_obj(v: &[f32]) -> Object {
    Object::Array(v.iter().map(|x| Object::Real(round3(*x))).collect())
}

pub fn round3(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

pub fn name(s: &str) -> Object {
    Object::Name(s.as_bytes().to_vec())
}

pub fn get_dict_mut<'a>(doc: &'a mut Document, id: ObjectId) -> Result<&'a mut Dictionary> {
    match doc.get_object_mut(id)? {
        Object::Dictionary(d) => Ok(d),
        Object::Stream(s) => Ok(&mut s.dict),
        _ => Err(anyhow!("object {:?} is not a dictionary", id)),
    }
}

pub fn get_dict<'a>(doc: &'a Document, id: ObjectId) -> Result<&'a Dictionary> {
    match doc.get_object(id)? {
        Object::Dictionary(d) => Ok(d),
        Object::Stream(s) => Ok(&s.dict),
        _ => Err(anyhow!("object {:?} is not a dictionary", id)),
    }
}

/// Parse a page range like "1-3, 5, 8-" (1-based) into 0-based indices.
pub fn parse_ranges(s: &str, count: usize) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    let s = s.trim();
    if s.is_empty() {
        return Ok((0..count).collect());
    }
    for part in s.split(|c| c == ',' || c == ';') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((a, b)) = p.split_once('-') {
            let a: usize = if a.trim().is_empty() { 1 } else { a.trim().parse().map_err(|_| anyhow!("잘못된 페이지 범위: {p}"))? };
            let b: usize = if b.trim().is_empty() { count } else { b.trim().parse().map_err(|_| anyhow!("잘못된 페이지 범위: {p}"))? };
            if a == 0 || b == 0 || a > count || b > count {
                return Err(anyhow!("페이지 범위가 문서 범위(1-{count})를 벗어남: {p}"));
            }
            if a <= b {
                out.extend((a - 1)..b);
            } else {
                out.extend(((b - 1)..a).rev());
            }
        } else {
            let n: usize = p.parse().map_err(|_| anyhow!("잘못된 페이지 번호: {p}"))?;
            if n == 0 || n > count {
                return Err(anyhow!("페이지 번호가 문서 범위(1-{count})를 벗어남: {n}"));
            }
            out.push(n - 1);
        }
    }
    Ok(out)
}

pub fn random_tag() -> String {
    let u = uuid::Uuid::new_v4();
    u.as_bytes().iter().take(6).map(|b| (b'A' + (b % 26)) as char).collect()
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Escape a string for use inside a PDF literal string.
pub fn pdf_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('(');
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push(')');
    out
}

pub fn roman(mut n: u32, upper: bool) -> String {
    if n == 0 || n > 3999 {
        return n.to_string();
    }
    let table = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
    let mut s = String::new();
    for (v, r) in table {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    if upper {
        s.to_uppercase()
    } else {
        s
    }
}

pub fn alpha(n: u32, upper: bool) -> String {
    if n == 0 {
        return String::new();
    }
    // a..z, aa..zz, aaa.. (PDF page label style)
    let letter = ((n - 1) % 26) as u8;
    let count = ((n - 1) / 26 + 1) as usize;
    let c = if upper { (b'A' + letter) as char } else { (b'a' + letter) as char };
    std::iter::repeat(c).take(count).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(parse_ranges("1-3,5", 10).unwrap(), vec![0, 1, 2, 4]);
        assert_eq!(parse_ranges("8-", 10).unwrap(), vec![7, 8, 9]);
        assert!(parse_ranges("11", 10).is_err());
        assert_eq!(fmt(1.5), "1.5");
        assert_eq!(fmt(2.0), "2");
        assert_eq!(roman(14, false), "xiv");
        assert_eq!(alpha(28, true), "BB");
        assert_eq!(decode_text(&[0xFE, 0xFF, 0xAC, 0x00]), "가");
    }
}
