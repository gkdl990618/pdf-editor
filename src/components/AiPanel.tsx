import React, { useEffect, useMemo, useRef, useState } from "react";
import * as I from "@fluentui/react-icons";
import { Button, Dropdown, Option, Checkbox, Textarea, Input, Spinner, Tab, TabList, MessageBar, MessageBarBody, Tooltip } from "@fluentui/react-components";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, errMsg } from "../api";
import { useApp, saveSettings, openDialog, toast, uid, copyText } from "../store";
import { selectedText, createAnnot, pickSave } from "../actions";
import { parseRanges } from "./common";
import { MODELS } from "./Ribbon";

const LANGS = ["한국어", "English", "日本語", "中文(简体)", "Español", "Deutsch", "Français"];
const SUM_STYLES = [
  { id: "bullets", label: "핵심 요약 (결론 + 요점)" },
  { id: "structured", label: "논문 구조형 (배경·방법·결과·결론)" },
  { id: "short", label: "3문장 요약" },
  { id: "detailed", label: "섹션별 상세 요약" },
];
const TR_STYLES = [
  { id: "academic", label: "학술체 (전문 용어 원어 병기)" },
  { id: "plain", label: "쉬운 문체" },
  { id: "bilingual", label: "원문 대조 (문단별)" },
];

export default function AiPanel() {
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const prefill = useApp((s) => s.aiPrefill);
  const cfg = useApp((s) => s.settings.claude);
  const [hasKey, setHasKey] = useState<boolean | null>(null);
  const [mode, setMode] = useState<"summarize" | "translate">("summarize");
  const [scope, setScope] = useState<"selection" | "current" | "range" | "all">("all");
  const [range, setRange] = useState("");
  const [selText, setSelText] = useState("");
  const [extra, setExtra] = useState("");
  const [out, setOut] = useState("");
  const [status, setStatus] = useState("");
  const [running, setRunning] = useState(false);
  const [usage, setUsage] = useState<{ i: number; o: number } | null>(null);
  const [error, setError] = useState("");
  const [webSent, setWebSent] = useState<{ pdf: string | null } | null>(null);
  const reqId = useRef("");
  const buf = useRef("");
  const raf = useRef(0);

  const refreshKey = () => api.hasApiKey().then(setHasKey).catch(() => setHasKey(false));
  useEffect(() => {
    refreshKey();
    const t = setInterval(refreshKey, 4000);
    return () => clearInterval(t);
  }, []);

  useEffect(() => {
    if (!prefill) return;
    setMode(prefill.mode);
    if (prefill.text) {
      setSelText(prefill.text);
      setScope("selection");
      setTimeout(() => runNow(prefill.mode, "selection", prefill.text), 50);
    } else {
      selectedText().then((s) => {
        if (s?.text) {
          setSelText(s.text);
          setScope("selection");
        } else if (scope === "selection") setScope("all");
      });
    }
  }, [prefill?.ts]);

  const setCfg = (p: Partial<typeof cfg>) => saveSettings({ claude: { ...cfg, ...p } });
  const web = cfg.method !== "api";

  const pagesFor = (sc: string): number[] => {
    if (!d) return [];
    const n = d.info.pages.length;
    if (sc === "current") return [d.page];
    if (sc === "range") return parseRanges(range, n);
    return Array.from({ length: n }, (_, i) => i);
  };

  async function runNow(m = mode, sc = scope, text = selText) {
    if (!d) return;
    if (web) return runWeb(m, sc, text);
    if (!hasKey) {
      openDialog("apikey");
      return;
    }
    const pages = pagesFor(sc);
    if (sc !== "selection" && !pages.length) {
      toast("페이지 범위를 확인하세요", "error");
      return;
    }
    if (sc === "selection" && !text.trim()) {
      toast("선택한 텍스트가 없습니다. 문서에서 텍스트를 드래그한 뒤 다시 시도하세요.", "error");
      return;
    }
    const id = uid();
    reqId.current = id;
    buf.current = "";
    setOut("");
    setError("");
    setUsage(null);
    setStatus("요청을 보내는 중");
    setRunning(true);
    const req = {
      req_id: id,
      mode: m,
      doc_id: d.info.id,
      pages,
      text: sc === "selection" ? text : null,
      with_pdf: sc !== "selection" && cfg.withPdf,
      target_lang: cfg.targetLang,
      style: m === "summarize" ? cfg.summaryStyle : cfg.translateStyle,
      model: cfg.model,
      extra,
    };
    try {
      await api.claudeRun(req, (e) => {
        if (reqId.current !== id) return;
        if (e.type === "status") setStatus(e.message);
        else if (e.type === "delta") {
          buf.current += e.text;
          setStatus("");
          if (!raf.current)
            raf.current = requestAnimationFrame(() => {
              raf.current = 0;
              setOut(buf.current);
            });
        } else if (e.type === "done") {
          setOut(buf.current);
          setUsage({ i: e.input_tokens, o: e.output_tokens });
          setStatus(e.stop_reason === "max_tokens" ? "출력 길이 한도에 도달해 일부만 표시되었습니다" : "");
          setRunning(false);
        } else if (e.type === "error") {
          setError(e.message);
          setStatus("");
          setRunning(false);
        }
      });
    } catch (e) {
      setError(errMsg(e));
      setRunning(false);
    }
  }

  async function runWeb(m: string, sc: string, text: string) {
    if (!d) return;
    const pages = pagesFor(sc);
    if (sc !== "selection" && !pages.length) {
      toast("페이지 범위를 확인하세요", "error");
      return;
    }
    if (sc === "selection" && !text.trim()) {
      toast("선택한 텍스트가 없습니다. 문서에서 텍스트를 드래그한 뒤 다시 시도하세요.", "error");
      return;
    }
    setError("");
    setUsage(null);
    setRunning(true);
    setStatus("내용을 준비하는 중");
    try {
      const r = await api.claudePrepareWeb({
        mode: m,
        doc_id: d.info.id,
        pages,
        text: sc === "selection" ? text : null,
        with_pdf: sc !== "selection" && cfg.withPdf,
        target_lang: cfg.targetLang,
        style: m === "summarize" ? cfg.summaryStyle : cfg.translateStyle,
        extra,
      });
      await api.clipboardSetText(r.prompt);
      if (r.pdf_path) await revealItemInDir(r.pdf_path).catch(() => {});
      await openUrl("https://claude.ai/new");
      setWebSent({ pdf: r.pdf_path });
      setOut("");
      setStatus("");
      if (r.chars > 350_000) toast("문서가 길어 Claude.ai에서 한 번에 처리하지 못할 수 있습니다. 페이지 범위를 나눠서 해보세요.", "info");
    } catch (e) {
      setError(errMsg(e));
      setStatus("");
    }
    setRunning(false);
  }

  const importAnswer = async () => {
    try {
      const t = await api.clipboardGetText();
      if (!t.trim()) throw new Error("클립보드에 텍스트가 없음");
      setOut(t);
      setWebSent(null);
    } catch (e) {
      toast(errMsg(e), "error");
    }
  };

  const stop = () => {
    api.claudeCancel(reqId.current).catch(() => {});
    reqId.current = "";
    setRunning(false);
    setStatus("중지했습니다");
  };

  const html = useMemo(() => DOMPurify.sanitize(marked.parse(out || "", { async: false }) as string), [out]);
  const model = MODELS.find((m) => m.id === cfg.model) ?? MODELS[0];
  const cost = usage ? (usage.i * model.inP + usage.o * model.outP) / 1_000_000 : 0;

  if (!d) return <div className="muted" style={{ padding: 14 }}>문서를 열면 Claude로 요약하거나 번역할 수 있습니다.</div>;

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      <div style={{ padding: "8px 12px 0" }}>
        <TabList size="small" selectedValue={mode} onTabSelect={(_, v) => setMode(v.value as "summarize" | "translate")}>
          <Tab value="summarize" icon={<I.SparkleRegular />}>요약</Tab>
          <Tab value="translate" icon={<I.TranslateRegular />}>번역</Tab>
        </TabList>
      </div>
      <div style={{ padding: "8px 12px", display: "flex", flexDirection: "column", gap: 8, borderBottom: "1px solid #EEE8F7" }}>
        <div className="row">
          <span className="muted" style={{ width: 44 }}>방식</span>
          <Dropdown size="small" style={{ minWidth: 150, flex: 1 }} value={web ? "Claude.ai (구독, 추가 비용 없음)" : "API (API 키 필요)"} selectedOptions={[web ? "web" : "api"]} onOptionSelect={(_, v) => { setCfg({ method: v.optionValue as "web" | "api" }); setWebSent(null); }}>
            <Option value="web">Claude.ai (구독, 추가 비용 없음)</Option>
            <Option value="api">API (API 키 필요)</Option>
          </Dropdown>
        </div>
        {!web && hasKey === false && (
          <MessageBar intent="warning">
            <MessageBarBody>
              Claude API 키가 필요합니다. <Button size="small" appearance="transparent" onClick={() => openDialog("apikey")}>API 키 설정</Button>
            </MessageBarBody>
          </MessageBar>
        )}
        <div className="row">
          <span className="muted" style={{ width: 44 }}>대상</span>
          <Dropdown size="small" style={{ minWidth: 150, flex: 1 }} value={{ selection: "선택한 텍스트", current: "현재 페이지", range: "페이지 범위", all: "전체 문서" }[scope]} selectedOptions={[scope]} onOptionSelect={(_, v) => {
            const sc = v.optionValue as typeof scope;
            setScope(sc);
            if (sc === "selection") selectedText().then((s) => s?.text && setSelText(s.text));
          }}>
            <Option value="selection">선택한 텍스트</Option>
            <Option value="current">현재 페이지</Option>
            <Option value="range">페이지 범위</Option>
            <Option value="all">전체 문서</Option>
          </Dropdown>
        </div>
        {scope === "range" && <Input size="small" placeholder={`예: 1-5, 8 (전체 ${d.info.pages.length}쪽)`} value={range} onChange={(_, v) => setRange(v.value)} />}
        {scope === "selection" && (
          <div style={{ fontSize: 11.5, color: "#5b4c75", background: "#F7F4FD", border: "1px solid #EEE8F7", borderRadius: 4, padding: 6, maxHeight: 72, overflow: "auto", userSelect: "text" }}>
            {selText || "문서에서 텍스트를 드래그해 선택하세요."}
          </div>
        )}
        <div className="row">
          <span className="muted" style={{ width: 44 }}>{mode === "summarize" ? "형식" : "문체"}</span>
          {mode === "summarize" ? (
            <Dropdown size="small" style={{ minWidth: 150, flex: 1 }} value={SUM_STYLES.find((x) => x.id === cfg.summaryStyle)?.label} selectedOptions={[cfg.summaryStyle]} onOptionSelect={(_, v) => setCfg({ summaryStyle: v.optionValue as string })}>
              {SUM_STYLES.map((x) => <Option key={x.id} value={x.id}>{x.label}</Option>)}
            </Dropdown>
          ) : (
            <Dropdown size="small" style={{ minWidth: 150, flex: 1 }} value={TR_STYLES.find((x) => x.id === cfg.translateStyle)?.label} selectedOptions={[cfg.translateStyle]} onOptionSelect={(_, v) => setCfg({ translateStyle: v.optionValue as string })}>
              {TR_STYLES.map((x) => <Option key={x.id} value={x.id}>{x.label}</Option>)}
            </Dropdown>
          )}
        </div>
        <div className="row">
          <span className="muted" style={{ width: 44 }}>{mode === "summarize" ? "언어" : "번역 언어"}</span>
          <Dropdown size="small" style={{ minWidth: 150, flex: 1 }} value={cfg.targetLang} selectedOptions={[cfg.targetLang]} onOptionSelect={(_, v) => setCfg({ targetLang: v.optionValue as string })}>
            {LANGS.map((l) => <Option key={l} value={l}>{l}</Option>)}
          </Dropdown>
        </div>
        {scope !== "selection" && (
          <Tooltip content={web ? "선택한 페이지를 PDF 파일로 만들어 폴더를 열어 줍니다. Claude.ai 창에 끌어다 놓으세요. 스캔 문서나 그림·표가 중요한 문서에 사용합니다." : "스캔 문서나 그림·표가 중요한 문서에 사용합니다. 페이지를 PDF 그대로 보내므로 비용이 더 듭니다 (최대 100쪽)."} relationship="description">
            <Checkbox label={web ? "그림·표 포함 (PDF 파일 첨부)" : "그림·표 포함 (PDF 원본 전송)"} checked={cfg.withPdf} onChange={(_, v) => setCfg({ withPdf: !!v.checked })} />
          </Tooltip>
        )}
        <Textarea size="small" placeholder="추가 요청 (선택 사항) 예: 실험 조건 위주로 정리" value={extra} onChange={(_, v) => setExtra(v.value)} resize="vertical" />
        <div className="row" style={{ justifyContent: "space-between" }}>
          {web ? (
            <Button size="small" appearance="subtle" icon={<I.ClipboardPasteRegular />} onClick={importAnswer}>답변 가져오기</Button>
          ) : (
            <span className="muted">{model.label.replace(/ \(.*\)/, "")}</span>
          )}
          {running ? (
            <Button appearance="secondary" icon={<I.StopRegular />} onClick={stop}>중지</Button>
          ) : (
            <Button appearance="primary" icon={mode === "summarize" ? <I.SparkleRegular /> : <I.TranslateRegular />} onClick={() => runNow()} disabled={!web && hasKey === false}>
              {web ? (mode === "summarize" ? "Claude.ai로 요약" : "Claude.ai로 번역") : mode === "summarize" ? "요약하기" : "번역하기"}
            </Button>
          )}
        </div>
      </div>
      <div style={{ flex: 1, overflow: "auto", padding: "10px 14px" }}>
        {error && (
          <MessageBar intent="error" style={{ marginBottom: 8 }}>
            <MessageBarBody>{error}</MessageBarBody>
          </MessageBar>
        )}
        {status && (
          <div className="row" style={{ color: "#6A4AAD", marginBottom: 8 }}>
            {running && <Spinner size="extra-tiny" />} {status}
          </div>
        )}
        {webSent && !out && (
          <div className="web-steps">
            <b>Claude.ai 창이 열렸습니다</b>
            <ol>
              {webSent.pdf && <li>열린 폴더의 PDF 파일을 Claude.ai 입력창에 끌어다 놓기</li>}
              <li>입력창에서 <b>Ctrl+V</b>로 붙여넣고 Enter</li>
              <li>답변 아래의 복사 버튼 클릭</li>
              <li>여기서 <b>[답변 가져오기]</b> 클릭 → 노트로 추가·파일 저장 가능</li>
            </ol>
            <div className="row" style={{ gap: 6 }}>
              <Button size="small" icon={<I.ClipboardPasteRegular />} appearance="primary" onClick={importAnswer}>답변 가져오기</Button>
              <Button size="small" appearance="subtle" onClick={() => runNow()}>다시 복사</Button>
            </div>
          </div>
        )}
        {out ? <div className="md" dangerouslySetInnerHTML={{ __html: html }} /> : !running && !error && !webSent && <div className="muted">{web ? "버튼을 누르면 내용이 복사되고 Claude.ai가 열립니다. 답변은 [답변 가져오기]로 이 패널에 가져올 수 있습니다." : "결과가 여기에 표시됩니다."}</div>}
      </div>
      {out && !running && (
        <div style={{ borderTop: "1px solid #EEE8F7", padding: "6px 10px", display: "flex", alignItems: "center", gap: 4, flexWrap: "wrap" }}>
          <Button size="small" appearance="subtle" icon={<I.CopyRegular />} onClick={() => copyText(out).then(() => toast("복사했습니다", "success"))}>복사</Button>
          <Button size="small" appearance="subtle" icon={<I.NoteRegular />} onClick={async () => { await createAnnot(d.page, { kind: "note", points: [[20, 20]], contents: out, color: "#FFC107" }); toast("현재 페이지에 노트로 추가했습니다", "success"); }}>노트로 추가</Button>
          <Button size="small" appearance="subtle" icon={<I.SaveRegular />} onClick={async () => { const p = await pickSave(`${d.info.name.replace(/\.pdf$/i, "")}_${mode === "summarize" ? "요약" : "번역"}.md`, [{ name: "Markdown", extensions: ["md"] }, { name: "텍스트", extensions: ["txt"] }]); if (p) { try { await api.writeText(p, out); toast("저장했습니다", "success"); } catch (e) { toast(errMsg(e), "error"); } } }}>파일로 저장</Button>
          {usage && <span className="muted" style={{ marginLeft: "auto" }}>입력 {usage.i.toLocaleString()} · 출력 {usage.o.toLocaleString()} 토큰 (약 ${cost.toFixed(3)})</span>}
        </div>
      )}
    </div>
  );
}
