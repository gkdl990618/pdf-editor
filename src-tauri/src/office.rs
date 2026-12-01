//! Conversions that use the Office programs installed on the PC (Word, Excel, PowerPoint, 한글)
//! through COM automation, driven by short PowerShell scripts. Paths are passed in environment
//! variables, so no quoting of user paths is needed.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Copy, Default)]
pub struct OfficeStatus {
    pub word: bool,
    pub excel: bool,
    pub powerpoint: bool,
    pub hwp: bool,
}

#[cfg(windows)]
fn progid_exists(progid: &str) -> bool {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, KEY_READ};
    let path: Vec<u16> = format!("{progid}\\CLSID").encode_utf16().chain(std::iter::once(0)).collect();
    let mut key: HKEY = std::ptr::null_mut();
    unsafe {
        let ok = RegOpenKeyExW(HKEY_CLASSES_ROOT, path.as_ptr(), 0, KEY_READ, &mut key) == 0;
        if ok {
            RegCloseKey(key);
        }
        ok
    }
}

#[cfg(not(windows))]
fn progid_exists(_progid: &str) -> bool {
    false
}

pub fn status() -> OfficeStatus {
    OfficeStatus {
        word: progid_exists("Word.Application"),
        excel: progid_exists("Excel.Application"),
        powerpoint: progid_exists("PowerPoint.Application"),
        hwp: progid_exists("HWPFrame.HwpObject"),
    }
}

/// Which program converts a file of this extension to PDF.
pub fn kind_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    Some(match ext.as_str() {
        "doc" | "docx" | "docm" | "dot" | "dotx" | "rtf" | "odt" | "txt" | "htm" | "html" | "xml" => "word",
        "xls" | "xlsx" | "xlsm" | "xlsb" | "csv" | "ods" => "excel",
        "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "odp" => "powerpoint",
        "hwp" | "hwpx" | "hwt" => "hwp",
        _ => return None,
    })
}

pub fn app_name(kind: &str) -> &'static str {
    match kind {
        "word" => "Microsoft Word",
        "excel" => "Microsoft Excel",
        "powerpoint" => "Microsoft PowerPoint",
        _ => "한글(한컴오피스)",
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
const PS_HEAD: &str = r#"[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'
$in = $env:PE_IN
$out = $env:PE_OUT
"#;

const WORD_TO_PDF: &str = r#"$app = $null; $doc = $null
try {
  $app = New-Object -ComObject Word.Application
  $app.Visible = $false
  $app.DisplayAlerts = 0
  $doc = $app.Documents.Open($in, $false, $true, $false)
  $doc.ExportAsFixedFormat($out, 17)
  Write-Output 'OK'
} catch { Write-Output ('ERR:' + $_.Exception.Message); exit 1 }
finally {
  if ($doc) { try { $doc.Saved = $true; $doc.Close() } catch {} }
  if ($app) { try { $app.Quit() } catch {} }
}
"#;

const EXCEL_TO_PDF: &str = r#"$app = $null; $wb = $null
try {
  $app = New-Object -ComObject Excel.Application
  $app.Visible = $false
  $app.DisplayAlerts = $false
  $wb = $app.Workbooks.Open($in, 0, $true)
  $wb.ExportAsFixedFormat(0, $out)
  Write-Output 'OK'
} catch { Write-Output ('ERR:' + $_.Exception.Message); exit 1 }
finally {
  if ($wb) { try { $wb.Close($false) } catch {} }
  if ($app) { try { $app.Quit() } catch {} }
}
"#;

const PPT_TO_PDF: &str = r#"$app = $null; $pres = $null
try {
  $app = New-Object -ComObject PowerPoint.Application
  $pres = $app.Presentations.Open($in, -1, 0, 0)
  $pres.SaveAs($out, 32)
  Write-Output 'OK'
} catch { Write-Output ('ERR:' + $_.Exception.Message); exit 1 }
finally {
  if ($pres) { try { $pres.Close() } catch {} }
  if ($app) { try { $app.Quit() } catch {} }
}
"#;

const HWP_TO_PDF: &str = r#"$hwp = $null
try {
  $hwp = New-Object -ComObject HWPFrame.HwpObject
  try { $null = $hwp.RegisterModule('FilePathCheckDLL', 'FilePathCheckerModule') } catch {}
  $ok = $hwp.Open($in, '', 'forceopen:true;versionwarning:false')
  if ($ok -eq $false) { throw '한글에서 파일을 열 수 없음' }
  $null = $hwp.SaveAs($out, 'PDF', '')
  Write-Output 'OK'
} catch { Write-Output ('ERR:' + $_.Exception.Message); exit 1 }
finally {
  if ($hwp) { try { $hwp.Clear(1) } catch {}; try { $hwp.Quit() } catch {} }
}
"#;

/// Word's own PDF reflow (Word 2013+). The "Word will convert your PDF" prompt is switched off
/// for the conversion and the user's setting is restored afterwards.
const WORD_PDF_TO_DOCX: &str = r#"$app = $null; $doc = $null; $key = $null; $had = $false; $old = $null
try {
  $app = New-Object -ComObject Word.Application
  $app.Visible = $false
  $app.DisplayAlerts = 0
  $key = 'HKCU:\Software\Microsoft\Office\' + $app.Version + '\Word\Options'
  if (-not (Test-Path $key)) { New-Item -Path $key | Out-Null }
  $prop = Get-ItemProperty -Path $key -Name 'DisableConvertPdfWarning' -ErrorAction SilentlyContinue
  if ($prop) { $had = $true; $old = $prop.DisableConvertPdfWarning }
  Set-ItemProperty -Path $key -Name 'DisableConvertPdfWarning' -Value 1 -Type DWord
  $doc = $app.Documents.Open($in, $false, $false, $false)
  $doc.SaveAs2($out, 16)
  Write-Output 'OK'
} catch { Write-Output ('ERR:' + $_.Exception.Message); exit 1 }
finally {
  if ($doc) { try { $doc.Saved = $true; $doc.Close() } catch {} }
  if ($app) { try { $app.Quit() } catch {} }
  if ($key) {
    try {
      if ($had) { Set-ItemProperty -Path $key -Name 'DisableConvertPdfWarning' -Value $old -Type DWord }
      else { Remove-ItemProperty -Path $key -Name 'DisableConvertPdfWarning' -ErrorAction SilentlyContinue }
    } catch {}
  }
}
"#;

#[cfg(windows)]
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

#[cfg(windows)]
fn run_script(body: &str, input: &Path, output: &Path, timeout_s: u64) -> Result<(), String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = format!("{PS_HEAD}{body}");
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut child = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &base64(&utf16)])
        .env("PE_IN", input)
        .env("PE_OUT", output)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("PowerShell을 실행할 수 없음: {e}"))?;
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    let t_out = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = so.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let t_err = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = se.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if start.elapsed().as_secs() > timeout_s {
                    let _ = child.kill();
                    return Err("변환 시간이 초과됨 (프로그램이 응답하지 않음)".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(e) => return Err(format!("변환 프로그램 오류: {e}")),
        }
    };
    let out = t_out.join().unwrap_or_default();
    let err = t_err.join().unwrap_or_default();
    if status.success() && out.contains("OK") && output.exists() {
        return Ok(());
    }
    let msg = out.lines().find_map(|l| l.strip_prefix("ERR:")).map(|s| s.trim().to_string()).unwrap_or_else(|| err.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string());
    Err(if msg.is_empty() { "변환하지 못함".to_string() } else { msg })
}

#[cfg(not(windows))]
fn run_script(_body: &str, _input: &Path, _output: &Path, _timeout_s: u64) -> Result<(), String> {
    Err("UNSUPPORTED".into())
}

/// A free file name next to `src` with the given extension ("name.pdf", "name (1).pdf", …),
/// or in the temp folder when that folder is not writable.
pub fn free_path(src: &Path, ext: &str) -> PathBuf {
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "문서".into());
    let dir = src.parent().map(|p| p.to_path_buf()).unwrap_or_else(std::env::temp_dir);
    let writable = {
        let probe = dir.join(format!(".pe-write-test-{}", uuid::Uuid::new_v4()));
        let ok = std::fs::write(&probe, b"").is_ok();
        let _ = std::fs::remove_file(&probe);
        ok
    };
    let dir = if writable { dir } else { std::env::temp_dir().join("PDF editor") };
    let _ = std::fs::create_dir_all(&dir);
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 1;
    while p.exists() {
        p = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    p
}

/// Office / 한글 file → PDF next to it. Returns the PDF path.
pub fn to_pdf(input: &Path) -> Result<PathBuf, String> {
    let kind = kind_of(input).ok_or_else(|| "변환할 수 없는 파일 형식".to_string())?;
    let st = status();
    let available = match kind {
        "word" => st.word,
        "excel" => st.excel,
        "powerpoint" => st.powerpoint,
        _ => st.hwp,
    };
    if !cfg!(windows) {
        return Err("UNSUPPORTED".into());
    }
    if !available {
        return Err(format!("{}이(가) 설치되어 있지 않아 변환할 수 없음", app_name(kind)));
    }
    let out = free_path(input, "pdf");
    let script = match kind {
        "word" => WORD_TO_PDF,
        "excel" => EXCEL_TO_PDF,
        "powerpoint" => PPT_TO_PDF,
        _ => HWP_TO_PDF,
    };
    run_script(script, input, &out, 300)?;
    Ok(out)
}

/// PDF → Word document with Word's PDF reflow.
pub fn word_pdf_to_docx(input: &Path, output: &Path) -> Result<(), String> {
    if !status().word {
        return Err("Microsoft Word가 설치되어 있지 않음".into());
    }
    let _ = std::fs::remove_file(output);
    run_script(WORD_PDF_TO_DOCX, input, output, 600)
}
