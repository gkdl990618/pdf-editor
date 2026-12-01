import React, { useEffect, useMemo, useState } from "react";
import { Field, Input, Dropdown, Option, Checkbox, RadioGroup, Radio, Button, ProgressBar, MessageBar, MessageBarBody } from "@fluentui/react-components";
import * as I from "@fluentui/react-icons";
import { api, errMsg, type Security, type BatchJob, type BatchResult, type OfficeStatus, type DecoParams, type CompressOpts } from "../api";
import { useApp, activeDoc, applyInfo, addDoc, toast, run, closeDialog, openPath, type DocView } from "../store";
import { pickPdf, pickFolder, pickSave, reveal, openExternalFile } from "../actions";
import { PageRangeField, parseRanges, toRanges } from "../components/common";
import { KIND_LABEL, BUILTIN_TEMPLATES, defaultDeco } from "./DecoDialogs";
import { PRESETS } from "./PageDialogs";
import { Dlg } from "./Dlg";

function useDoc(): DocView {
  return useApp((s) => s.docs[s.active!]);
}

const stem = (name: string) => name.replace(/\.pdf$/i, "");
const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;
const setBusy = (busy: string | null) => useApp.setState({ busy });

// ───────────────────────────────────────── PDF → Word / Excel / PowerPoint / 한글

const FORMATS: Record<string, { label: string; ext: string; filter: string }> = {
  docx: { label: "Word", ext: "docx", filter: "Word 문서" },
  xlsx: { label: "Excel", ext: "xlsx", filter: "Excel 통합 문서" },
  pptx: { label: "PowerPoint", ext: "pptx", filter: "PowerPoint 프레젠테이션" },
  hwpx: { label: "한글", ext: "hwpx", filter: "한글 문서 (HWPX)" },
};

export function ConvertDialog({ format }: { format: "docx" | "xlsx" | "pptx" | "hwpx" }) {
  const d = useDoc();
  const f = FORMATS[format];
  const [range, setRange] = useState("");
  const [images, setImages] = useState(true);
  const [breaks, setBreaks] = useState(true);
  const [skipHeaders, setSkipHeaders] = useState(true);
  const [engine, setEngine] = useState("auto");
  const [office, setOffice] = useState<OfficeStatus | null>(null);
  useEffect(() => {
    if (format === "docx") api.officeStatus().then(setOffice).catch(() => setOffice(null));
  }, [format]);
  const flow = format === "docx" || format === "hwpx";
  return (
    <Dlg title={`${f.label}(으)로 변환`} width={500} okLabel="변환" onOk={async () => {
      const pages = parseRanges(range, d.info.pages.length);
      if (!pages.length) { toast("변환할 페이지를 확인하세요", "error"); return false; }
      const path = await pickSave(`${stem(d.info.name)}.${f.ext}`, [{ name: f.filter, extensions: [f.ext] }]);
      if (!path) return false;
      setBusy(`${f.label}(으)로 변환하는 중`);
      try {
        const out = await api.exportOffice(d.info.id, { format, path, opts: { pages, images, page_breaks: breaks, skip_headers: skipHeaders }, engine }, ([a, b]) => {
          if (b > 0) setBusy(`${f.label}(으)로 변환하는 중 (${Math.min(100, Math.round((a / b) * 100))}%)`);
        });
        if (out.note) toast(out.note, "info");
        toast(`${f.label} 파일로 저장했습니다${out.engine === "word" ? " (Word 변환 사용)" : ""}`, "success", { label: "열기", run: () => openExternalFile(out.path) });
      } catch (e) {
        toast(`변환하지 못했습니다: ${errMsg(e)}`, "error");
        return false;
      } finally {
        setBusy(null);
      }
    }}>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
      {format === "docx" && (
        <Field label="변환 방식" hint={office ? (office.word ? "이 PC에 Word가 설치되어 있습니다." : "이 PC에서 Word를 찾지 못해 내장 변환기를 사용합니다.") : undefined}>
          <RadioGroup value={engine} onChange={(_, v) => setEngine(v.value)}>
            <Radio value="auto" label="자동 (Word가 있으면 Word의 PDF 변환 사용, 없으면 내장 변환기)" />
            <Radio value="word" label="Word 사용 (표·다단 배치가 가장 정확함)" disabled={office ? !office.word : false} />
            <Radio value="builtin" label="내장 변환기 (Word 없이 빠르게)" />
          </RadioGroup>
        </Field>
      )}
      {flow && (format === "hwpx" || engine !== "word") && (
        <Field label="옵션">
          <Checkbox label="그림·도표 포함" checked={images} onChange={(_, v) => setImages(!!v.checked)} />
          <Checkbox label="PDF 페이지마다 새 쪽에서 시작" checked={breaks} onChange={(_, v) => setBreaks(!!v.checked)} />
          <Checkbox label="머리글·바닥글·쪽 번호 빼기" checked={skipHeaders} onChange={(_, v) => setSkipHeaders(!!v.checked)} />
        </Field>
      )}
      <div className="muted" style={{ lineHeight: 1.6 }}>
        {format === "docx" && "문단·글꼴·크기·색·정렬을 살려 Word 문서로 만듭니다. 2단 논문은 읽는 순서대로 이어 붙입니다."}
        {format === "hwpx" && "문단·글꼴·크기·색·정렬을 살려 한글(HWPX) 문서로 만듭니다. 한글 2014 이상에서 열 수 있습니다."}
        {format === "xlsx" && "페이지마다 시트를 만들고, 표는 칸을 나눠 넣습니다. 숫자는 계산할 수 있는 숫자 셀로 저장합니다."}
        {format === "pptx" && "페이지마다 슬라이드 1장을 만듭니다. 바탕(그림·도형)은 이미지로, 글자는 고칠 수 있는 텍스트 상자로 넣습니다."}
        <br />스캔한 문서는 먼저 [도구 → OCR]로 글자를 인식하면 글자까지 변환됩니다.
      </div>
    </Dlg>
  );
}

// ───────────────────────────────────────── Office / 한글 → PDF

export function OfficeToPdfDialog() {
  const [office, setOffice] = useState<OfficeStatus | null>(null);
  useEffect(() => {
    api.officeStatus().then(setOffice).catch(() => setOffice({ word: false, excel: false, powerpoint: false, hwp: false }));
  }, []);
  const pick = async (exts: string[], name: string) => {
    const { pickFiles, convertAndOpen } = await import("../actions");
    const files = await pickFiles([{ name, extensions: exts }], true);
    if (!files.length) return;
    closeDialog();
    for (const p of files) await convertAndOpen(p);
  };
  const row = (ok: boolean | undefined, label: string, icon: React.ReactElement, exts: string[], app: string) => (
    <div className="row" style={{ gap: 10, padding: "6px 0", alignItems: "center" }}>
      {icon}
      <div style={{ flex: 1 }}>
        <div style={{ fontWeight: 600 }}>{label}</div>
        <div className="muted" style={{ fontSize: 11.5 }}>{exts.map((e) => `.${e}`).join(" ")} · {ok == null ? "확인 중…" : ok ? `${app} 설치됨` : `${app} 없음`}</div>
      </div>
      <Button size="small" disabled={ok === false} onClick={() => pick(exts, label)}>파일 선택</Button>
    </div>
  );
  return (
    <Dlg title="Office·한글 문서를 PDF로 변환" width={520} hideOk>
      <div className="muted" style={{ marginBottom: 8 }}>이 PC에 설치된 프로그램으로 변환합니다. 변환된 PDF는 원본과 같은 폴더에 저장되고 바로 열립니다.</div>
      {row(office?.word, "Word 문서", <I.DocumentRegular fontSize={24} />, ["doc", "docx", "rtf", "odt", "txt"], "Microsoft Word")}
      {row(office?.excel, "Excel 통합 문서", <I.TableSimpleRegular fontSize={24} />, ["xls", "xlsx", "csv", "ods"], "Microsoft Excel")}
      {row(office?.powerpoint, "PowerPoint 프레젠테이션", <I.SlideTextRegular fontSize={24} />, ["ppt", "pptx", "pps", "ppsx", "odp"], "Microsoft PowerPoint")}
      {row(office?.hwp, "한글 문서", <I.DocumentDataRegular fontSize={24} />, ["hwp", "hwpx"], "한컴오피스 한글")}
      <div className="muted" style={{ marginTop: 8, fontSize: 11.5 }}>[파일 → 열기]나 창에 끌어다 놓기로 Office·한글 파일을 열어도 같은 방식으로 변환됩니다. 한글은 처음 변환할 때 보안 승인 창이 나오면 [모두 허용]을 누르세요.</div>
    </Dlg>
  );
}

// ───────────────────────────────────────── security

const PERMS: [keyof Security, string][] = [
  ["allow_print", "인쇄"],
  ["allow_copy", "내용 복사"],
  ["allow_modify", "문서 편집"],
  ["allow_annotate", "주석 추가"],
  ["allow_fill", "양식 채우기"],
  ["allow_assemble", "페이지 구성 (삽입·삭제·회전)"],
];

export const emptySecurity = (): Security => ({ user_password: "", owner_password: "", allow_print: true, allow_copy: true, allow_modify: true, allow_annotate: true, allow_fill: true, allow_assemble: true });

function SecurityFields({ s, setS, confirm, setConfirm }: { s: Security; setS: (s: Security) => void; confirm: string; setConfirm: (v: string) => void }) {
  const [useOpen, setUseOpen] = useState(!!s.user_password);
  const [usePerm, setUsePerm] = useState(!!s.owner_password || PERMS.some(([k]) => !s[k]));
  return (
    <>
      <Checkbox label="문서를 열 때 암호 요구" checked={useOpen} onChange={(_, v) => { setUseOpen(!!v.checked); if (!v.checked) { setS({ ...s, user_password: "" }); setConfirm(""); } }} />
      {useOpen && (
        <div style={{ paddingLeft: 28, display: "grid", gridTemplateColumns: "110px 1fr", gap: 6, alignItems: "center", marginBottom: 8 }}>
          <span className="muted">열기 암호</span><Input type="password" value={s.user_password} onChange={(_, v) => setS({ ...s, user_password: v.value })} />
          <span className="muted">암호 확인</span><Input type="password" value={confirm} onChange={(_, v) => setConfirm(v.value)} />
        </div>
      )}
      <Checkbox label="편집·인쇄 등 권한 제한" checked={usePerm} onChange={(_, v) => { setUsePerm(!!v.checked); if (!v.checked) setS({ ...s, owner_password: "", allow_print: true, allow_copy: true, allow_modify: true, allow_annotate: true, allow_fill: true, allow_assemble: true }); }} />
      {usePerm && (
        <div style={{ paddingLeft: 28 }}>
          <div style={{ display: "grid", gridTemplateColumns: "110px 1fr", gap: 6, alignItems: "center", marginBottom: 6 }}>
            <span className="muted">권한 암호</span><Input type="password" placeholder="권한을 바꿀 때 필요한 암호" value={s.owner_password} onChange={(_, v) => setS({ ...s, owner_password: v.value })} />
          </div>
          <div className="muted" style={{ marginBottom: 2 }}>허용할 작업</div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr" }}>
            {PERMS.map(([k, label]) => <Checkbox key={k} label={label} checked={!!s[k]} onChange={(_, v) => setS({ ...s, [k]: !!v.checked })} />)}
          </div>
        </div>
      )}
    </>
  );
}

function checkSecurity(s: Security, confirm: string): string | null {
  if (s.user_password && s.user_password !== confirm) return "열기 암호와 확인 암호가 다릅니다";
  const restricts = PERMS.some(([k]) => !s[k]);
  if (!s.user_password && !s.owner_password && !restricts) return "열기 암호 또는 권한 제한을 설정하세요";
  if (restricts && !s.owner_password && !s.user_password) return null; // a random owner password is used
  return null;
}

export function SecurityDialog() {
  const d = useDoc();
  const [s, setS] = useState<Security | null>(null);
  const [confirm, setConfirm] = useState("");
  const [had, setHad] = useState(false);
  useEffect(() => {
    api.getSecurity(d.info.id).then((x) => { setHad(!!x); setS(x ?? emptySecurity()); setConfirm(x?.user_password ?? ""); }).catch(() => setS(emptySecurity()));
  }, [d.info.id]);
  if (!s) return <Dlg title="암호 설정" hideOk><div className="muted">불러오는 중…</div></Dlg>;
  return (
    <Dlg title="암호 설정" width={500} okLabel="설정" extraActions={had ? (
      <Button appearance="subtle" icon={<I.LockOpenRegular />} onClick={async () => {
        const info = await run(null, () => api.setSecurity(d.info.id, null));
        if (info) { applyInfo(info); toast("보안을 해제했습니다. 저장하면 암호 없이 저장됩니다.", "success"); closeDialog(); }
      }}>보안 해제</Button>
    ) : undefined} onOk={async () => {
      const err = checkSecurity(s, confirm);
      if (err) { toast(err, "error"); return false; }
      const info = await run(null, () => api.setSecurity(d.info.id, s));
      if (!info) return false;
      applyInfo(info);
      toast("저장할 때 암호(AES-256)가 적용됩니다. 지금 저장하세요.", "success", { label: "저장", run: async () => { const { saveDoc } = await import("../actions"); await saveDoc(d.info.id); } });
    }}>
      <SecurityFields s={s} setS={setS} confirm={confirm} setConfirm={setConfirm} />
      <MessageBar intent="warning" style={{ marginTop: 10 }}><MessageBarBody>암호를 잊으면 문서를 열 수 없습니다. 암호를 따로 적어 두세요.</MessageBarBody></MessageBar>
    </Dlg>
  );
}

// ───────────────────────────────────────── batch

type Action = BatchJob["action"];
const ACTIONS: { id: Action; label: string }[] = [
  { id: "deco", label: "워터마크·머리글·쪽 번호 넣기" },
  { id: "security", label: "암호 설정" },
  { id: "unlock", label: "암호 해제" },
  { id: "rotate", label: "페이지 회전" },
  { id: "compress", label: "압축" },
  { id: "remove_annots", label: "주석 모두 지우기" },
];

export function BatchDialog() {
  const templates = useApp((s) => s.settings.templates);
  const [files, setFiles] = useState<string[]>([]);
  const [action, setAction] = useState<Action>("deco");
  const [kind, setKind] = useState<DecoParams["kind"]>("watermark");
  const [tpl, setTpl] = useState(0);
  const [wmText, setWmText] = useState("");
  const [sec, setSec] = useState<Security>(emptySecurity());
  const [confirm, setConfirm] = useState("");
  const [password, setPassword] = useState("");
  const [rotate, setRotate] = useState(90);
  const [subset, setSubset] = useState("all");
  const [level, setLevel] = useState("medium");
  const [outDir, setOutDir] = useState<string | null>(null);
  const [overwrite, setOverwrite] = useState(false);
  const [suffix, setSuffix] = useState("_편집");
  const [progress, setProgress] = useState<{ done: number; total: number; file: string } | null>(null);
  const [results, setResults] = useState<BatchResult[] | null>(null);
  const [withSub, setWithSub] = useState(false);

  const tplList = useMemo(() => [...(BUILTIN_TEMPLATES[kind] ?? []), ...((templates[kind] ?? []) as { name: string; params: Partial<DecoParams> }[])], [kind, templates]);
  const addFiles = async () => {
    const f = await pickPdf(true);
    setFiles((cur) => [...cur, ...f.filter((x) => !cur.includes(x))]);
  };
  const addFolder = async () => {
    const dir = await pickFolder();
    if (!dir) return;
    const f = await run("PDF 파일을 찾는 중", () => api.listPdfs(dir, withSub));
    if (f) setFiles((cur) => [...cur, ...f.filter((x) => !cur.includes(x))]);
  };

  if (results) {
    const ok = results.filter((r) => !r.error);
    const bad = results.filter((r) => r.error);
    return (
      <Dlg title="일괄 편집 완료" width={560} hideOk>
        <div style={{ marginBottom: 8 }}>성공 <b>{ok.length}</b>개{bad.length ? <> · 실패 <b style={{ color: "#C62828" }}>{bad.length}</b>개</> : null}</div>
        <div style={{ maxHeight: 260, overflow: "auto", fontSize: 12 }}>
          {results.map((r) => (
            <div key={r.input} style={{ padding: "3px 0", borderBottom: "1px solid #eee" }}>
              {r.error ? <I.ErrorCircleRegular style={{ color: "#C62828", verticalAlign: "middle" }} /> : <I.CheckmarkCircleRegular style={{ color: "#2E7D32", verticalAlign: "middle" }} />} {baseName(r.input)}
              {r.error && <div className="muted" style={{ paddingLeft: 20 }}>{r.error}</div>}
            </div>
          ))}
        </div>
        {ok[0]?.output && <div className="row" style={{ marginTop: 10 }}><Button icon={<I.FolderOpenRegular />} onClick={() => reveal(ok[0].output!)}>결과 폴더 열기</Button></div>}
      </Dlg>
    );
  }

  return (
    <Dlg title="일괄 편집" width={620} okLabel="실행" okDisabled={!!progress} onOk={async () => {
      if (!files.length) { toast("파일을 추가하세요", "error"); return false; }
      if (!overwrite && !outDir) { toast("저장할 폴더를 고르거나 [원본에 덮어쓰기]를 선택하세요", "error"); return false; }
      if (action === "security") {
        const err = checkSecurity(sec, confirm);
        if (err) { toast(err, "error"); return false; }
      }
      let deco: DecoParams | null = null;
      if (action === "deco") {
        const t = tplList[tpl];
        deco = { ...defaultDeco(kind), ...(t?.params ?? {}), kind } as DecoParams;
        if (kind === "watermark" && wmText.trim()) deco.text = wmText.trim();
      }
      const job: BatchJob = {
        action, deco, security: action === "security" ? sec : null, rotate, subset,
        compress: action === "compress" ? (PRESETS[level] as CompressOpts) : null,
        password, out_dir: overwrite ? "" : outDir ?? "", suffix: overwrite ? "" : suffix, overwrite,
      };
      setProgress({ done: 0, total: files.length, file: "" });
      try {
        const r = await api.batchRun(files, job, (p) => setProgress(p));
        setResults(r);
      } catch (e) {
        toast(errMsg(e), "error");
      } finally {
        setProgress(null);
      }
      return false;
    }}>
      <Field label={`파일 (${files.length}개)`}>
        <div className="row wrap" style={{ gap: 6, marginBottom: 6 }}>
          <Button size="small" icon={<I.DocumentAddRegular />} onClick={addFiles}>파일 추가</Button>
          <Button size="small" icon={<I.FolderAddRegular />} onClick={addFolder}>폴더 추가</Button>
          <Checkbox label="하위 폴더 포함" checked={withSub} onChange={(_, v) => setWithSub(!!v.checked)} />
          <Button size="small" appearance="subtle" disabled={!files.length} onClick={() => setFiles([])}>모두 빼기</Button>
        </div>
        <div className="batch-files">
          {files.length === 0 && <div className="muted" style={{ padding: 8 }}>PDF 파일이나 폴더를 추가하세요.</div>}
          {files.map((f) => (
            <div key={f} className="row" style={{ gap: 6 }}>
              <span style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }} title={f}>{baseName(f)}</span>
              <button className="icon-btn" title="빼기" onClick={() => setFiles(files.filter((x) => x !== f))}><I.DismissRegular /></button>
            </div>
          ))}
        </div>
      </Field>
      <Field label="작업">
        <Dropdown value={ACTIONS.find((a) => a.id === action)?.label} selectedOptions={[action]} onOptionSelect={(_, v) => setAction(v.optionValue as Action)}>
          {ACTIONS.map((a) => <Option key={a.id} value={a.id}>{a.label}</Option>)}
        </Dropdown>
      </Field>
      <div style={{ padding: "4px 0 8px 10px", borderLeft: "3px solid var(--t-E4DCF4)", marginBottom: 8 }}>
        {action === "deco" && (
          <div style={{ display: "grid", gridTemplateColumns: "90px 1fr", gap: 6, alignItems: "center" }}>
            <span className="muted">종류</span>
            <Dropdown size="small" value={KIND_LABEL[kind]} selectedOptions={[kind]} onOptionSelect={(_, v) => { setKind(v.optionValue as DecoParams["kind"]); setTpl(0); }}>
              {Object.entries(KIND_LABEL).map(([k, l]) => <Option key={k} value={k}>{l}</Option>)}
            </Dropdown>
            <span className="muted">템플릿</span>
            <Dropdown size="small" value={tplList[tpl]?.name ?? ""} selectedOptions={[String(tpl)]} onOptionSelect={(_, v) => setTpl(parseInt(v.optionValue as string))}>
              {tplList.map((t, i) => <Option key={i} value={String(i)}>{t.name}</Option>)}
            </Dropdown>
            {kind === "watermark" && (<><span className="muted">문구</span><Input size="small" placeholder={(tplList[tpl]?.params.text as string) ?? "대외비"} value={wmText} onChange={(_, v) => setWmText(v.value)} /></>)}
            <span />
            <span className="muted" style={{ fontSize: 11.5 }}>[편집 → {KIND_LABEL[kind]} → 템플릿]에 저장한 사용자 템플릿도 목록에 나옵니다.</span>
          </div>
        )}
        {action === "security" && <SecurityFields s={sec} setS={setSec} confirm={confirm} setConfirm={setConfirm} />}
        {action === "unlock" && (
          <div style={{ display: "grid", gridTemplateColumns: "90px 1fr", gap: 6, alignItems: "center" }}>
            <span className="muted">현재 암호</span><Input type="password" size="small" value={password} onChange={(_, v) => setPassword(v.value)} />
          </div>
        )}
        {action === "rotate" && (
          <div className="row wrap" style={{ gap: 10 }}>
            <RadioGroup layout="horizontal" value={String(rotate)} onChange={(_, v) => setRotate(parseInt(v.value))}>
              <Radio value="90" label="오른쪽 90°" /><Radio value="270" label="왼쪽 90°" /><Radio value="180" label="180°" />
            </RadioGroup>
            <Dropdown size="small" style={{ minWidth: 110 }} value={{ all: "모든 페이지", odd: "홀수 페이지", even: "짝수 페이지" }[subset]} selectedOptions={[subset]} onOptionSelect={(_, v) => setSubset(v.optionValue as string)}>
              <Option value="all">모든 페이지</Option><Option value="odd">홀수 페이지</Option><Option value="even">짝수 페이지</Option>
            </Dropdown>
          </div>
        )}
        {action === "compress" && (
          <RadioGroup layout="horizontal" value={level} onChange={(_, v) => setLevel(v.value)}>
            <Radio value="low" label="낮음" /><Radio value="medium" label="보통 (권장)" /><Radio value="high" label="높음" />
          </RadioGroup>
        )}
        {action === "remove_annots" && <div className="muted">메모·강조·도형 등 모든 주석을 지웁니다 (양식 필드와 링크는 남김).</div>}
        {action !== "unlock" && action !== "security" && (
          <div className="muted" style={{ fontSize: 11.5, marginTop: 6 }}>암호가 걸린 파일은 아래 암호로 엽니다: <Input type="password" size="small" style={{ width: 140 }} value={password} onChange={(_, v) => setPassword(v.value)} /></div>
        )}
      </div>
      <Field label="저장">
        <Checkbox label="원본 파일에 덮어쓰기" checked={overwrite} onChange={(_, v) => setOverwrite(!!v.checked)} />
        {!overwrite && (
          <div style={{ display: "grid", gridTemplateColumns: "90px 1fr", gap: 6, alignItems: "center" }}>
            <span className="muted">저장 폴더</span>
            <div className="row" style={{ gap: 6 }}>
              <Input size="small" readOnly value={outDir ?? ""} placeholder="폴더를 고르세요" style={{ flex: 1 }} />
              <Button size="small" onClick={async () => { const dir = await pickFolder(); if (dir) setOutDir(dir); }}>찾아보기</Button>
            </div>
            <span className="muted">파일 이름</span>
            <div className="row" style={{ gap: 6 }}><span className="muted">원본 이름 +</span><Input size="small" style={{ width: 120 }} value={suffix} onChange={(_, v) => setSuffix(v.value)} /><span className="muted">.pdf</span></div>
          </div>
        )}
      </Field>
      {progress && (
        <div style={{ marginTop: 8 }}>
          <ProgressBar value={progress.total ? progress.done / progress.total : 0} />
          <div className="muted" style={{ fontSize: 11.5, marginTop: 4 }}>{progress.done} / {progress.total} {progress.file ? `· ${baseName(progress.file)}` : ""}</div>
        </div>
      )}
    </Dlg>
  );
}

// ───────────────────────────────────────── compare

export function CompareDialog() {
  const d = useDoc();
  const docs = useApp((s) => s.docs);
  const order = useApp((s) => s.order);
  const others = order.filter((id) => id !== d.info.id);
  const [mode, setMode] = useState<"open" | "file">(others.length ? "open" : "file");
  const [other, setOther] = useState<number | null>(others[0] ?? null);
  const [file, setFile] = useState<string | null>(null);
  return (
    <Dlg title="PDF 비교" width={520} okLabel="비교" onOk={async () => {
      if (mode === "open" && other == null) { toast("비교할 문서를 고르세요", "error"); return false; }
      if (mode === "file" && !file) { toast("비교할 파일을 고르세요", "error"); return false; }
      const r = await run("두 문서를 비교하는 중", () => api.compareDocs(d.info.id, mode === "open" ? other : null, mode === "file" ? file : null));
      if (!r) return false;
      addDoc(r.left);
      addDoc(r.right);
      useApp.setState({ compare: { left: r.left.id, right: r.right.id, items: r.items, stats: r.stats }, left: "compare", tile: "vertical", active: r.left.id });
      const n = r.stats.inserted + r.stats.deleted + r.stats.replaced;
      toast(n ? `차이 ${n}곳을 찾았습니다` : "두 문서의 글자가 같습니다", n ? "info" : "success");
    }}>
      <div className="muted" style={{ marginBottom: 8 }}>
        현재 문서(<b>{d.info.name}</b>)를 <b>이전 문서</b>로 두고, 고른 문서를 <b>새 문서</b>로 비교합니다. 바뀐 글자에 색을 칠한 사본 두 개를 나란히 엽니다 (원본은 바뀌지 않음).
      </div>
      <RadioGroup value={mode} onChange={(_, v) => setMode(v.value as "open" | "file")}>
        <Radio value="open" label="열려 있는 문서와 비교" disabled={!others.length} />
        {mode === "open" && others.length > 0 && (
          <div style={{ paddingLeft: 28, marginBottom: 6 }}>
            <Dropdown value={other != null ? docs[other]?.info.name : ""} selectedOptions={other != null ? [String(other)] : []} onOptionSelect={(_, v) => setOther(parseInt(v.optionValue as string))}>
              {others.map((id) => <Option key={id} value={String(id)}>{docs[id]?.info.name ?? String(id)}</Option>)}
            </Dropdown>
          </div>
        )}
        <Radio value="file" label="파일과 비교" />
        {mode === "file" && (
          <div className="row" style={{ paddingLeft: 28, gap: 6 }}>
            <Input readOnly value={file ? baseName(file) : ""} placeholder="PDF 파일" style={{ flex: 1 }} />
            <Button onClick={async () => { const f = await pickPdf(false); if (f[0]) setFile(f[0]); }}>찾아보기</Button>
          </div>
        )}
      </RadioGroup>
      <div className="muted" style={{ marginTop: 10, fontSize: 11.5 }}>
        <span style={{ background: "#FF8A80", padding: "0 4px" }}>빨강</span> 지워진 글자 · <span style={{ background: "#8EDB92", padding: "0 4px" }}>초록</span> 추가된 글자 · 글자 단위로 비교하며, 스캔 문서는 OCR을 먼저 해야 합니다.
      </div>
    </Dlg>
  );
}

// ───────────────────────────────────────── OCR

export function OcrDialog() {
  const d = useDoc();
  const [range, setRange] = useState("");
  const [lang, setLang] = useState("auto");
  const [skip, setSkip] = useState(true);
  const [prog, setProg] = useState<[number, number] | null>(null);
  return (
    <Dlg title="OCR (글자 인식)" width={480} okLabel="인식" okDisabled={!!prog} onOk={async () => {
      const pages = parseRanges(range, d.info.pages.length);
      if (!pages.length) return false;
      setProg([0, pages.length]);
      try {
        const r = await api.ocrPages(d.info.id, { pages, lang, skip_text: skip }, (p) => setProg(p));
        applyInfo(r.info);
        if (r.done) toast(`${r.done}쪽에서 단어 ${r.words.toLocaleString()}개를 인식했습니다${r.skipped ? ` (글자가 있는 ${r.skipped}쪽은 건너뜀)` : ""}. 이제 검색·복사·변환할 수 있습니다.`, "success");
        else toast(r.skipped ? "모든 페이지에 이미 글자가 있어 건너뛰었습니다" : "인식한 글자가 없습니다", "info");
      } catch (e) {
        const m = errMsg(e);
        toast(m.includes("UNSUPPORTED") ? "OCR은 Windows 10/11에서만 사용할 수 있습니다" : `OCR 실패: ${m}`, "error");
        return false;
      } finally {
        setProg(null);
      }
    }}>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
      <Field label="언어">
        <RadioGroup layout="horizontal" value={lang} onChange={(_, v) => setLang(v.value)}>
          <Radio value="auto" label="자동 (Windows 언어)" /><Radio value="ko" label="한국어" /><Radio value="en" label="영어" />
        </RadioGroup>
      </Field>
      <Checkbox label="이미 글자가 있는 페이지는 건너뛰기" checked={skip} onChange={(_, v) => setSkip(!!v.checked)} />
      {prog && <div style={{ marginTop: 8 }}><ProgressBar value={prog[1] ? prog[0] / prog[1] : 0} /><div className="muted" style={{ fontSize: 11.5, marginTop: 4 }}>{prog[0]} / {prog[1]}쪽</div></div>}
      <div className="muted" style={{ marginTop: 8, lineHeight: 1.6 }}>
        Windows에 내장된 OCR로 스캔한 페이지의 글자를 인식해 보이지 않는 글자 층을 넣습니다. 화면에는 그대로 보이고, 검색·복사·Word 변환이 가능해집니다.
        {" "}영어 외 언어는 [Windows 설정 → 언어]에 해당 언어가 설치되어 있어야 합니다.
      </div>
    </Dlg>
  );
}

export { toRanges, openPath };
