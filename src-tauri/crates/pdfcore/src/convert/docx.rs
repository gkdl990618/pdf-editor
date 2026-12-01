//! Word (.docx) writer.

use super::{Align, Block, Flow, Piece};
use anyhow::{anyhow, Result};
use docx_rs::*;

fn tw(pt: f32) -> i32 {
    (pt * 20.0).round() as i32
}

fn emu(pt: f32) -> u32 {
    (pt.max(1.0) * 12700.0).round() as u32
}

fn alignment(a: Align) -> AlignmentType {
    match a {
        Align::Left => AlignmentType::Left,
        Align::Center => AlignmentType::Center,
        Align::Right => AlignmentType::Right,
        Align::Justify => AlignmentType::Both,
    }
}

fn text_runs(mut p: Paragraph, text: &str, make: &dyn Fn() -> Run) -> Paragraph {
    for (i, part) in text.split('\t').enumerate() {
        if i > 0 {
            p = p.add_run(make().add_tab());
        }
        if !part.is_empty() {
            p = p.add_run(make().add_text(part));
        }
    }
    p
}

pub(super) fn write(flow: &Flow) -> Result<Vec<u8>> {
    let (pw, ph) = flow.page;
    let m = flow.margins;
    let content_w = (pw - m[0] - m[2]).max(72.0);
    let content_h = (ph - m[1] - m[3]).max(72.0);
    let mut d = Docx::new()
        .page_size(tw(pw) as u32, tw(ph) as u32)
        .page_margin(PageMargin { top: tw(m[1]), left: tw(m[0]), bottom: tw(m[3]), right: tw(m[2]), header: tw(m[1] * 0.5), footer: tw(m[3] * 0.5), gutter: 0 })
        .default_fonts(RunFonts::new().ascii(crate::fonts::DEFAULT_FAMILY).hi_ansi(crate::fonts::DEFAULT_FAMILY).east_asia(crate::fonts::DEFAULT_FAMILY))
        .default_size(20);
    if pw > ph {
        d = d.page_orient(PageOrientationType::Landscape);
    }
    for b in &flow.blocks {
        match b {
            Block::Para(p) => {
                let mut para = Paragraph::new().align(alignment(p.align)).line_spacing(LineSpacing::new().before(tw(p.space_before).max(0) as u32).after(0).line(240).line_rule(LineSpacingType::Auto));
                if p.left > 0.0 || p.first != 0.0 {
                    let special = if p.first > 0.0 {
                        Some(SpecialIndentType::FirstLine(tw(p.first)))
                    } else if p.first < 0.0 {
                        Some(SpecialIndentType::Hanging(tw(-p.first)))
                    } else {
                        None
                    };
                    para = para.indent(Some(tw(p.left)), special, None, None);
                }
                if p.page_break {
                    para = para.page_break_before(true);
                }
                for &t in &p.tabs {
                    // tab stops count from the text's left edge, which includes the indent
                    para = para.add_tab(Tab::new().val(TabValueType::Left).pos(tw(t).max(0) as usize));
                }
                if p.heading > 0 {
                    para = para.outline_lvl(p.heading as usize - 1).keep_next(true);
                }
                if p.pieces.is_empty() {
                    para = para.size((p.size * 2.0).round().max(2.0) as usize);
                }
                for pc in &p.pieces {
                    match pc {
                        Piece::Tab => para = para.add_run(Run::new().add_tab()),
                        Piece::Text(sp) => {
                            let st = sp.st.clone();
                            let make = move || {
                                let mut r = Run::new()
                                    .size((st.size * 2.0).round().max(2.0) as usize)
                                    .fonts(RunFonts::new().ascii(&st.font).hi_ansi(&st.font).east_asia(&st.font).cs(&st.font));
                                if st.color != [0, 0, 0] {
                                    r = r.color(st.hex());
                                }
                                if st.bold {
                                    r = r.bold();
                                }
                                if st.italic {
                                    r = r.italic();
                                }
                                r
                            };
                            para = text_runs(para, &sp.text, &make);
                        }
                    }
                }
                d = d.add_paragraph(para);
            }
            Block::Figure { png, px, w, h, align, page_break } => {
                let s = (content_w / w.max(1.0)).min(content_h / h.max(1.0)).min(1.0);
                let pic = Pic::new_with_dimensions(png.clone(), px.0, px.1).size(emu(w * s), emu(h * s));
                let mut para = Paragraph::new().align(alignment(*align)).line_spacing(LineSpacing::new().before(80).after(80)).add_run(Run::new().add_image(pic));
                if *page_break {
                    para = para.page_break_before(true);
                }
                d = d.add_paragraph(para);
            }
        }
    }
    let mut cur = std::io::Cursor::new(Vec::new());
    d.build().pack(&mut cur).map_err(|e| anyhow!("Word 파일을 만들 수 없음: {e}"))?;
    Ok(cur.into_inner())
}
