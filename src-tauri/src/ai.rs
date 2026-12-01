//! AI summary / translation through the user's own chat service (ChatGPT, Claude, Gemini).
//!
//! The app builds the instruction plus the document text, puts it on the clipboard and opens a new
//! chat in the embedded view (see ai_view.rs). No API keys, no requests sent by the app.

use crate::commands::engine;
use pdfcore::{pages, text};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AiRequest {
    /// summarize | translate
    pub mode: String,
    pub doc_id: Option<u32>,
    pub pages: Vec<usize>,
    pub text: Option<String>,
    pub with_pdf: bool,
    pub target_lang: String,
    pub style: String,
    pub extra: String,
}

impl Default for AiRequest {
    fn default() -> Self {
        AiRequest { mode: "summarize".into(), doc_id: None, pages: vec![], text: None, with_pdf: false, target_lang: "한국어".into(), style: String::new(), extra: String::new() }
    }
}

fn system_prompt(req: &AiRequest) -> String {
    let lang = if req.target_lang.is_empty() { "한국어" } else { &req.target_lang };
    if req.mode == "translate" {
        let style = match req.style.as_str() {
            "plain" => "읽기 쉬운 자연스러운 문체로 번역하세요.",
            "bilingual" => "각 문단마다 원문을 먼저 Markdown 인용(>)으로 쓰고, 바로 아래에 번역문을 쓰세요.",
            _ => "학술 논문 문체로 번역하고, 전문 용어는 처음 나올 때만 원어를 괄호 안에 함께 쓰세요.",
        };
        format!(
            "당신은 전문 번역가입니다. 주어진 텍스트를 {lang}(으)로 정확하고 자연스럽게 번역하세요.\n\
             - 번역문만 출력하고 설명, 인사말, 주석은 붙이지 마세요.\n\
             - PDF에서 추출한 텍스트라 문장 중간에 줄바꿈이 있거나 하이픈으로 단어가 끊겨 있을 수 있으니 문단 단위로 자연스럽게 이어서 번역하세요.\n\
             - [페이지 N] 표시는 그대로 유지하세요.\n\
             - 수식, 숫자, 단위, 화학식, 유전자·단백질 이름, 참고문헌 번호, URL은 원문 그대로 두세요.\n\
             - {style}"
        )
    } else {
        format!(
            "당신은 학술 문서와 업무 문서를 정확하게 요약하는 연구 보조자입니다.\n\
             - 결과는 {lang}(으)로 작성하고 Markdown 형식(제목, 글머리표, 굵게)을 사용하세요.\n\
             - 원문에 없는 내용을 추측해서 추가하지 마세요.\n\
             - 수치, 단위, 약어, 고유명사는 원문 그대로 유지하세요.\n\
             - 인사말이나 \"요약하겠습니다\" 같은 서두 없이 바로 결과만 쓰세요."
        )
    }
}

fn user_instruction(req: &AiRequest) -> String {
    let base = if req.mode == "translate" {
        "다음 텍스트를 번역하세요.".to_string()
    } else {
        match req.style.as_str() {
            "structured" => "다음 문서를 아래 구조로 요약하세요.\n## 연구 배경 및 목적\n## 연구 방법\n## 주요 결과 (핵심 수치 포함)\n## 결론 및 의의\n## 한계점 (원문에 언급된 경우에만)".to_string(),
            "short" => "다음 문서의 핵심을 3문장 이내로 요약하세요.".to_string(),
            "detailed" => "다음 문서를 섹션별로 상세히 요약하세요. 각 섹션 제목은 ## 으로 쓰고, 중요한 수치와 근거를 포함하세요.".to_string(),
            _ => "다음 문서를 요약하세요. 첫 줄에 전체 결론을 한 문장으로 쓰고, 이어서 핵심 내용을 5~10개의 글머리표로 정리하세요.".to_string(),
        }
    };
    if req.extra.trim().is_empty() {
        base
    } else {
        format!("{base}\n\n추가 요청: {}", req.extra.trim())
    }
}

/// Prompt prepared for pasting into the chat service (uses the user's own account, no API key).
#[derive(Serialize)]
pub struct WebPrompt {
    pub prompt: String,
    /// extracted pages saved as a PDF to attach (when "그림·표 포함" is on)
    pub pdf_path: Option<String>,
    pub chars: usize,
}

#[tauri::command]
pub async fn ai_prepare(req: AiRequest) -> Result<WebPrompt, String> {
    let system = system_prompt(&req);
    let instruction = user_instruction(&req);
    let head = format!("{system}\n\n{instruction}");
    if let Some(t) = req.text.clone().filter(|t| !t.trim().is_empty()) {
        let prompt = format!("{head}\n\n<text>\n{}\n</text>", t.trim());
        return Ok(WebPrompt { chars: prompt.chars().count(), prompt, pdf_path: None });
    }
    let id = req.doc_id.ok_or("열린 문서가 없음")?;
    let pg = req.pages.clone();
    if pg.is_empty() {
        return Err("대상 페이지가 없음".into());
    }
    if req.with_pdf {
        let path = engine()
            .run(move |c| {
                let d = c.doc(id)?;
                let stem = std::path::Path::new(&d.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "문서".into());
                let (a, b) = (pg.iter().min().copied().unwrap_or(0) + 1, pg.iter().max().copied().unwrap_or(0) + 1);
                let dir = std::env::temp_dir().join("PDF editor");
                std::fs::create_dir_all(&dir)?;
                let path = dir.join(if a == b { format!("{stem}_p{a}.pdf") } else { format!("{stem}_p{a}-{b}.pdf") });
                let mut sub = pages::extract(&d.lo, &pg)?;
                pages::save_document(&mut sub, &path)?;
                Ok(path.to_string_lossy().into_owned())
            })
            .await?;
        let prompt = format!("{head}\n\n첨부한 PDF 파일이 대상 문서입니다.");
        return Ok(WebPrompt { chars: prompt.chars().count(), prompt, pdf_path: Some(path) });
    }
    let input = engine().run(move |c| text::pages_text(c.doc(id)?, &pg, true)).await?;
    if input.trim().chars().filter(|c| c.is_alphanumeric()).count() < 20 {
        return Err("추출된 텍스트가 거의 없음. 스캔 문서라면 '그림·표 포함 (PDF 파일 첨부)' 옵션을 켜고 다시 시도하세요.".into());
    }
    let tag = if req.mode == "translate" { "text" } else { "document" };
    let prompt = format!("{head}\n\n<{tag}>\n{}\n</{tag}>", input.trim());
    Ok(WebPrompt { chars: prompt.chars().count(), prompt, pdf_path: None })
}

/// One long-lived clipboard handle: on X11 the text vanishes when the handle is dropped.
fn with_clipboard<T>(f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, String>) -> Result<T, String> {
    static CB: OnceLock<Mutex<Option<arboard::Clipboard>>> = OnceLock::new();
    let mut g = CB.get_or_init(|| Mutex::new(None)).lock().unwrap();
    if g.is_none() {
        *g = Some(arboard::Clipboard::new().map_err(|e| format!("클립보드를 열 수 없음: {e}"))?);
    }
    f(g.as_mut().unwrap())
}

#[tauri::command]
pub async fn clipboard_set_text(text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || with_clipboard(|cb| cb.set_text(text).map_err(|e| format!("클립보드 복사 실패: {e}"))))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn clipboard_get_text() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| with_clipboard(|cb| cb.get_text().map_err(|_| "클립보드에 텍스트가 없음".to_string())))
        .await
        .map_err(|e| e.to_string())?
}

