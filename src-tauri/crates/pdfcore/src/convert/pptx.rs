//! PowerPoint (.pptx) writer: one slide per page. The page without its text becomes the
//! slide background picture; the text is put back as editable text boxes.

use super::{esc, page_segments, ConvertOpts, FontNames, Progress};
use crate::doc::Doc;
use crate::render::Rgba;
use anyhow::{anyhow, Result};
use image::codecs::jpeg::JpegEncoder;
use pdfium_render::prelude::*;
use std::io::Write;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const XML_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

fn emu(pt: f32) -> i64 {
    (pt * 12700.0).round() as i64
}

fn rotation(deg: i32) -> PdfPageRenderRotation {
    match deg {
        90 => PdfPageRenderRotation::Degrees90,
        180 => PdfPageRenderRotation::Degrees180,
        270 => PdfPageRenderRotation::Degrees270,
        _ => PdfPageRenderRotation::None,
    }
}

fn jpeg(img: &Rgba) -> Result<Vec<u8>> {
    let mut rgb = Vec::with_capacity((img.width * img.height * 3) as usize);
    for px in img.data.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 88).encode(&rgb, img.width, img.height, image::ExtendedColorType::Rgb8).map_err(|e| anyhow!("이미지 인코딩 실패: {e}"))?;
    Ok(out)
}

/// Remove the text objects of a page (top level and inside forms).
fn strip_text(page: &mut PdfPage) {
    page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
    let n = page.objects().len();
    for i in (0..n).rev() {
        let Ok(obj) = page.objects().get(i) else { continue };
        match obj.object_type() {
            PdfPageObjectType::Text => {
                drop(obj);
                let _ = page.objects_mut().remove_object_at_index(i);
            }
            PdfPageObjectType::XObjectForm => {
                let mut obj = obj;
                if let Some(form) = obj.as_x_object_form_object_mut() {
                    let m = form.len();
                    for j in (0..m).rev() {
                        let is_text = form.get(j).map(|o| o.object_type() == PdfPageObjectType::Text).unwrap_or(false);
                        if is_text {
                            let _ = form.remove_object_at_index(j);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

const THEME: &str = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="44546A"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2><a:accent1><a:srgbClr val="4472C4"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2><a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4><a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="Office"><a:majorFont><a:latin typeface="Calibri Light"/><a:ea typeface=""/><a:cs typeface=""/><a:font script="Hang" typeface="맑은 고딕"/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/><a:font script="Hang" typeface="맑은 고딕"/></a:minorFont></a:fontScheme><a:fmtScheme name="Office"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="50000"/></a:schemeClr></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:shade val="80000"/></a:schemeClr></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="6350" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln><a:ln w="12700" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln><a:ln w="19050" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="95000"/></a:schemeClr></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:shade val="90000"/></a:schemeClr></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#;

const EMPTY_TREE: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;

fn master() -> String {
    let lvl = |sz: u32| format!(r#"<a:lvl1pPr><a:defRPr sz="{sz}"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr>"#);
    format!(
        r#"{XML_HEAD}<p:sldMaster {NS}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>{EMPTY_TREE}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle>{}</p:titleStyle><p:bodyStyle>{}</p:bodyStyle><p:otherStyle>{}</p:otherStyle></p:txStyles></p:sldMaster>"#,
        lvl(4400),
        lvl(2800),
        lvl(1800)
    )
}

fn layout() -> String {
    format!(r#"{XML_HEAD}<p:sldLayout {NS} type="blank" preserve="1"><p:cSld name="Blank"><p:spTree>{EMPTY_TREE}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#)
}

struct Slide {
    xml: String,
    image: Vec<u8>,
}

pub(super) fn write(doc: &Doc, opts: &ConvertOpts, progress: Progress) -> Result<Vec<u8>> {
    let first = opts.pages[0];
    let (sw, sh) = doc.geom(first).display_size();
    // PowerPoint slides are 1–56 inches on each side
    let fit = (4032.0 / sw.max(sh)).min(1.0).max(72.0 / sw.min(sh)).max(0.01);
    let (slide_w, slide_h) = (sw * fit, sh * fit);
    let copy = doc.pdfium().load_pdf_from_byte_slice(doc.current_bytes(), None).map_err(|e| anyhow!("문서를 열 수 없음: {e:?}"))?;
    let mut fonts = FontNames::default();
    let mut slides: Vec<Slide> = Vec::new();
    let total = opts.pages.len();
    for (si, &p) in opts.pages.iter().enumerate() {
        progress(si, total);
        let g = doc.geom(p);
        let (pw, ph) = g.display_size();
        let s = (slide_w / pw.max(1.0)).min(slide_h / ph.max(1.0));
        let (ox, oy) = ((slide_w - pw * s) / 2.0, (slide_h - ph * s) / 2.0);
        // background: the page without its text
        let scale = (150.0 / 72.0f32).min(2400.0 / pw.max(ph).max(1.0));
        let px_w = ((pw * scale).round() as i32).max(1);
        let px_h = ((ph * scale).round() as i32).max(1);
        let mut page = copy.pages().get(p as i32).map_err(|e| anyhow!("페이지를 열 수 없음: {e:?}"))?;
        strip_text(&mut page);
        let cfg = PdfRenderConfig::new()
            .set_fixed_size(px_w, px_h)
            .rotate(rotation(doc.view_rot), false)
            .render_annotations(true)
            .render_form_data(true)
            .set_clear_color(PdfColor::new(255, 255, 255, 255));
        let bg = {
            let bmp = page.render_with_config(&cfg).map_err(|e| anyhow!("렌더링 실패: {e:?}"))?;
            Rgba { width: bmp.width() as u32, height: bmp.height() as u32, data: bmp.as_rgba_bytes() }
        };
        drop(page);
        let image = jpeg(&bg)?;

        let mut shapes = String::new();
        shapes.push_str(&format!(
            r#"<p:pic><p:nvPicPr><p:cNvPr id="2" name="Page {n}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
            n = p + 1,
            x = emu(ox),
            y = emu(oy),
            cx = emu(pw * s),
            cy = emu(ph * s)
        ));
        let mut id = 3;
        for seg in page_segments(doc, p, &mut fonts)? {
            if seg.invisible || seg.text().trim().is_empty() {
                continue;
            }
            let r = seg.r;
            let (x, y) = (ox + r[0] * s, oy + r[1] * s);
            let (cx, cy) = (((r[2] - r[0]) * s).max(1.0), ((r[3] - r[1]) * s).max(1.0));
            let mut runs = String::new();
            for sp in &seg.spans {
                if sp.text.is_empty() {
                    continue;
                }
                let st = &sp.st;
                let sz = ((st.size * s * 100.0).round() as i64).clamp(100, 400000);
                let face = esc(&st.font);
                runs.push_str(&format!(
                    r#"<a:r><a:rPr lang="ko-KR" altLang="en-US" sz="{sz}"{b}{i} dirty="0"><a:solidFill><a:srgbClr val="{c}"/></a:solidFill><a:latin typeface="{face}"/><a:ea typeface="{face}"/><a:cs typeface="{face}"/></a:rPr><a:t>{t}</a:t></a:r>"#,
                    b = if st.bold { r#" b="1""# } else { "" },
                    i = if st.italic { r#" i="1""# } else { "" },
                    c = st.hex(),
                    t = esc(&sp.text)
                ));
            }
            shapes.push_str(&format!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="TextBox {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="none" lIns="0" tIns="0" rIns="0" bIns="0" rtlCol="0" anchor="t"><a:noAutofit/></a:bodyPr><a:lstStyle/><a:p><a:pPr><a:lnSpc><a:spcPct val="100000"/></a:lnSpc></a:pPr>{runs}</a:p></p:txBody></p:sp>"#,
                x = emu(x),
                y = emu(y),
                cx = emu(cx),
                cy = emu(cy)
            ));
            id += 1;
        }
        let xml = format!(r#"{XML_HEAD}<p:sld {NS}><p:cSld><p:spTree>{EMPTY_TREE}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#);
        slides.push(Slide { xml, image });
    }
    progress(total, total);
    package(&slides, emu(slide_w), emu(slide_h), &doc.name)
}

fn package(slides: &[Slide], cx: i64, cy: i64, title: &str) -> Result<Vec<u8>> {
    let n = slides.len();
    let mut ct = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="jpeg" ContentType="image/jpeg"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/><Override PartName="/ppt/presProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presProps+xml"/><Override PartName="/ppt/viewProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml"/><Override PartName="/ppt/tableStyles.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>"#);
    for i in 1..=n {
        ct.push_str(&format!(r#"<Override PartName="/ppt/slides/slide{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#));
    }
    ct.push_str("</Types>");
    let root_rels = format!(r#"{XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="{REL}/extended-properties" Target="docProps/app.xml"/></Relationships>"#);
    let mut pres_rels = format!(r#"{XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/slideMaster" Target="slideMasters/slideMaster1.xml"/><Relationship Id="rId2" Type="{REL}/theme" Target="theme/theme1.xml"/><Relationship Id="rId3" Type="{REL}/presProps" Target="presProps.xml"/><Relationship Id="rId4" Type="{REL}/viewProps" Target="viewProps.xml"/><Relationship Id="rId5" Type="{REL}/tableStyles" Target="tableStyles.xml"/>"#);
    let mut ids = String::new();
    for i in 1..=n {
        pres_rels.push_str(&format!(r#"<Relationship Id="rId{}" Type="{REL}/slide" Target="slides/slide{i}.xml"/>"#, 5 + i));
        ids.push_str(&format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 255 + i, 5 + i));
    }
    pres_rels.push_str("</Relationships>");
    let pres = format!(r#"{XML_HEAD}<p:presentation {NS} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{cx}" cy="{cy}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#);
    let master_rels = format!(r#"{XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="{REL}/theme" Target="../theme/theme1.xml"/></Relationships>"#);
    let layout_rels = format!(r#"{XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#);
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let core = format!(r#"{XML_HEAD}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title><dc:creator>PDF editor</dc:creator><dcterms:created xsi:type="dcterms:W3CDTF">{now}</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">{now}</dcterms:modified></cp:coreProperties>"#, esc(title));
    let app = format!(r#"{XML_HEAD}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><Application>PDF editor</Application><Slides>{n}</Slides></Properties>"#);
    let pres_props = format!(r#"{XML_HEAD}<p:presentationPr {NS}/>"#);
    let view_props = format!(r#"{XML_HEAD}<p:viewPr {NS}/>"#);
    let table_styles = format!(r#"{XML_HEAD}<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}"/>"#);

    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let put = |zw: &mut zip::ZipWriter<std::io::Cursor<Vec<u8>>>, name: &str, data: &[u8], opts: SimpleFileOptions| -> Result<()> {
        zw.start_file(name, opts).map_err(|e| anyhow!("{e}"))?;
        zw.write_all(data)?;
        Ok(())
    };
    put(&mut zw, "[Content_Types].xml", ct.as_bytes(), deflated)?;
    put(&mut zw, "_rels/.rels", root_rels.as_bytes(), deflated)?;
    put(&mut zw, "docProps/core.xml", core.as_bytes(), deflated)?;
    put(&mut zw, "docProps/app.xml", app.as_bytes(), deflated)?;
    put(&mut zw, "ppt/presentation.xml", pres.as_bytes(), deflated)?;
    put(&mut zw, "ppt/_rels/presentation.xml.rels", pres_rels.as_bytes(), deflated)?;
    put(&mut zw, "ppt/presProps.xml", pres_props.as_bytes(), deflated)?;
    put(&mut zw, "ppt/viewProps.xml", view_props.as_bytes(), deflated)?;
    put(&mut zw, "ppt/tableStyles.xml", table_styles.as_bytes(), deflated)?;
    put(&mut zw, "ppt/theme/theme1.xml", format!("{XML_HEAD}{THEME}").as_bytes(), deflated)?;
    put(&mut zw, "ppt/slideMasters/slideMaster1.xml", master().as_bytes(), deflated)?;
    put(&mut zw, "ppt/slideMasters/_rels/slideMaster1.xml.rels", master_rels.as_bytes(), deflated)?;
    put(&mut zw, "ppt/slideLayouts/slideLayout1.xml", layout().as_bytes(), deflated)?;
    put(&mut zw, "ppt/slideLayouts/_rels/slideLayout1.xml.rels", layout_rels.as_bytes(), deflated)?;
    for (i, s) in slides.iter().enumerate() {
        let k = i + 1;
        let rels = format!(r#"{XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="{REL}/image" Target="../media/image{k}.jpeg"/></Relationships>"#);
        put(&mut zw, &format!("ppt/slides/slide{k}.xml"), s.xml.as_bytes(), deflated)?;
        put(&mut zw, &format!("ppt/slides/_rels/slide{k}.xml.rels"), rels.as_bytes(), deflated)?;
        put(&mut zw, &format!("ppt/media/image{k}.jpeg"), &s.image, stored)?;
    }
    let cur = zw.finish().map_err(|e| anyhow!("PowerPoint 파일을 만들 수 없음: {e}"))?;
    Ok(cur.into_inner())
}
