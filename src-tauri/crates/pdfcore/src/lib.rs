//! PDF engine for "PDF editor".
//! lopdf (pure Rust) is used for every modification; PDFium renders and extracts text.

pub mod annots;
pub mod batch;
pub mod clip;
pub mod compare;
pub mod compress;
pub mod content;
pub mod convert;
pub mod deco;
pub mod doc;
pub mod fonts;
pub mod forms;
pub mod images;
pub mod objects;
pub mod ocr;
pub mod outline;
pub mod pages;
pub mod print;
pub mod geom;
pub mod render;
pub mod security;
pub mod text;
pub mod textedit;
pub mod util;

use anyhow::{anyhow, Result};
use doc::{Doc, OpenError};
use pdfium_render::prelude::*;
use std::collections::HashMap;
use std::path::Path;

pub struct Core {
    pub pdfium: &'static Pdfium,
    pub docs: HashMap<u32, Doc>,
    next_id: u32,
}

impl Core {
    /// `lib_dir`: folder containing pdfium.dll / libpdfium.so
    pub fn new(lib_dir: &Path) -> Result<Core> {
        let path = Pdfium::pdfium_platform_library_name_at_path(lib_dir);
        let bindings = Pdfium::bind_to_library(&path)
            .or_else(|_| Pdfium::bind_to_system_library())
            .map_err(|e| anyhow!("PDFium 라이브러리를 불러올 수 없음 ({}): {e:?}", path.display()))?;
        let pdfium: &'static Pdfium = Box::leak(Box::new(Pdfium::new(bindings)));
        Ok(Core { pdfium, docs: HashMap::new(), next_id: 1 })
    }

    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn open(&mut self, path: &Path, password: Option<&str>) -> Result<&mut Doc, OpenError> {
        let id = self.alloc_id();
        let d = Doc::open(self.pdfium, id, path, password)?;
        self.docs.insert(id, d);
        Ok(self.docs.get_mut(&id).unwrap())
    }

    pub fn insert(&mut self, d: Doc) -> &mut Doc {
        let id = d.id;
        self.docs.insert(id, d);
        self.docs.get_mut(&id).unwrap()
    }

    pub fn doc(&mut self, id: u32) -> Result<&mut Doc> {
        self.docs.get_mut(&id).ok_or_else(|| anyhow!("문서를 찾을 수 없음 (id {id})"))
    }

    pub fn close(&mut self, id: u32) {
        self.docs.remove(&id);
    }
}

pub use image;
pub use lopdf as lopdf_reexport;
