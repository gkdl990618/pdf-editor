//! Native Windows printing.
//!
//! The Windows print dialog picks the printer, paper, copies and duplex. PDFium then renders every
//! page straight into the printer device context, so text and drawings stay vector and no page
//! bitmaps have to be prepared or previewed first.

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct PrintOpts {
    /// zero-based page indices in print order
    pub pages: Vec<usize>,
    /// "fit" (scale to the printable area), "shrink" (only shrink larger pages), "actual" (100 %)
    pub fit: String,
    /// rotate landscape pages on portrait paper (and the reverse)
    pub auto_rotate: bool,
    pub annots: bool,
}

impl Default for PrintOpts {
    fn default() -> Self {
        PrintOpts { pages: vec![], fit: "fit".into(), auto_rotate: true, annots: true }
    }
}

/// What the user chose in the Windows print dialog.
#[derive(Debug)]
pub struct PrinterJob {
    pub hdc: isize,
    /// copies the application must produce itself (1 when the driver makes the copies)
    pub copies: u32,
    pub collate: bool,
    pub printer: String,
}

#[cfg(any(windows, winprint_check))]
mod imp {
    use super::{PrintOpts, PrinterJob};
    use crate::doc::Doc;
    use anyhow::{anyhow, bail, Result};
    use pdfium_render::prelude::*;
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
    use windows_sys::Win32::Graphics::Gdi::{DeleteDC, GetDeviceCaps, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, VERTRES};
    use windows_sys::Win32::Storage::Xps::{AbortDoc, EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        PrintDlgExW, PD_COLLATE, PD_HIDEPRINTTOFILE, PD_NOCURRENTPAGE, PD_NOPAGENUMS, PD_NOSELECTION, PD_RESULT_PRINT, PD_RETURNDC, PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGEXW, PRINTPAGERANGE, START_PAGE_GENERAL,
    };

    const FPDF_ANNOT: i32 = 0x01;
    const FPDF_PRINTING: i32 = 0x800;

    type RenderPageFn = unsafe extern "system" fn(HDC, FPDF_PAGE, i32, i32, i32, i32, i32, i32);

    /// Initialise COM on the calling thread (printer drivers may show their own dialogs).
    pub fn com_init() {
        unsafe {
            CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn devnames_printer(h: HGLOBAL) -> String {
        if h.is_null() {
            return String::new();
        }
        let p = GlobalLock(h) as *const u16;
        if p.is_null() {
            return String::new();
        }
        // DEVNAMES: wDriverOffset, wDeviceOffset, wOutputOffset, wDefault (offsets in characters)
        let mut i = *p.add(1) as usize;
        let mut name = Vec::new();
        while name.len() < 512 {
            let c = *p.add(i);
            if c == 0 {
                break;
            }
            name.push(c);
            i += 1;
        }
        GlobalUnlock(h);
        String::from_utf16_lossy(&name)
    }

    /// Shows the Windows print dialog owned by `owner`. `Ok(None)` when the user cancels.
    pub fn choose_printer(owner: isize) -> Result<Option<PrinterJob>> {
        let worker = std::thread::spawn(move || -> Result<Option<PrinterJob>> {
            unsafe {
                CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
                let mut pd: PRINTDLGEXW = std::mem::zeroed();
                pd.lStructSize = std::mem::size_of::<PRINTDLGEXW>() as u32;
                pd.hwndOwner = owner as HWND;
                pd.Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION | PD_NOCURRENTPAGE | PD_USEDEVMODECOPIESANDCOLLATE | PD_HIDEPRINTTOFILE;
                pd.nCopies = 1;
                pd.nStartPage = START_PAGE_GENERAL;
                // page ranges are chosen in the editor (PD_NOPAGENUMS); a valid buffer keeps old drivers happy
                let mut ranges = [PRINTPAGERANGE { nFromPage: 1, nToPage: 1 }];
                pd.lpPageRanges = ranges.as_mut_ptr();
                pd.nMaxPageRanges = 1;
                pd.nMinPage = 1;
                pd.nMaxPage = 1;
                let hr = PrintDlgExW(&mut pd);
                let res = if hr != 0 {
                    Err(anyhow!("Windows 인쇄 창을 열 수 없음 (0x{:08X})", hr as u32))
                } else if pd.dwResultAction != PD_RESULT_PRINT {
                    if !pd.hDC.is_null() {
                        DeleteDC(pd.hDC);
                    }
                    Ok(None)
                } else if pd.hDC.is_null() {
                    Err(anyhow!("선택한 프린터를 열 수 없음"))
                } else {
                    Ok(Some(PrinterJob { hdc: pd.hDC as isize, copies: pd.nCopies.max(1), collate: pd.Flags & PD_COLLATE != 0, printer: devnames_printer(pd.hDevNames) }))
                };
                if !pd.hDevMode.is_null() {
                    GlobalFree(pd.hDevMode);
                }
                if !pd.hDevNames.is_null() {
                    GlobalFree(pd.hDevNames);
                }
                CoUninitialize();
                res
            }
        });
        worker.join().map_err(|_| anyhow!("Windows 인쇄 창에서 오류가 발생함"))?
    }

    fn render_page_fn() -> Result<RenderPageFn> {
        unsafe {
            let name = wide("pdfium.dll");
            let module = GetModuleHandleW(name.as_ptr());
            if module.is_null() {
                bail!("PDFium 라이브러리를 찾을 수 없음");
            }
            let f = GetProcAddress(module, b"FPDF_RenderPage\0".as_ptr()).ok_or_else(|| anyhow!("PDFium에 인쇄 기능(FPDF_RenderPage)이 없음"))?;
            Ok(std::mem::transmute::<unsafe extern "system" fn() -> isize, RenderPageFn>(f))
        }
    }

    /// Print `o.pages` of `doc` to the printer chosen in [choose_printer]. Always releases the DC.
    pub fn print_pages(doc: &Doc, job: &PrinterJob, name: &str, o: &PrintOpts, mut progress: impl FnMut(usize, usize)) -> Result<()> {
        let hdc = job.hdc as HDC;
        let result = (|| -> Result<()> {
            if o.pages.is_empty() {
                bail!("인쇄할 페이지가 없음");
            }
            let render = render_page_fn()?;
            let b = doc.pdf().bindings();
            let fdoc = unsafe { b.FPDF_LoadMemDocument64(doc.current_bytes(), None) };
            if fdoc.is_null() {
                bail!("인쇄할 문서를 준비하지 못함");
            }
            let out = (|| -> Result<()> {
                let doc_name = wide(name);
                let di = DOCINFOW { cbSize: std::mem::size_of::<DOCINFOW>() as i32, lpszDocName: doc_name.as_ptr(), lpszOutput: null(), lpszDatatype: null(), fwType: 0 };
                if unsafe { StartDocW(hdc, &di) } <= 0 {
                    bail!("인쇄를 시작하지 못함 (취소했거나 프린터를 사용할 수 없음)");
                }
                let cap = |i: u32| unsafe { GetDeviceCaps(hdc, i as i32) } as f32;
                let (dpx, dpy) = (cap(LOGPIXELSX).max(1.0), cap(LOGPIXELSY).max(1.0));
                let (aw, ah) = (cap(HORZRES).max(1.0), cap(VERTRES).max(1.0));
                let (paper_w, paper_h) = (cap(PHYSICALWIDTH), cap(PHYSICALHEIGHT));
                let (off_x, off_y) = (cap(PHYSICALOFFSETX), cap(PHYSICALOFFSETY));
                // copies the driver could not make itself
                let seq: Vec<usize> = match (job.copies, job.collate) {
                    (1, _) => o.pages.clone(),
                    (n, true) => (0..n).flat_map(|_| o.pages.iter().copied()).collect(),
                    (n, false) => o.pages.iter().flat_map(|&p| std::iter::repeat(p).take(n as usize)).collect(),
                };
                let total = seq.len();
                let flags = FPDF_PRINTING | if o.annots { FPDF_ANNOT } else { 0 };
                for (k, &p) in seq.iter().enumerate() {
                    progress(k, total);
                    let page = unsafe { b.FPDF_LoadPage(fdoc, p as i32) };
                    if page.is_null() {
                        unsafe { AbortDoc(hdc) };
                        bail!("{}쪽을 불러오지 못함", p + 1);
                    }
                    // page size in points, /Rotate already applied
                    let (pw, ph) = unsafe { (b.FPDF_GetPageWidthF(page), b.FPDF_GetPageHeightF(page)) };
                    let rotate = if o.auto_rotate && (pw - ph).abs() > 1.0 && (pw > ph) != (aw > ah) { 1 } else { 0 };
                    let (cw, ch) = if rotate == 1 { (ph, pw) } else { (pw, ph) };
                    let (mut w, mut h) = (cw / 72.0 * dpx, ch / 72.0 * dpy);
                    let s = match o.fit.as_str() {
                        "actual" => 1.0,
                        "shrink" => (aw / w).min(ah / h).min(1.0),
                        _ => (aw / w).min(ah / h),
                    };
                    w *= s;
                    h *= s;
                    // centre on the paper for 100 %, on the printable area otherwise
                    let (x, y) = if o.fit == "actual" && paper_w > 0.0 && paper_h > 0.0 { ((paper_w - w) / 2.0 - off_x, (paper_h - h) / 2.0 - off_y) } else { ((aw - w) / 2.0, (ah - h) / 2.0) };
                    if unsafe { StartPage(hdc) } <= 0 {
                        unsafe {
                            b.FPDF_ClosePage(page);
                            AbortDoc(hdc);
                        }
                        bail!("인쇄가 취소되었거나 프린터 오류가 발생함");
                    }
                    unsafe {
                        render(hdc, page, x.round() as i32, y.round() as i32, w.round().max(1.0) as i32, h.round().max(1.0) as i32, rotate, flags);
                        b.FPDF_ClosePage(page);
                    }
                    if unsafe { EndPage(hdc) } <= 0 {
                        unsafe { AbortDoc(hdc) };
                        bail!("인쇄가 취소되었거나 프린터 오류가 발생함");
                    }
                }
                if unsafe { EndDoc(hdc) } <= 0 {
                    bail!("인쇄를 마치지 못함");
                }
                progress(total, total);
                Ok(())
            })();
            unsafe { b.FPDF_CloseDocument(fdoc) };
            out
        })();
        unsafe {
            DeleteDC(hdc);
        }
        result
    }
}

#[cfg(any(windows, winprint_check))]
pub use imp::{choose_printer, com_init, print_pages};

#[cfg(not(any(windows, winprint_check)))]
pub fn com_init() {}
