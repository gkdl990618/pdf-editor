//! 한글 (.hwpx, OWPML) writer. The package is built from a known-good base template:
//! fonts, character and paragraph shapes are appended to its header, the body goes into
//! section0.xml and pictures into BinData.

use super::{esc, Align, Block, Flow, Piece};
use crate::render::Rgba;
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::io::Write;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const HEADER: &str = include_str!("../../assets/hwpx/header.xml");
const SECTION: &str = include_str!("../../assets/hwpx/section0.xml");
const CONTENT: &str = include_str!("../../assets/hwpx/content.hpf");
const CONTAINER: &str = include_str!("../../assets/hwpx/container.xml");
const CONTAINER_RDF: &str = include_str!("../../assets/hwpx/container.rdf");
const MANIFEST: &str = include_str!("../../assets/hwpx/manifest.xml");
const SETTINGS: &str = include_str!("../../assets/hwpx/settings.xml");
const VERSION: &str = include_str!("../../assets/hwpx/version.xml");

/// HWPUNIT per point
fn hu(pt: f32) -> i64 {
    (pt * 100.0).round() as i64
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct CharKey {
    height: i64,
    color: String,
    font: usize,
    bold: bool,
    italic: bool,
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct ParaKey {
    align: &'static str,
    left: i64,
    intent: i64,
    prev: i64,
    line: i64,
}

struct Shapes {
    fonts: Vec<String>,
    font_ids: HashMap<String, usize>,
    chars: Vec<String>,
    char_ids: HashMap<CharKey, usize>,
    paras: Vec<String>,
    para_ids: HashMap<ParaKey, usize>,
}

const BASE_FONTS: usize = 2;
const BASE_CHARS: usize = 7;
const BASE_PARAS: usize = 20;

impl Shapes {
    fn font(&mut self, face: &str) -> usize {
        let face = if face.is_empty() { "함초롬바탕" } else { face };
        match face {
            "함초롬돋움" => return 0,
            "함초롬바탕" => return 1,
            _ => {}
        }
        if let Some(&i) = self.font_ids.get(face) {
            return i;
        }
        let i = BASE_FONTS + self.fonts.len();
        self.fonts.push(face.to_string());
        self.font_ids.insert(face.to_string(), i);
        i
    }

    fn char_pr(&mut self, k: CharKey) -> usize {
        if let Some(&i) = self.char_ids.get(&k) {
            return i;
        }
        let id = BASE_CHARS + self.chars.len();
        let f = k.font;
        let italic = if k.italic { "<hh:italic/>" } else { "" };
        let bold = if k.bold { "<hh:bold/>" } else { "" };
        self.chars.push(format!(
            r##"<hh:charPr id="{id}" height="{h}" textColor="#{c}" shadeColor="none" useFontSpace="0" useKerning="0" symMark="NONE" borderFillIDRef="2"><hh:fontRef hangul="{f}" latin="{f}" hanja="{f}" japanese="{f}" other="{f}" symbol="{f}" user="{f}"/><hh:ratio hangul="100" latin="100" hanja="100" japanese="100" other="100" symbol="100" user="100"/><hh:spacing hangul="0" latin="0" hanja="0" japanese="0" other="0" symbol="0" user="0"/><hh:relSz hangul="100" latin="100" hanja="100" japanese="100" other="100" symbol="100" user="100"/><hh:offset hangul="0" latin="0" hanja="0" japanese="0" other="0" symbol="0" user="0"/>{italic}{bold}<hh:underline type="NONE" shape="SOLID" color="#000000"/><hh:strikeout shape="NONE" color="#000000"/><hh:outline type="NONE"/><hh:shadow type="NONE" color="#C0C0C0" offsetX="10" offsetY="10"/></hh:charPr>"##,
            h = k.height,
            c = k.color,
        ));
        self.char_ids.insert(k, id);
        id
    }

    fn para_pr(&mut self, k: ParaKey) -> usize {
        if let Some(&i) = self.para_ids.get(&k) {
            return i;
        }
        let id = BASE_PARAS + self.paras.len();
        let margin = |mul: i64| {
            format!(
                r#"<hh:margin><hc:intent value="{}" unit="HWPUNIT"/><hc:left value="{}" unit="HWPUNIT"/><hc:right value="0" unit="HWPUNIT"/><hc:prev value="{}" unit="HWPUNIT"/><hc:next value="0" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="{}" unit="HWPUNIT"/>"#,
                k.intent * mul,
                k.left * mul,
                k.prev * mul,
                k.line
            )
        };
        self.paras.push(format!(
            r#"<hh:paraPr id="{id}" tabPrIDRef="0" condense="0" fontLineHeight="0" snapToGrid="1" suppressLineNumbers="0" checked="0" textDir="LTR"><hh:align horizontal="{a}" vertical="BASELINE"/><hh:heading type="NONE" idRef="0" level="0"/><hh:breakSetting breakLatinWord="KEEP_WORD" breakNonLatinWord="KEEP_WORD" widowOrphan="0" keepWithNext="0" keepLines="0" pageBreakBefore="0" lineWrap="BREAK"/><hh:autoSpacing eAsianEng="0" eAsianNum="0"/><hp:switch><hp:case hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar">{c}</hp:case><hp:default>{d}</hp:default></hp:switch><hh:border borderFillIDRef="2" offsetLeft="0" offsetRight="0" offsetTop="0" offsetBottom="0" connect="0" ignoreMargin="0"/></hh:paraPr>"#,
            a = k.align,
            c = margin(1),
            d = margin(2),
        ));
        self.para_ids.insert(k, id);
        id
    }
}

fn align_name(a: Align) -> &'static str {
    match a {
        Align::Left => "LEFT",
        Align::Center => "CENTER",
        Align::Right => "RIGHT",
        Align::Justify => "JUSTIFY",
    }
}

fn header_xml(sh: &Shapes) -> Result<String> {
    let mut h = HEADER.to_string();
    if !sh.fonts.is_empty() {
        let n = BASE_FONTS + sh.fonts.len();
        let mut entries = String::new();
        for (i, f) in sh.fonts.iter().enumerate() {
            entries.push_str(&format!(
                r#"<hh:font id="{}" face="{}" type="TTF" isEmbedded="0"><hh:typeInfo familyType="FCAT_GOTHIC" weight="6" proportion="4" contrast="0" strokeVariation="1" armStyle="1" letterform="1" midline="1" xHeight="1"/></hh:font>"#,
                BASE_FONTS + i,
                esc(f)
            ));
        }
        let before = h.matches("fontCnt=\"2\"").count();
        if before != 7 {
            return Err(anyhow!("한글 서식 틀이 올바르지 않음 (글꼴 목록)"));
        }
        h = h.replace("fontCnt=\"2\"", &format!("fontCnt=\"{n}\"")).replace("</hh:fontface>", &format!("{entries}</hh:fontface>"));
    }
    let replace_once = |h: &mut String, from: &str, to: &str| -> Result<()> {
        if !h.contains(from) {
            return Err(anyhow!("한글 서식 틀이 올바르지 않음 ({from})"));
        }
        *h = h.replacen(from, to, 1);
        Ok(())
    };
    if !sh.chars.is_empty() {
        replace_once(&mut h, r#"<hh:charProperties itemCnt="7">"#, &format!(r#"<hh:charProperties itemCnt="{}">"#, BASE_CHARS + sh.chars.len()))?;
        replace_once(&mut h, "</hh:charProperties>", &format!("{}</hh:charProperties>", sh.chars.concat()))?;
    }
    if !sh.paras.is_empty() {
        replace_once(&mut h, r#"<hh:paraProperties itemCnt="20">"#, &format!(r#"<hh:paraProperties itemCnt="{}">"#, BASE_PARAS + sh.paras.len()))?;
        replace_once(&mut h, "</hh:paraProperties>", &format!("{}</hh:paraProperties>", sh.paras.concat()))?;
    }
    Ok(h)
}

/// The template's first paragraph (section properties) with the page size and margins of the PDF.
fn section_head(flow: &Flow) -> Result<String> {
    let end = SECTION.find("</hp:p>").ok_or_else(|| anyhow!("한글 서식 틀이 올바르지 않음 (본문)"))? + "</hp:p>".len();
    let mut head = SECTION[..end].to_string();
    // drop the cached line layout of the template paragraph
    if let (Some(a), Some(b)) = (head.find("<hp:linesegarray>"), head.find("</hp:linesegarray>")) {
        head.replace_range(a..b + "</hp:linesegarray>".len(), "");
    }
    let (pw, ph) = flow.page;
    let (short, long) = (pw.min(ph), pw.max(ph));
    let landscape = if pw > ph { "NARROWLY" } else { "WIDELY" };
    let m = flow.margins;
    let from_page = r#"<hp:pagePr landscape="WIDELY" width="59528" height="84186" gutterType="LEFT_ONLY">"#;
    let from_margin = r#"<hp:margin header="4252" footer="4252" gutter="0" left="8504" right="8504" top="5668" bottom="4252"/>"#;
    if !head.contains(from_page) || !head.contains(from_margin) {
        return Err(anyhow!("한글 서식 틀이 올바르지 않음 (쪽 설정)"));
    }
    // top/bottom margins include the header/footer areas in 한글
    let top = hu(m[1]);
    let bottom = hu(m[3]);
    let hdr = (top / 2).min(4252);
    let ftr = (bottom / 2).min(4252);
    head = head.replace(from_page, &format!(r#"<hp:pagePr landscape="{landscape}" width="{}" height="{}" gutterType="LEFT_ONLY">"#, hu(short), hu(long)));
    head = head.replace(from_margin, &format!(r#"<hp:margin header="{hdr}" footer="{ftr}" gutter="0" left="{}" right="{}" top="{}" bottom="{}"/>"#, hu(m[0]), hu(m[2]), top - hdr, bottom - ftr));
    Ok(head)
}

fn pic_xml(n: usize, w: i64, h: i64, px: (u32, u32)) -> String {
    let (dw, dh) = (px.0 as i64 * 75, px.1 as i64 * 75);
    let id = 1_700_000_000 + n as i64;
    let inst = 1_800_000_000 + n as i64;
    format!(
        r#"<hp:pic id="{id}" zOrder="{z}" numberingType="PICTURE" textWrap="TOP_AND_BOTTOM" textFlow="BOTH_SIDES" lock="0" dropcapstyle="None" href="" groupLevel="0" instid="{inst}" reverse="0"><hp:offset x="0" y="0"/><hp:orgSz width="{w}" height="{h}"/><hp:curSz width="{w}" height="{h}"/><hp:flip horizontal="0" vertical="0"/><hp:rotationInfo angle="0" centerX="{cx}" centerY="{cy}" rotateimage="1"/><hp:renderingInfo><hc:transMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/><hc:scaMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/><hc:rotMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/></hp:renderingInfo><hp:imgRect><hc:pt0 x="0" y="0"/><hc:pt1 x="{w}" y="0"/><hc:pt2 x="{w}" y="{h}"/><hc:pt3 x="0" y="{h}"/></hp:imgRect><hp:imgClip left="0" right="{dw}" top="0" bottom="{dh}"/><hp:inMargin left="0" right="0" top="0" bottom="0"/><hp:imgDim dimwidth="{dw}" dimheight="{dh}"/><hc:img binaryItemIDRef="image{n}" bright="0" contrast="0" effect="REAL_PIC" alpha="0"/><hp:effects/><hp:sz width="{w}" widthRelTo="ABSOLUTE" height="{h}" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="1" affectLSpacing="0" flowWithText="1" allowOverlap="0" holdAnchorAndSO="0" vertRelTo="PARA" horzRelTo="COLUMN" vertAlign="TOP" horzAlign="LEFT" vertOffset="0" horzOffset="0"/><hp:outMargin left="0" right="0" top="0" bottom="0"/></hp:pic>"#,
        z = n,
        cx = w / 2,
        cy = h / 2,
    )
}

pub(super) fn write(flow: &Flow, preview: Option<&Rgba>) -> Result<Vec<u8>> {
    let title = flow.title.as_str();
    let mut sh = Shapes { fonts: Vec::new(), font_ids: HashMap::new(), chars: Vec::new(), char_ids: HashMap::new(), paras: Vec::new(), para_ids: HashMap::new() };
    let line = ((flow.line_ratio * 100.0).round() as i64).clamp(130, 200);
    let (pw, ph) = flow.page;
    let m = flow.margins;
    let content_w = (pw - m[0] - m[2]).max(72.0);
    let content_h = (ph - m[1] - m[3]).max(72.0);
    let mut body = String::new();
    let mut images: Vec<Vec<u8>> = Vec::new();
    let mut pid: u64 = 1;
    let mut plain = String::new();
    for b in &flow.blocks {
        match b {
            Block::Para(p) => {
                let pp = sh.para_pr(ParaKey { align: align_name(p.align), left: hu(p.left), intent: hu(p.first), prev: hu(p.space_before), line });
                body.push_str(&format!(r#"<hp:p id="{pid}" paraPrIDRef="{pp}" styleIDRef="0" pageBreak="{}" columnBreak="0" merged="0">"#, p.page_break as u8));
                pid += 1;
                let mut any = false;
                for pc in &p.pieces {
                    let (text, st) = match pc {
                        Piece::Tab => ("    ".to_string(), None),
                        Piece::Text(sp) => (sp.text.replace('\t', "    "), Some(&sp.st)),
                    };
                    if text.is_empty() {
                        continue;
                    }
                    let cp = match st {
                        Some(st) => {
                            let font = sh.font(&st.font_local);
                            sh.char_pr(CharKey { height: hu(st.size).max(100), color: st.hex(), font, bold: st.bold, italic: st.italic })
                        }
                        None => sh.char_pr(CharKey { height: hu(p.size).max(100), color: "000000".into(), font: 1, bold: false, italic: false }),
                    };
                    plain.push_str(&text);
                    body.push_str(&format!(r#"<hp:run charPrIDRef="{cp}"><hp:t>{}</hp:t></hp:run>"#, esc(&text)));
                    any = true;
                }
                if !any {
                    let cp = sh.char_pr(CharKey { height: hu(p.size).max(100), color: "000000".into(), font: 1, bold: false, italic: false });
                    body.push_str(&format!(r#"<hp:run charPrIDRef="{cp}"><hp:t/></hp:run>"#));
                }
                plain.push_str("\r\n");
                body.push_str("</hp:p>");
            }
            Block::Figure { png, px, w, h, align, page_break } => {
                let s = (content_w / w.max(1.0)).min(content_h / h.max(1.0)).min(1.0);
                let pp = sh.para_pr(ParaKey { align: align_name(*align), left: 0, intent: 0, prev: 0, line: 100 });
                images.push(png.clone());
                let n = images.len();
                body.push_str(&format!(
                    r#"<hp:p id="{pid}" paraPrIDRef="{pp}" styleIDRef="0" pageBreak="{}" columnBreak="0" merged="0"><hp:run charPrIDRef="0">{}<hp:t/></hp:run></hp:p>"#,
                    *page_break as u8,
                    pic_xml(n, hu(w * s), hu(h * s), *px)
                ));
                pid += 1;
            }
        }
    }
    let header = header_xml(&sh)?;
    let mut section = section_head(flow)?;
    section.push_str(&body);
    section.push_str("</hs:sec>");

    let mut content = CONTENT.to_string();
    let items: String = (1..=images.len()).map(|n| format!(r#"<opf:item id="image{n}" href="BinData/image{n}.png" media-type="image/png" isEmbeded="1"/>"#)).collect();
    content = content.replacen(r#"<opf:item id="settings" href="settings.xml" media-type="application/xml"/>"#, &format!(r#"<opf:item id="settings" href="settings.xml" media-type="application/xml"/>{items}"#), 1);
    content = content.replacen("<opf:title/>", &format!("<opf:title>{}</opf:title>", esc(title)), 1);
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    content = content
        .replace(r#"<opf:meta name="creator" content="text"/>"#, r#"<opf:meta name="creator" content="text">PDF editor</opf:meta>"#)
        .replace(r#"<opf:meta name="CreatedDate" content="text"/>"#, &format!(r#"<opf:meta name="CreatedDate" content="text">{now}</opf:meta>"#))
        .replace(r#"<opf:meta name="ModifiedDate" content="text"/>"#, &format!(r#"<opf:meta name="ModifiedDate" content="text">{now}</opf:meta>"#));

    let preview_png = match preview {
        Some(img) => super::rgba_to_rgb_png(img)?,
        None => Vec::new(),
    };
    let prv_text: String = plain.chars().take(1000).collect();

    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let put = |zw: &mut zip::ZipWriter<std::io::Cursor<Vec<u8>>>, name: &str, data: &[u8], opts: SimpleFileOptions| -> Result<()> {
        zw.start_file(name, opts).map_err(|e| anyhow!("{e}"))?;
        zw.write_all(data)?;
        Ok(())
    };
    put(&mut zw, "mimetype", b"application/hwp+zip", stored)?;
    put(&mut zw, "version.xml", VERSION.as_bytes(), deflated)?;
    put(&mut zw, "Contents/header.xml", header.as_bytes(), deflated)?;
    put(&mut zw, "Contents/section0.xml", section.as_bytes(), deflated)?;
    put(&mut zw, "settings.xml", SETTINGS.as_bytes(), deflated)?;
    put(&mut zw, "Preview/PrvText.txt", prv_text.as_bytes(), deflated)?;
    if !preview_png.is_empty() {
        put(&mut zw, "Preview/PrvImage.png", &preview_png, stored)?;
    }
    for (i, img) in images.iter().enumerate() {
        put(&mut zw, &format!("BinData/image{}.png", i + 1), img, stored)?;
    }
    put(&mut zw, "META-INF/container.xml", CONTAINER.as_bytes(), deflated)?;
    put(&mut zw, "META-INF/container.rdf", CONTAINER_RDF.as_bytes(), deflated)?;
    put(&mut zw, "META-INF/manifest.xml", MANIFEST.as_bytes(), deflated)?;
    put(&mut zw, "Contents/content.hpf", content.as_bytes(), deflated)?;
    let cur = zw.finish().map_err(|e| anyhow!("한글 파일을 만들 수 없음: {e}"))?;
    Ok(cur.into_inner())
}
