import React, { useEffect, useMemo, useRef, useState } from "react";
import * as I from "@fluentui/react-icons";
import { Button, Dropdown, Option, Checkbox, Textarea, Input, Spinner, Tab, TabList, MessageBar, MessageBarBody, Tooltip } from "@fluentui/react-components";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { api, errMsg } from "../api";
import { useApp, saveSettings, openDialog, toast, uid, copyText, type DocView } from "../store";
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
const SCOPES = { selection: "선택한 텍스트", current: "현재 페이지", range: "페이지 범위", all: "전체 문서" };
type Scope = keyof typeof SCOPES;
type Mode = "summarize" | "translate";
type Cfg = ReturnType<typeof useApp.getState>["settings"]["claude"];

export default function AiPanel() {
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const cfg = useApp((s) => s.settings.claude);
  const web = cfg.method !== "api";
  if (web) return <WebPanel d={d} cfg={cfg} />;
  if (!d) return <div className="muted" style={{ padding: 14 }}>문서를 열면 Claude로 요약하거나 번역할 수 있습니다.</div>;
  return <ApiPanel d={d} cfg={cfg} />;
}

const setCfg = (p: Partial<Cfg>) => saveSettings({ claude: { ...useApp.getState().settings.claude, ...p } });

function pagesFor(d: DocView, sc: Scope, range: string): number[] {
  const n = d.info.pages.length;
  if (sc === "current") return [d.page];
  if (sc === "range") return parseRanges(range, n);
  return Array.from({ length: n }, (_, i) => i);
}

function ScopePicker({ scope, setScope, setSelText, style }: { scope: Scope; setScope: (s: Scope) => void; setSelText: (s: string) => void; style?: React.CSSProperties }) {
  return (
    <Dropdown size="small" style={{ minWidth: 0, flex: 1, ...style }} value={SCOPES[scope]} selectedOptions={[scope]} onOptionSelect={(_, v) => {
      const sc = v.optionValue as Scope;
      setScope(sc);
      if (sc === "selection") selectedText().then((s) => s?.text && setSelText(s.text));
    }}>
      {(Object.keys(SCOPES) as Scope[]).map((k) => <Option key={k} value={k}>{SCOPES[k]}</Option>)}
    </Dropdown>
  );
}

/** Style, language, PDF option and extra request (shared by both modes). */
function Options({ cfg, mode, scope, extra, setExtra, web }: { cfg: Cfg; mode: Mode; scope: Scope; extra: string; setExtra: (s: string) => void; web: boolean }) {
  return (
    <>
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
        <span className="muted" style={{ width: 44 }}>{mode === "summarize" ? "언어" : "번역어"}</span>
        <Dropdown size="small" style={{ minWidth: 150, flex: 1 }} value={cfg.targetLang} selectedOptions={[cfg.targetLang]} onOptionSelect={(_, v) => setCfg({ targetLang: v.optionValue as string })}>
          {LANGS.map((l) => <Option key={l} value={l}>{l}</Option>)}
        </Dropdown>
      </div>
      {scope !== "selection" && (
        <Tooltip content={web ? "선택한 페이지를 PDF 파일로 만들고 폴더를 열어 줍니다. 그 파일을 Claude 화면에 끌어다 놓으세요. 스캔 문서나 그림·표가 중요한 문서에 사용합니다." : "스캔 문서나 그림·표가 중요한 문서에 사용합니다. 페이지를 PDF 그대로 보내므로 비용이 더 듭니다 (최대 100쪽)."} relationship="description">
          <Checkbox label={web ? "그림·표 포함 (PDF 파일 첨부)" : "그림·표 포함 (PDF 원본 전송)"} checked={cfg.withPdf} onChange={(_, v) => setCfg({ withPdf: !!v.checked })} />
        </Tooltip>
      )}
      <Textarea size="small" placeholder="추가 요청 (선택 사항) 예: 실험 조건 위주로 정리" value={extra} onChange={(_, v) => setExtra(v.value)} resize="vertical" />
    </>
  );
}

function MethodPicker({ cfg }: { cfg: Cfg }) {
  const web = cfg.method !== "api";
  return (
    <div className="row">
      <span className="muted" style={{ width: 44 }}>방식</span>
      <Dropdown size="small" style={{ minWidth: 150, flex: 1 }} value={web ? "Claude.ai (구독, 추가 비용 없음)" : "API (API 키 필요)"} selectedOptions={[web ? "web" : "api"]} onOptionSelect={(_, v) => setCfg({ method: v.optionValue as "web" | "api" })}>
        <Option value="web">Claude.ai (구독, 추가 비용 없음)</Option>
        <Option value="api">API (API 키 필요)</Option>
      </Dropdown>
    </div>
  );
}

function SelectionBox({ text }: { text: string }) {
  return <div className="ai-sel">{text || "문서에서 텍스트를 드래그해 선택하세요."}</div>;
}

/** Applies the request coming from the ribbon / context menu. */
function usePrefill(onMode: (m: Mode) => void, onSelection: (t: string) => void, onSend: (m: Mode, text: string) => void, scope: Scope, setScope: (s: Scope) => void) {
  const prefill = useApp((s) => s.aiPrefill);
  useEffect(() => {
    if (!prefill) return;
    onMode(prefill.mode);
    if (prefill.text) {
      onSelection(prefill.text);
      setScope("selection");
      setTimeout(() => onSend(prefill.mode, prefill.text!), 60);
    } else {
      selectedText().then((s) => {
        if (s?.text) {
          onSelection(s.text);
          setScope("selection");
        } else if (scope === "selection") setScope("all");
      });
    }
  }, [prefill?.ts]);
}

// ------------------------------------------------------------------ claude.ai inside the app

/** Places the native claude.ai view over this element and keeps it in place. */
function ClaudeHost() {
  const ref = useRef<HTMLDivElement>(null);
  const blocked = useApp((s) => !!s.dialog || !!s.confirmReq || s.backstage || s.organizer || s.reading);
  useEffect(() => {
    let raf = 0;
    let last = "";
    const hits = (a: DOMRect, b: DOMRect) => b.width > 0 && b.height > 0 && a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    // menus and drop-downs of the editor would otherwise disappear behind the native view
    const covered = (r: DOMRect) => {
      for (const n of Array.from(document.querySelectorAll<HTMLElement>("[data-portal-node], .ctxmenu"))) {
        if (n.classList.contains("ctxmenu")) {
          if (hits(r, n.getBoundingClientRect())) return true;
          continue;
        }
        for (const c of Array.from(n.children) as HTMLElement[]) {
          if (c.getAttribute("role") === "tooltip" || c.querySelector(":scope > [role=tooltip]")) continue;
          if (hits(r, c.getBoundingClientRect())) return true;
        }
      }
      return false;
    };
    const tick = () => {
      const el = ref.current;
      if (el) {
        const r = el.getBoundingClientRect();
        const vis = !blocked && r.width > 80 && r.height > 80 && !covered(r);
        const key = vis ? `${Math.round(r.left)},${Math.round(r.top)},${Math.round(r.width)},${Math.round(r.height)}` : "hidden";
        if (key !== last) {
          last = key;
          api.claudeViewSet(vis, Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)).catch((e) => {
            last = "";
            console.warn(e);
          });
        }
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(raf);
      api.claudeViewSet(false, 0, 0, 0, 0).catch(() => {});
    };
  }, [blocked]);
  useEffect(() => {
    useApp.setState({ claudeView: true });
    return () => useApp.setState({ claudeView: false });
  }, []);
  return (
    <div ref={ref} className="claude-host">
      <Spinner size="small" label="Claude 화면을 불러오는 중" />
    </div>
  );
}

function WebPanel({ d, cfg }: { d: DocView | null; cfg: Cfg }) {
  const [mode, setMode] = useState<Mode>("summarize");
  const [scope, setScope] = useState<Scope>("all");
  const [range, setRange] = useState("");
  const [selText, setSelText] = useState("");
  const [extra, setExtra] = useState("");
  const [showOpts, setShowOpts] = useState(false);
  const [hint, setHint] = useState<{ pdf: boolean } | null>(null);
  const [busy, setBusy] = useState(false);

  // claude.ai needs some width to be comfortable
  useEffect(() => {
    const ui = useApp.getState().settings.ui;
    if (ui.rightWidth < 380) saveSettings({ ui: { ...ui, rightWidth: 420 } });
  }, []);

  async function send(m: Mode = mode, sc: Scope = scope, text: string = selText) {
    if (!d) return toast("먼저 문서를 여세요", "error");
    const pages = pagesFor(d, sc, range);
    if (sc !== "selection" && !pages.length) return toast("페이지 범위를 확인하세요", "error");
    if (sc === "selection" && !text.trim()) return toast("선택한 텍스트가 없습니다. 문서에서 텍스트를 드래그한 뒤 다시 시도하세요.", "error");
    setBusy(true);
    try {
      const r = await api.claudePrepareWeb({
        mode: m, doc_id: d.info.id, pages, text: sc === "selection" ? text : null,
        with_pdf: sc !== "selection" && cfg.withPdf, target_lang: cfg.targetLang,
        style: m === "summarize" ? cfg.summaryStyle : cfg.translateStyle, extra,
      });
      await api.clipboardSetText(r.prompt);
      await api.claudeViewNewChat();
      if (r.pdf_path) await revealItemInDir(r.pdf_path).catch(() => {});
      setHint({ pdf: !!r.pdf_path });
      if (r.chars > 350_000) toast("문서가 길어 Claude가 한 번에 처리하지 못할 수 있습니다. 페이지 범위를 나눠서 해보세요.", "info");
    } catch (e) {
      toast(errMsg(e), "error");
    }
    setBusy(false);
  }

  usePrefill(setMode, setSelText, (m, t) => send(m, "selection", t), scope, setScope);

  const fromClipboard = async (): Promise<string | null> => {
    try {
      const t = (await api.clipboardGetText()).trim();
      if (t) return t;
    } catch {
      /* fall through */
    }
    toast("Claude 답변 아래의 복사 버튼을 먼저 누르세요", "error");
    return null;
  };

  return (
    <div className="ai-web">
      <div className="ai-web-head">
        <div className="row" style={{ justifyContent: "space-between" }}>
          <TabList size="small" selectedValue={mode} onTabSelect={(_, v) => setMode(v.value as Mode)}>
            <Tab value="summarize" icon={<I.SparkleRegular />}>요약</Tab>
            <Tab value="translate" icon={<I.TranslateRegular />}>번역</Tab>
          </TabList>
          <Button size="small" appearance="subtle" icon={showOpts ? <I.ChevronUpRegular /> : <I.OptionsRegular />} onClick={() => setShowOpts(!showOpts)}>옵션</Button>
        </div>
        <div className="row" style={{ gap: 6 }}>
          <ScopePicker scope={scope} setScope={setScope} setSelText={setSelText} />
          <Button appearance="primary" size="small" icon={busy ? <Spinner size="extra-tiny" /> : <I.SendRegular />} disabled={busy || !d} onClick={() => send()}>
            Claude에 넣기
          </Button>
        </div>
        {scope === "range" && <Input size="small" placeholder={`예: 1-5, 8 (전체 ${d?.info.pages.length ?? 0}쪽)`} value={range} onChange={(_, v) => setRange(v.value)} />}
        {scope === "selection" && <SelectionBox text={selText} />}
        {showOpts && (
          <div className="ai-web-opts">
            <Options cfg={cfg} mode={mode} scope={scope} extra={extra} setExtra={setExtra} web />
            <MethodPicker cfg={cfg} />
            <div className="muted" style={{ fontSize: 11.5, lineHeight: 1.6 }}>
              처음 한 번은 아래 화면에서 Claude 계정으로 로그인합니다. Google 로그인이 막히면 이메일로 계속하고, 메일의 링크를 누르면 나오는 인증 코드를 아래 화면에 입력하세요.
            </div>
          </div>
        )}
        {hint && (
          <div className="claude-hint">
            <I.KeyboardRegular />
            <span>
              아래 입력창에서 <b>Ctrl+V</b> → <b>Enter</b>
              {hint.pdf && <><br />열린 폴더의 PDF 파일을 아래 화면에 끌어다 놓기</>}
            </span>
            <Button size="small" appearance="transparent" icon={<I.DismissRegular />} onClick={() => setHint(null)} />
          </div>
        )}
      </div>
      <ClaudeHost />
      <div className="ai-web-foot">
        <Tooltip content="새 대화" relationship="label"><Button size="small" appearance="subtle" icon={<I.AddRegular />} onClick={() => api.claudeViewNewChat().catch((e) => toast(errMsg(e), "error"))} /></Tooltip>
        <Tooltip content="새로 고침" relationship="label"><Button size="small" appearance="subtle" icon={<I.ArrowClockwiseRegular />} onClick={() => api.claudeViewReload().catch(() => {})} /></Tooltip>
        <Tooltip content="브라우저에서 열기" relationship="label"><Button size="small" appearance="subtle" icon={<I.OpenRegular />} onClick={() => api.claudeViewOpenExternal().catch((e) => toast(errMsg(e), "error"))} /></Tooltip>
        <span style={{ flex: 1 }} />
        <Tooltip content="Claude 답변의 복사 버튼을 누른 뒤 사용: 그 내용을 현재 페이지에 노트로 붙입니다" relationship="description">
          <Button size="small" appearance="subtle" icon={<I.NoteRegular />} disabled={!d} onClick={async () => {
            const t = await fromClipboard();
            if (!t || !d) return;
            await createAnnot(d.page, { kind: "note", points: [[20, 20]], contents: t, color: "#FFC107" });
            toast("복사한 답변을 현재 페이지에 노트로 추가했습니다", "success");
          }}>노트로</Button>
        </Tooltip>
        <Tooltip content="Claude 답변의 복사 버튼을 누른 뒤 사용: 그 내용을 파일로 저장합니다" relationship="description">
          <Button size="small" appearance="subtle" icon={<I.SaveRegular />} onClick={async () => {
            const t = await fromClipboard();
            if (!t) return;
            const base = d ? d.info.name.replace(/\.pdf$/i, "") : "Claude";
            const p = await pickSave(`${base}_${mode === "summarize" ? "요약" : "번역"}.md`, [{ name: "Markdown", extensions: ["md"] }, { name: "텍스트", extensions: ["txt"] }]);
            if (!p) return;
            try {
              await api.writeText(p, t);
              toast("저장했습니다", "success");
            } catch (e) {
              toast(errMsg(e), "error");
            }
          }}>저장</Button>
        </Tooltip>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ API mode (results streamed into the panel)

function ApiPanel({ d, cfg }: { d: DocView; cfg: Cfg }) {
  const [hasKey, setHasKey] = useState<boolean | null>(null);
  const [mode, setMode] = useState<Mode>("summarize");
  const [scope, setScope] = useState<Scope>("all");
  const [range, setRange] = useState("");
  const [selText, setSelText] = useState("");
  const [extra, setExtra] = useState("");
  const [out, setOut] = useState("");
  const [status, setStatus] = useState("");
  const [running, setRunning] = useState(false);
  const [usage, setUsage] = useState<{ i: number; o: number } | null>(null);
  const [error, setError] = useState("");
  const reqId = useRef("");
  const buf = useRef("");
  const raf = useRef(0);

  const refreshKey = () => api.hasApiKey().then(setHasKey).catch(() => setHasKey(false));
  useEffect(() => {
    refreshKey();
    const t = setInterval(refreshKey, 4000);
    return () => clearInterval(t);
  }, []);

  async function runNow(m: Mode = mode, sc: Scope = scope, text: string = selText) {
    if (!hasKey) {
      openDialog("apikey");
      return;
    }
    const pages = pagesFor(d, sc, range);
    if (sc !== "selection" && !pages.length) return toast("페이지 범위를 확인하세요", "error");
    if (sc === "selection" && !text.trim()) return toast("선택한 텍스트가 없습니다. 문서에서 텍스트를 드래그한 뒤 다시 시도하세요.", "error");
    const id = uid();
    reqId.current = id;
    buf.current = "";
    setOut("");
    setError("");
    setUsage(null);
    setStatus("요청을 보내는 중");
    setRunning(true);
    const req = {
      req_id: id, mode: m, doc_id: d.info.id, pages, text: sc === "selection" ? text : null,
      with_pdf: sc !== "selection" && cfg.withPdf, target_lang: cfg.targetLang,
      style: m === "summarize" ? cfg.summaryStyle : cfg.translateStyle, model: cfg.model, extra,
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

  usePrefill(setMode, setSelText, (m, t) => runNow(m, "selection", t), scope, setScope);

  const stop = () => {
    api.claudeCancel(reqId.current).catch(() => {});
    reqId.current = "";
    setRunning(false);
    setStatus("중지했습니다");
  };

  const html = useMemo(() => DOMPurify.sanitize(marked.parse(out || "", { async: false }) as string), [out]);
  const model = MODELS.find((m) => m.id === cfg.model) ?? MODELS[0];
  const cost = usage ? (usage.i * model.inP + usage.o * model.outP) / 1_000_000 : 0;

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      <div style={{ padding: "8px 12px 0" }}>
        <TabList size="small" selectedValue={mode} onTabSelect={(_, v) => setMode(v.value as Mode)}>
          <Tab value="summarize" icon={<I.SparkleRegular />}>요약</Tab>
          <Tab value="translate" icon={<I.TranslateRegular />}>번역</Tab>
        </TabList>
      </div>
      <div style={{ padding: "8px 12px", display: "flex", flexDirection: "column", gap: 8, borderBottom: "1px solid #EEE8F7" }}>
        <MethodPicker cfg={cfg} />
        {hasKey === false && (
          <MessageBar intent="warning">
            <MessageBarBody>
              Claude API 키가 필요합니다. <Button size="small" appearance="transparent" onClick={() => openDialog("apikey")}>API 키 설정</Button>
            </MessageBarBody>
          </MessageBar>
        )}
        <div className="row">
          <span className="muted" style={{ width: 44 }}>대상</span>
          <ScopePicker scope={scope} setScope={setScope} setSelText={setSelText} style={{ minWidth: 150 }} />
        </div>
        {scope === "range" && <Input size="small" placeholder={`예: 1-5, 8 (전체 ${d.info.pages.length}쪽)`} value={range} onChange={(_, v) => setRange(v.value)} />}
        {scope === "selection" && <SelectionBox text={selText} />}
        <Options cfg={cfg} mode={mode} scope={scope} extra={extra} setExtra={setExtra} web={false} />
        <div className="row" style={{ justifyContent: "space-between" }}>
          <span className="muted">{model.label.replace(/ \(.*\)/, "")}</span>
          {running ? (
            <Button appearance="secondary" icon={<I.StopRegular />} onClick={stop}>중지</Button>
          ) : (
            <Button appearance="primary" icon={mode === "summarize" ? <I.SparkleRegular /> : <I.TranslateRegular />} onClick={() => runNow()} disabled={hasKey === false}>
              {mode === "summarize" ? "요약하기" : "번역하기"}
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
        {out ? <div className="md" dangerouslySetInnerHTML={{ __html: html }} /> : !running && !error && <div className="muted">결과가 여기에 표시됩니다.</div>}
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
