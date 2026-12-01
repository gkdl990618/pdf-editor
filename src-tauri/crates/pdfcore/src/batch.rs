//! Batch editing: apply one operation to many PDF files.

use crate::compress::CompressOpts;
use crate::deco::DecoParams;
use crate::doc::read_pages;
use crate::security::Security;
use crate::util::*;
use anyhow::{anyhow, bail, Result};
use lopdf::Object;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct BatchJob {
    /// deco | security | rotate | compress | remove_annots | unlock
    pub action: String,
    pub deco: Option<DecoParams>,
    pub security: Option<Security>,
    pub rotate: i32,
    /// all | odd | even (rotate)
    pub subset: String,
    pub compress: Option<CompressOpts>,
    /// password for opening protected input files (unlock / other actions)
    pub password: String,
    pub out_dir: String,
    pub suffix: String,
    pub overwrite: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct BatchResult {
    pub input: String,
    pub output: Option<String>,
    pub error: Option<String>,
}

fn out_path(input: &Path, job: &BatchJob) -> PathBuf {
    if job.overwrite {
        return input.to_path_buf();
    }
    let dir = if job.out_dir.trim().is_empty() { input.parent().map(|p| p.to_path_buf()).unwrap_or_default() } else { PathBuf::from(&job.out_dir) };
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "문서".into());
    let suffix = if job.suffix.is_empty() { "_편집" } else { job.suffix.as_str() };
    dir.join(format!("{stem}{suffix}.pdf"))
}

fn run_one(input: &Path, job: &BatchJob) -> Result<PathBuf> {
    let pw = if job.password.is_empty() { None } else { Some(job.password.as_str()) };
    let mut lo = crate::pages::load_external(input, pw)?;
    let mut security: Option<&Security> = None;
    match job.action.as_str() {
        "deco" => {
            let p = job.deco.as_ref().ok_or_else(|| anyhow!("꾸미기 설정이 없음"))?;
            let pages = read_pages(&lo)?;
            crate::deco::apply(&mut lo, &pages, p)?;
        }
        "security" => {
            security = Some(job.security.as_ref().ok_or_else(|| anyhow!("보안 설정이 없음"))?);
        }
        "rotate" => {
            let pages = read_pages(&lo)?;
            let idx: Vec<usize> = (0..pages.len())
                .filter(|i| match job.subset.as_str() {
                    "odd" => i % 2 == 0,
                    "even" => i % 2 == 1,
                    _ => true,
                })
                .collect();
            crate::pages::rotate_pages(&mut lo, &pages, &idx, job.rotate)?;
        }
        "compress" => {
            crate::compress::compress_document(&mut lo, &job.compress.clone().unwrap_or_default())?;
        }
        "remove_annots" => {
            let ids: Vec<lopdf::ObjectId> = lo.get_pages().values().copied().collect();
            for pid in ids {
                let keep: Vec<Object> = {
                    let page = get_dict(&lo, pid)?;
                    match dict_get(&lo, page, b"Annots") {
                        Some(Object::Array(a)) => a
                            .iter()
                            .filter(|o| {
                                let st = deref(&lo, o).as_dict().ok().and_then(|d| d.get(b"Subtype").ok()).and_then(|s| s.as_name().ok()).map(|n| n.to_vec()).unwrap_or_default();
                                st == b"Link" || st == b"Widget"
                            })
                            .cloned()
                            .collect(),
                        _ => continue,
                    }
                };
                get_dict_mut(&mut lo, pid)?.set("Annots", Object::Array(keep));
            }
        }
        "unlock" => {} // opening with the password and saving again removes the protection
        other => bail!("알 수 없는 작업: {other}"),
    }
    crate::doc::set_producer(&mut lo);
    lo.prune_objects();
    lo.compress();
    let bytes = match security {
        Some(s) => crate::security::encrypted_bytes(&lo, s)?,
        None => crate::compress::save_compact(&mut lo, true)?,
    };
    let out = out_path(input, job);
    crate::doc::write_atomic(&out, &bytes)?;
    Ok(out)
}

/// Run `job` on every file; `progress(done, total, current file)`.
pub fn run(files: &[String], job: &BatchJob, mut progress: impl FnMut(usize, usize, &str)) -> Vec<BatchResult> {
    let mut out = Vec::new();
    for (i, f) in files.iter().enumerate() {
        progress(i, files.len(), f);
        let r = run_one(Path::new(f), job);
        out.push(match r {
            Ok(p) => BatchResult { input: f.clone(), output: Some(p.to_string_lossy().into_owned()), error: None },
            Err(e) => BatchResult { input: f.clone(), output: None, error: Some(format!("{e:#}")) },
        });
    }
    progress(files.len(), files.len(), "");
    out
}
