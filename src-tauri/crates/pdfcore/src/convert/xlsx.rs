//! Excel (.xlsx) writer: one sheet per page; rows from text rows, columns from the
//! horizontal bands the text segments occupy; numbers become numeric cells.

use super::{h, is_text_run, row_straddles, Seg};
use anyhow::{anyhow, Result};
use rust_xlsxwriter::{Format, Workbook};

#[cfg(windows)]
const SHEET_FONT: &str = "맑은 고딕";
#[cfg(not(windows))]
const SHEET_FONT: &str = "Noto Sans CJK KR";

/// Parse "1,234.5", "-12", "(12)", "12.5%", "1.2E-3", "₩1,000" → (value, number format)
pub(crate) fn parse_number(s: &str) -> Option<(f64, String)> {
    let mut t: String = s.trim().replace('−', "-").replace('\u{2009}', "");
    if t.is_empty() || t.len() > 24 {
        return None;
    }
    let mut neg = false;
    if t.starts_with('(') && t.ends_with(')') {
        neg = true;
        t = t[1..t.len() - 1].trim().to_string();
    }
    let mut currency = String::new();
    for sym in ["₩", "$", "€", "£", "¥", "￦"] {
        if let Some(rest) = t.strip_prefix(sym) {
            currency = sym.to_string();
            t = rest.trim().to_string();
            break;
        }
    }
    let percent = t.ends_with('%');
    if percent {
        t.pop();
        t = t.trim().to_string();
    }
    if let Some(rest) = t.strip_prefix('-') {
        neg = !neg;
        t = rest.to_string();
    } else if let Some(rest) = t.strip_prefix('+') {
        t = rest.to_string();
    }
    if t.is_empty() || !t.chars().next().map(|c| c.is_ascii_digit() || c == '.').unwrap_or(false) {
        return None;
    }
    let grouped = t.contains(',');
    if grouped {
        // commas must group thousands: 1,234,567.89
        let int = t.split('.').next().unwrap_or("");
        let parts: Vec<&str> = int.split(',').collect();
        if parts.is_empty() || parts[0].is_empty() || parts[0].len() > 3 || parts[1..].iter().any(|p| p.len() != 3) {
            return None;
        }
        t = t.replace(',', "");
    }
    let lower = t.to_lowercase();
    let sci = lower.contains('e');
    if !lower.chars().all(|c| c.is_ascii_digit() || c == '.' || c == 'e' || c == '-' || c == '+') {
        return None;
    }
    let mut v: f64 = lower.parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    if neg {
        v = -v;
    }
    let decimals = if sci { 0 } else { t.split('.').nth(1).map(|d| d.len()).unwrap_or(0).min(10) };
    let dec = if decimals > 0 { format!(".{}", "0".repeat(decimals)) } else { String::new() };
    let fmt = if percent {
        v /= 100.0;
        format!("0{dec}%")
    } else if sci {
        "0.00E+00".to_string()
    } else if grouped || !currency.is_empty() {
        let sym = if currency.is_empty() { String::new() } else { format!("\"{currency}\"") };
        format!("{sym}#,##0{dec}")
    } else if decimals > 0 {
        format!("0{dec}")
    } else {
        "General".to_string()
    };
    Some((v, fmt))
}

/// Column bands of a block: x ranges between gutters that (almost) no row covers.
fn bands(rows: &[&Vec<Seg>]) -> Vec<(f32, f32)> {
    if rows.is_empty() {
        return Vec::new();
    }
    let x0 = rows.iter().flat_map(|r| r.iter()).map(|s| s.r[0]).fold(f32::MAX, f32::min).floor();
    let x1 = rows.iter().flat_map(|r| r.iter()).map(|s| s.r[2]).fold(f32::MIN, f32::max).ceil();
    let n = ((x1 - x0).max(1.0) as usize) + 1;
    let mut cover = vec![0usize; n];
    for r in rows {
        let mut hit = vec![false; n];
        for s in r.iter() {
            let a = ((s.r[0] - x0).max(0.0) as usize).min(n - 1);
            let b = ((s.r[2] - x0).max(0.0) as usize).min(n - 1);
            for v in hit.iter_mut().take(b + 1).skip(a) {
                *v = true;
            }
        }
        for (c, v) in cover.iter_mut().zip(hit) {
            if v {
                *c += 1;
            }
        }
    }
    let tol = rows.len() / 4;
    let mut out: Vec<(f32, f32)> = Vec::new();
    let mut start: Option<usize> = None;
    for (i, &c) in cover.iter().enumerate() {
        if c > tol {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(a) = start.take() {
            out.push((x0 + a as f32, x0 + i as f32));
        }
    }
    if let Some(a) = start {
        out.push((x0 + a as f32, x1));
    }
    out
}

fn band_at(bands: &[(f32, f32)], x: f32) -> Option<usize> {
    bands.iter().position(|b| x >= b.0 - 1.0 && x <= b.1 + 1.0)
}

fn band_of(bands: &[(f32, f32)], s: &Seg) -> usize {
    if bands.is_empty() {
        return 0;
    }
    let cx = (s.r[0] + s.r[2]) / 2.0;
    if let Some(i) = bands.iter().position(|b| cx >= b.0 && cx <= b.1) {
        return i;
    }
    if let Some(i) = band_at(bands, s.r[0]) {
        return i;
    }
    let mut best = (0usize, f32::MAX);
    for (i, b) in bands.iter().enumerate() {
        let d = if s.r[0] < b.0 { b.0 - s.r[0] } else { (s.r[0] - b.1).max(0.0) };
        if d < best.1 {
            best = (i, d);
        }
    }
    best.0
}

fn extent(segs: &[Seg]) -> [f32; 4] {
    segs.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |mut a, s| {
        a[0] = a[0].min(s.r[0]);
        a[1] = a[1].min(s.r[1]);
        a[2] = a[2].max(s.r[2]);
        a[3] = a[3].max(s.r[3]);
        a
    })
}

/// Row parts in reading order, grouped by column: (group, segments).
fn grouped_rows(rows: &[Vec<Seg>], split: Option<f32>) -> Vec<(usize, Vec<Seg>)> {
    let Some(x) = split else {
        return rows.iter().map(|r| (0, r.clone())).collect();
    };
    let mut out = Vec::new();
    let mut group = 0usize;
    let mut left: Vec<Vec<Seg>> = Vec::new();
    let mut right: Vec<Vec<Seg>> = Vec::new();
    let flush = |out: &mut Vec<(usize, Vec<Seg>)>, group: &mut usize, left: &mut Vec<Vec<Seg>>, right: &mut Vec<Vec<Seg>>| {
        if !left.is_empty() {
            *group += 1;
            out.extend(left.drain(..).map(|r| (*group, r)));
        }
        if !right.is_empty() {
            *group += 1;
            out.extend(right.drain(..).map(|r| (*group, r)));
        }
    };
    let mut last_full = false;
    for r in rows {
        if row_straddles(r, x) {
            flush(&mut out, &mut group, &mut left, &mut right);
            if !last_full {
                group += 1;
            }
            last_full = true;
            out.push((group, r.clone()));
        } else {
            last_full = false;
            let l: Vec<Seg> = r.iter().filter(|s| (s.r[0] + s.r[2]) / 2.0 < x).cloned().collect();
            let rr: Vec<Seg> = r.iter().filter(|s| (s.r[0] + s.r[2]) / 2.0 >= x).cloned().collect();
            if !l.is_empty() {
                left.push(l);
            }
            if !rr.is_empty() {
                right.push(rr);
            }
        }
    }
    flush(&mut out, &mut group, &mut left, &mut right);
    out
}

pub(super) fn write(pages: &[(usize, Vec<Vec<Seg>>, Option<f32>)]) -> Result<Vec<u8>> {
    let mut wb = Workbook::new();
    let base = Format::new().set_font_name(SHEET_FONT).set_font_size(10);
    let bold = base.clone().set_bold();
    for (page, rows, split) in pages {
        let ws = wb.add_worksheet();
        ws.set_name(format!("{}쪽", page + 1)).map_err(|e| anyhow!("{e}"))?;
        let rows: Vec<Vec<Seg>> = rows.iter().map(|r| r.iter().filter(|s| !s.text().trim().is_empty()).cloned().collect::<Vec<Seg>>()).filter(|r| !r.is_empty()).collect();
        let parts = grouped_rows(&rows, *split);
        // per group: column bounds and the bands of its table rows
        let mut groups: std::collections::HashMap<usize, ([f32; 2], Vec<(f32, f32)>)> = std::collections::HashMap::new();
        for g in parts.iter().map(|p| p.0).collect::<std::collections::BTreeSet<usize>>() {
            let segs: Vec<&Seg> = parts.iter().filter(|p| p.0 == g).flat_map(|p| p.1.iter()).collect();
            let col = [segs.iter().map(|s| s.r[0]).fold(f32::MAX, f32::min), segs.iter().map(|s| s.r[2]).fold(f32::MIN, f32::max)];
            let table_rows: Vec<&Vec<Seg>> = parts.iter().filter(|p| p.0 == g && !is_text_run(&p.1, col)).map(|p| &p.1).collect();
            groups.insert(g, (col, bands(&table_rows)));
        }
        let mut widths: Vec<f64> = Vec::new();
        let mut xr: u32 = 0;
        let mut prev: Option<(usize, [f32; 4])> = None;
        for (g, segs) in &parts {
            let (col, bs) = &groups[g];
            let r = extent(segs);
            if let Some((pg, p)) = prev {
                // a blank row between separate blocks
                if pg != *g || r[1] - p[3] > 1.2 * h(&p).max(h(&r)) {
                    xr += 1;
                }
            }
            prev = Some((*g, r));
            let mut cells: Vec<(usize, String, bool)> = Vec::new();
            if is_text_run(segs, *col) {
                let text = segs.iter().map(|s| s.text().trim().to_string()).collect::<Vec<_>>().join(" ");
                let c = band_at(bs, segs[0].r[0]).unwrap_or(0);
                cells.push((c, text, segs.iter().all(|s| s.all_bold())));
            } else {
                for s in segs {
                    let c = band_of(bs, s);
                    let text = s.text().trim().to_string();
                    match cells.iter_mut().find(|x| x.0 == c) {
                        Some(cell) => {
                            cell.1.push(' ');
                            cell.1.push_str(&text);
                            cell.2 &= s.all_bold();
                        }
                        None => cells.push((c, text, s.all_bold())),
                    }
                }
            }
            for (c, text, is_bold) in cells {
                let col = c as u16;
                if widths.len() <= c {
                    widths.resize(c + 1, 8.0);
                }
                let f = if is_bold { &bold } else { &base };
                match parse_number(&text) {
                    Some((v, nf)) => {
                        let f2 = f.clone().set_num_format(&nf);
                        ws.write_number_with_format(xr, col, v, &f2).map_err(|e| anyhow!("{e}"))?;
                        widths[c] = widths[c].max((text.chars().count() as f64 * 1.1 + 2.0).min(30.0));
                    }
                    None => {
                        ws.write_string_with_format(xr, col, &text, f).map_err(|e| anyhow!("{e}"))?;
                        let wide = text.chars().map(|ch| if (ch as u32) > 0x2E80 { 2.0 } else { 1.05 }).sum::<f64>();
                        if !bs.is_empty() {
                            widths[c] = widths[c].max((wide + 2.0).min(50.0));
                        }
                    }
                }
            }
            xr += 1;
        }
        for (i, wdt) in widths.iter().enumerate() {
            ws.set_column_width(i as u16, *wdt).map_err(|e| anyhow!("{e}"))?;
        }
    }
    wb.save_to_buffer().map_err(|e| anyhow!("Excel 파일을 만들 수 없음: {e}"))
}

#[cfg(test)]
mod tests {
    use super::parse_number;

    #[test]
    fn numbers() {
        assert_eq!(parse_number("1,234").map(|x| x.0), Some(1234.0));
        assert_eq!(parse_number("(12.5)").map(|x| x.0), Some(-12.5));
        assert_eq!(parse_number("12.5%").map(|x| x.0), Some(0.125));
        assert_eq!(parse_number("−3").map(|x| x.0), Some(-3.0));
        assert_eq!(parse_number("₩1,000").map(|x| x.0), Some(1000.0));
        assert!(parse_number("1,23").is_none());
        assert!(parse_number("12a").is_none());
        assert!(parse_number("2024-01-02").is_none());
        assert!(parse_number("abc").is_none());
        assert_eq!(parse_number("1.5E-3").map(|x| x.0), Some(0.0015));
    }
}
