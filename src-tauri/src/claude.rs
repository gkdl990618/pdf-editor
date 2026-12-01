//! Claude (Anthropic API) summary / translation with streaming.

use crate::commands::engine;
use base64::Engine as _;
use futures_util::StreamExt;
use pdfcore::{pages, text};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::ipc::Channel;

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct ClaudeRequest {
    pub req_id: String,
    /// summarize | translate
    pub mode: String,
    pub doc_id: Option<u32>,
    pub pages: Vec<usize>,
    pub text: Option<String>,
    pub with_pdf: bool,
    pub target_lang: String,
    pub style: String,
    pub model: String,
    pub extra: String,
}

impl Default for ClaudeRequest {
    fn default() -> Self {
        ClaudeRequest { req_id: String::new(), mode: "summarize".into(), doc_id: None, pages: vec![], text: None, with_pdf: false, target_lang: "한국어".into(), style: String::new(), model: "claude-sonnet-5-5".into(), extra: String::new() }
    }
}

#[derive(Serialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ClaudeEvent {
    Status { message: String },
    Delta { text: String },
    Done { input_tokens: u64, output_tokens: u64, stop_reason: String },
    Error { message: String },
}

fn cancels() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static C: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

#[tauri::command]
pub async fn claude_cancel(req_id: String) -> Result<(), String> {
    if let Some(f) = cancels().lock().unwrap().get(&req_id) {
        f.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
pub async fn claude_run(req: ClaudeRequest, on_event: Channel<ClaudeEvent>) -> Result<(), String> {
    let flag = Arc::new(AtomicBool::new(false));
    cancels().lock().unwrap().insert(req.req_id.clone(), flag.clone());
    let res = run_inner(&req, &on_event, &flag).await;
    cancels().lock().unwrap().remove(&req.req_id);
    if let Err(e) = res {
        let _ = on_event.send(ClaudeEvent::Error { message: e });
    }
    Ok(())
}

/// Quick check that the key and model work.
#[tauri::command]
pub async fn claude_test(model: String) -> Result<String, String> {
    let key = crate::settings::api_key().ok_or("API 키가 설정되지 않음")?;
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
    let body = json!({"model": model, "max_tokens": 20, "messages": [{"role": "user", "content": "Reply with: OK"}]});
    let resp = client
        .post(api_url())
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("연결 실패: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let t = resp.text().await.unwrap_or_default();
        return Err(api_error(status, &t));
    }
    Ok("연결 성공".into())
}

/// Prompt prepared for pasting into claude.ai (uses the user's subscription, no API key).
#[derive(Serialize)]
pub struct WebPrompt {
    pub prompt: String,
    /// extracted pages saved as a PDF to attach (when "그림·표 포함" is on)
    pub pdf_path: Option<String>,
    pub chars: usize,
}

#[tauri::command]
pub async fn claude_prepare_web(req: ClaudeRequest) -> Result<WebPrompt, String> {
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

fn api_url() -> String {
    let base = std::env::var("ANTHROPIC_BASE_URL").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "https://api.anthropic.com".to_string());
    format!("{}/v1/messages", base.trim_end_matches('/'))
}

fn api_error(status: u16, body: &str) -> String {
    let msg = serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| v["error"]["message"].as_str().map(|s| s.to_string())).unwrap_or_else(|| body.chars().take(300).collect());
    match status {
        401 => format!("API 키가 올바르지 않음 (401): {msg}"),
        403 => format!("이 API 키로는 사용할 수 없음 (403): {msg}"),
        404 => format!("모델을 찾을 수 없음 (404): {msg}"),
        429 => format!("요청 한도를 초과함. 잠시 후 다시 시도하세요 (429): {msg}"),
        529 | 503 => format!("Claude 서버가 혼잡함. 잠시 후 다시 시도하세요 ({status}): {msg}"),
        _ => format!("Claude API 오류 ({status}): {msg}"),
    }
}

fn system_prompt(req: &ClaudeRequest) -> String {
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

fn user_instruction(req: &ClaudeRequest) -> String {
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

/// Split text at page markers ("[페이지 N]") into chunks of at most `max` bytes.
fn chunk_text(t: &str, max: usize) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for line in t.lines() {
        if line.starts_with("[페이지 ") && !cur.trim().is_empty() {
            blocks.push(std::mem::take(&mut cur));
        }
        cur.push_str(line);
        cur.push('\n');
    }
    if !cur.trim().is_empty() {
        blocks.push(cur);
    }
    let mut parts = Vec::new();
    let mut acc = String::new();
    for b in blocks {
        if b.len() > max {
            for line in b.lines() {
                if acc.len() + line.len() > max && !acc.is_empty() {
                    parts.push(std::mem::take(&mut acc));
                }
                acc.push_str(line);
                acc.push('\n');
            }
            continue;
        }
        if acc.len() + b.len() > max && !acc.is_empty() {
            parts.push(std::mem::take(&mut acc));
        }
        acc.push_str(&b);
    }
    if !acc.trim().is_empty() {
        parts.push(acc);
    }
    parts
}

async fn run_inner(req: &ClaudeRequest, ch: &Channel<ClaudeEvent>, flag: &Arc<AtomicBool>) -> Result<(), String> {
    let key = crate::settings::api_key().ok_or("Claude API 키가 설정되지 않음. [AI] 탭의 'API 키 설정'에서 키를 입력하세요.")?;
    let model = if req.model.is_empty() { "claude-sonnet-5-5".to_string() } else { req.model.clone() };
    let mut pdf_b64: Option<String> = None;
    let mut input = req.text.clone().filter(|t| !t.trim().is_empty()).unwrap_or_default();
    if input.is_empty() {
        let id = req.doc_id.ok_or("열린 문서가 없음")?;
        let pg = req.pages.clone();
        if pg.is_empty() {
            return Err("대상 페이지가 없음".into());
        }
        if req.with_pdf {
            if pg.len() > 100 {
                return Err("PDF 원본 전송은 한 번에 100페이지까지 가능함".into());
            }
            let _ = ch.send(ClaudeEvent::Status { message: "선택한 페이지를 PDF로 준비하는 중".into() });
            let bytes = engine()
                .run(move |c| {
                    let d = c.doc(id)?;
                    let mut sub = pages::extract(&d.lo, &pg)?;
                    sub.prune_objects();
                    sub.compress();
                    let mut out = Vec::new();
                    sub.save_to(&mut out).map_err(|e| anyhow::anyhow!("{e}"))?;
                    Ok(out)
                })
                .await?;
            if bytes.len() > 30 * 1024 * 1024 {
                return Err("선택한 페이지의 PDF 크기가 너무 큼 (30MB 초과). 페이지 수를 줄이세요.".into());
            }
            pdf_b64 = Some(base64::engine::general_purpose::STANDARD.encode(bytes));
        } else {
            input = engine().run(move |c| text::pages_text(c.doc(id)?, &pg, true)).await?;
            if input.trim().chars().filter(|c| c.is_alphanumeric()).count() < 20 {
                return Err("추출된 텍스트가 거의 없음. 스캔 문서라면 '그림·표 포함 (PDF 원본 전송)' 옵션을 켜고 다시 시도하세요.".into());
            }
        }
    }
    let client = reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let system = system_prompt(req);
    let instruction = user_instruction(req);
    let (mut tin, mut tout) = (0u64, 0u64);
    let mut stop = String::new();
    if let Some(b64) = pdf_b64 {
        let content = json!([
            {"type": "document", "source": {"type": "base64", "media_type": "application/pdf", "data": b64}},
            {"type": "text", "text": instruction}
        ]);
        let _ = ch.send(ClaudeEvent::Status { message: "Claude가 문서를 읽는 중".into() });
        let max = if req.mode == "translate" { 64000 } else { 12000 };
        let (a, b, s) = stream_request(&client, &key, &model, &system, content, max, ch, flag).await?;
        tin += a;
        tout += b;
        stop = s;
    } else if req.mode == "translate" {
        let chunks = chunk_text(&input, 12000);
        let n = chunks.len();
        for (i, chunk) in chunks.iter().enumerate() {
            if flag.load(Ordering::SeqCst) {
                return Err("취소됨".into());
            }
            if n > 1 {
                let _ = ch.send(ClaudeEvent::Status { message: format!("번역 중 ({}/{})", i + 1, n) });
            }
            let content = json!([{"type": "text", "text": format!("{instruction}\n\n<text>\n{}\n</text>", chunk.trim())}]);
            let (a, b, s) = stream_request(&client, &key, &model, &system, content, 32000, ch, flag).await?;
            tin += a;
            tout += b;
            stop = s;
            if i + 1 < n {
                let _ = ch.send(ClaudeEvent::Delta { text: "\n\n".into() });
            }
        }
    } else {
        let limit = 2_400_000;
        let mut doc = input;
        if doc.len() > limit {
            let mut cut = limit;
            while !doc.is_char_boundary(cut) {
                cut -= 1;
            }
            doc.truncate(cut);
            let _ = ch.send(ClaudeEvent::Status { message: "문서가 매우 길어 앞부분만 요약함".into() });
        }
        let content = json!([{"type": "text", "text": format!("{instruction}\n\n<document>\n{doc}\n</document>")}]);
        let _ = ch.send(ClaudeEvent::Status { message: "Claude가 요약하는 중".into() });
        let max = if req.style == "detailed" { 16000 } else { 8000 };
        let (a, b, s) = stream_request(&client, &key, &model, &system, content, max, ch, flag).await?;
        tin += a;
        tout += b;
        stop = s;
    }
    let _ = ch.send(ClaudeEvent::Done { input_tokens: tin, output_tokens: tout, stop_reason: stop });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn stream_request(client: &reqwest::Client, key: &str, model: &str, system: &str, content: serde_json::Value, max_tokens: u32, ch: &Channel<ClaudeEvent>, flag: &Arc<AtomicBool>) -> Result<(u64, u64, String), String> {
    let body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": true,
        "system": system,
        "messages": [{"role": "user", "content": content}]
    });
    let resp = client
        .post(api_url())
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Claude 서버에 연결할 수 없음: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let t = resp.text().await.unwrap_or_default();
        return Err(api_error(status, &t));
    }
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    let (mut tin, mut tout) = (0u64, 0u64);
    let mut stop = String::new();
    while let Some(chunk) = stream.next().await {
        if flag.load(Ordering::SeqCst) {
            return Err("취소됨".into());
        }
        let chunk = chunk.map_err(|e| format!("응답 수신 중 연결이 끊김: {e}"))?;
        buf.extend_from_slice(&chunk);
        loop {
            let pos = buf.windows(2).position(|w| w == b"\n\n").map(|p| (p, 2)).or_else(|| buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| (p, 4)));
            let Some((pos, sep)) = pos else { break };
            let event: Vec<u8> = buf.drain(..pos + sep).collect();
            let event = String::from_utf8_lossy(&event[..pos]).into_owned();
            let mut data = String::new();
            for line in event.lines() {
                if let Some(d) = line.strip_prefix("data:") {
                    data.push_str(d.trim_start());
                }
            }
            if data.is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&data) else { continue };
            match v["type"].as_str().unwrap_or("") {
                "message_start" => {
                    tin = v["message"]["usage"]["input_tokens"].as_u64().unwrap_or(0);
                }
                "content_block_delta" => {
                    if v["delta"]["type"] == "text_delta" {
                        if let Some(t) = v["delta"]["text"].as_str() {
                            let _ = ch.send(ClaudeEvent::Delta { text: t.to_string() });
                        }
                    }
                }
                "message_delta" => {
                    tout = v["usage"]["output_tokens"].as_u64().unwrap_or(tout);
                    if let Some(s) = v["delta"]["stop_reason"].as_str() {
                        stop = s.to_string();
                    }
                }
                "error" => {
                    let m = v["error"]["message"].as_str().unwrap_or("알 수 없는 오류");
                    return Err(format!("Claude API 오류: {m}"));
                }
                _ => {}
            }
        }
    }
    Ok((tin, tout, stop))
}
