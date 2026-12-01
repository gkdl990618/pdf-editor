import React, { useEffect, useRef, useState } from "react";
import * as I from "@fluentui/react-icons";
import { Button, Dropdown, Option, Checkbox, Textarea, Input, Spinner, Tab, TabList, Tooltip } from "@fluentui/react-components";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, errMsg } from "../api";
import { useApp, saveSettings, toast, AI_PROVIDERS, type AiProvider, type DocView } from "../store";
import { selectedText, createAnnot, pickSave } from "../actions";
import { parseRanges } from "./common";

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
const LOGIN_TIP: Record<AiProvider, string> = {
  chatgpt: "처음 한 번은 아래 화면에서 ChatGPT 계정으로 로그인합니다. Google 로그인이 막히면 이메일로 로그인하거나 [브라우저에서 열기]를 사용하세요.",
  claude: "처음 한 번은 아래 화면에서 Claude 계정으로 로그인합니다. Google 로그인이 막히면 이메일로 계속하고, 메일의 링크를 누르면 나오는 인증 코드를 아래 화면에 입력하세요.",
  gemini: "처음 한 번은 아래 화면에서 Google 계정으로 로그인합니다. 프로그램 안에서 Google 로그인이 막히면 [브라우저에서 열기]로 사용하세요.",
};
type Scope = keyof typeof SCOPES;
type Mode = "summarize" | "translate";
type Cfg = ReturnType<typeof useApp.getState>["settings"]["ai"];

const setCfg = (p: Partial<Cfg>) => saveSettings({ ai: { ...useApp.getState().settings.ai, ...p } });
export const providerName = (p: AiProvider) => AI_PROVIDERS.find((x) => x.id === p)?.name ?? "AI";

function pagesFor(d: DocView, sc: Scope, range: string): number[] {
  const n = d.info.pages.length;
  if (sc === "current") return [d.page];
  if (sc === "range") return parseRanges(range, n);
  return Array.from({ length: n }, (_, i) => i);
}

/** Places the native chat view over this element and keeps it in place. */
function AiHost({ provider }: { provider: AiProvider }) {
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
          api.aiViewSet(provider, vis, Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)).catch((e) => {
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
      api.aiViewSet(provider, false, 0, 0, 0, 0).catch(() => {});
    };
  }, [blocked, provider]);
  useEffect(() => {
    useApp.setState({ aiView: true });
    return () => useApp.setState({ aiView: false });
  }, []);
  return (
    <div ref={ref} className="claude-host">
      <Spinner size="small" label="AI 화면을 불러오는 중" />
    </div>
  );
}

export default function AiPanel() {
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const cfg = useApp((s) => s.settings.ai);
  const prefill = useApp((s) => s.aiPrefill);
  const provider = cfg.provider;
  const name = providerName(provider);
  const [mode, setMode] = useState<Mode>("summarize");
  const [scope, setScope] = useState<Scope>("all");
  const [range, setRange] = useState("");
  const [selText, setSelText] = useState("");
  const [extra, setExtra] = useState("");
  const [showOpts, setShowOpts] = useState(false);
  const [hint, setHint] = useState<{ pdf: boolean } | null>(null);
  const [busy, setBusy] = useState(false);

  // the chat pages need some width to be comfortable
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
      const r = await api.aiPrepare({
        mode: m, doc_id: d.info.id, pages, text: sc === "selection" ? text : null,
        with_pdf: sc !== "selection" && cfg.withPdf, target_lang: cfg.targetLang,
        style: m === "summarize" ? cfg.summaryStyle : cfg.translateStyle, extra,
      });
      await api.clipboardSetText(r.prompt);
      await api.aiViewNewChat(provider);
      if (r.pdf_path) await revealItemInDir(r.pdf_path).catch(() => {});
      setHint({ pdf: !!r.pdf_path });
      if (r.chars > 350_000) toast("문서가 길어 한 번에 처리하지 못할 수 있습니다. 페이지 범위를 나눠서 해보세요.", "info");
    } catch (e) {
      toast(errMsg(e), "error");
    }
    setBusy(false);
  }

  // request from the ribbon or the text context menu
  useEffect(() => {
    if (!prefill) return;
    setMode(prefill.mode);
    if (prefill.text) {
      setSelText(prefill.text);
      setScope("selection");
      setTimeout(() => send(prefill.mode, "selection", prefill.text!), 60);
    } else {
      selectedText().then((s) => {
        if (s?.text) {
          setSelText(s.text);
          setScope("selection");
        } else if (scope === "selection") setScope("all");
      });
    }
  }, [prefill?.ts]);

  const switchProvider = (p: AiProvider) => {
    if (p === provider) return;
    setCfg({ provider: p });
    setHint(null);
    api.aiViewNewChat(p).catch(() => {});
  };

  const fromClipboard = async (): Promise<string | null> => {
    try {
      const t = (await api.clipboardGetText()).trim();
      if (t) return t;
    } catch {
      /* fall through */
    }
    toast("답변 아래의 복사 버튼을 먼저 누르세요", "error");
    return null;
  };

  return (
    <div className="ai-web">
      <div className="ai-web-head">
        <div className="ai-providers" role="radiogroup" aria-label="AI 서비스">
          {AI_PROVIDERS.map((p) => (
            <button key={p.id} role="radio" aria-checked={p.id === provider} className={p.id === provider ? "on" : ""} onClick={() => switchProvider(p.id)}>
              {p.name}
            </button>
          ))}
        </div>
        <div className="row" style={{ justifyContent: "space-between" }}>
          <TabList size="small" selectedValue={mode} onTabSelect={(_, v) => setMode(v.value as Mode)}>
            <Tab value="summarize" icon={<I.SparkleRegular />}>요약</Tab>
            <Tab value="translate" icon={<I.TranslateRegular />}>번역</Tab>
          </TabList>
          <Button size="small" appearance="subtle" icon={showOpts ? <I.ChevronUpRegular /> : <I.OptionsRegular />} onClick={() => setShowOpts(!showOpts)}>옵션</Button>
        </div>
        <div className="row" style={{ gap: 6 }}>
          <Dropdown size="small" style={{ minWidth: 0, flex: 1 }} value={SCOPES[scope]} selectedOptions={[scope]} onOptionSelect={(_, v) => {
            const sc = v.optionValue as Scope;
            setScope(sc);
            if (sc === "selection") selectedText().then((s) => s?.text && setSelText(s.text));
          }}>
            {(Object.keys(SCOPES) as Scope[]).map((k) => <Option key={k} value={k}>{SCOPES[k]}</Option>)}
          </Dropdown>
          <Button appearance="primary" size="small" icon={busy ? <Spinner size="extra-tiny" /> : <I.SendRegular />} disabled={busy || !d} onClick={() => send()}>
            {name}에 넣기
          </Button>
        </div>
        {scope === "range" && <Input size="small" placeholder={`예: 1-5, 8 (전체 ${d?.info.pages.length ?? 0}쪽)`} value={range} onChange={(_, v) => setRange(v.value)} />}
        {scope === "selection" && <div className="ai-sel">{selText || "문서에서 텍스트를 드래그해 선택하세요."}</div>}
        {showOpts && (
          <div className="ai-web-opts">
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
              <Tooltip content="선택한 페이지를 PDF 파일로 만들고 폴더를 열어 줍니다. 그 파일을 아래 화면에 끌어다 놓으세요. 스캔 문서나 그림·표가 중요한 문서에 사용합니다." relationship="description">
                <Checkbox label="그림·표 포함 (PDF 파일 첨부)" checked={cfg.withPdf} onChange={(_, v) => setCfg({ withPdf: !!v.checked })} />
              </Tooltip>
            )}
            <Textarea size="small" placeholder="추가 요청 (선택 사항) 예: 실험 조건 위주로 정리" value={extra} onChange={(_, v) => setExtra(v.value)} resize="vertical" />
            <div className="muted" style={{ fontSize: 11.5, lineHeight: 1.6 }}>{LOGIN_TIP[provider]}</div>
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
      <AiHost provider={provider} />
      <div className="ai-web-foot">
        <Tooltip content="새 대화" relationship="label"><Button size="small" appearance="subtle" icon={<I.AddRegular />} onClick={() => api.aiViewNewChat(provider).catch((e) => toast(errMsg(e), "error"))} /></Tooltip>
        <Tooltip content="새로 고침" relationship="label"><Button size="small" appearance="subtle" icon={<I.ArrowClockwiseRegular />} onClick={() => api.aiViewReload().catch(() => {})} /></Tooltip>
        <Tooltip content="브라우저에서 열기" relationship="label"><Button size="small" appearance="subtle" icon={<I.OpenRegular />} onClick={() => api.aiViewOpenExternal(provider).catch((e) => toast(errMsg(e), "error"))} /></Tooltip>
        <span style={{ flex: 1 }} />
        <Tooltip content="답변의 복사 버튼을 누른 뒤 사용: 그 내용을 현재 페이지에 노트로 붙입니다" relationship="description">
          <Button size="small" appearance="subtle" icon={<I.NoteRegular />} disabled={!d} onClick={async () => {
            const t = await fromClipboard();
            if (!t || !d) return;
            await createAnnot(d.page, { kind: "note", points: [[20, 20]], contents: t, color: "#FFC107" });
            toast("복사한 답변을 현재 페이지에 노트로 추가했습니다", "success");
          }}>노트로</Button>
        </Tooltip>
        <Tooltip content="답변의 복사 버튼을 누른 뒤 사용: 그 내용을 파일로 저장합니다" relationship="description">
          <Button size="small" appearance="subtle" icon={<I.SaveRegular />} onClick={async () => {
            const t = await fromClipboard();
            if (!t) return;
            const base = d ? d.info.name.replace(/\.pdf$/i, "") : "AI";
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
