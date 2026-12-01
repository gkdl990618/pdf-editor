import React, { useEffect, useState } from "react";
import { Field, Input, Textarea, Dropdown, Option, RadioGroup, Radio, Button, Slider, Checkbox, Spinner } from "@fluentui/react-components";
import * as I from "@fluentui/react-icons";
import { api, type DecoParams, type DecoInfo } from "../api";
import { useApp, openDialog, toast, saveSettings, defaultStyle, type DocView } from "../store";
import { edit, pickFiles, IMAGE_FILTER } from "../actions";
import { PageRangeField, PositionGrid, StyleEditor, OpacitySlider, ColorPicker, mm, pt, Section } from "../components/common";
import { Dlg } from "./Dlg";

export const KIND_LABEL: Record<string, string> = { watermark: "워터마크", background: "배경화면", header: "머리글 & 바닥글", pagenum: "페이지 번호", bates: "베이츠 번호" };

export function defaultDeco(kind: DecoParams["kind"]): DecoParams {
  const base: DecoParams = {
    kind, range: "", subset: "all", text: "", style: { ...defaultStyle, size: 10, color: "#000000" }, image: null, image_scale: 50, fill: null,
    opacity: 1, rotation: 0, behind: false, position: "bc", offset_x: 0, offset_y: 0, margin: [36, 28, 36, 28], hf: ["", "", "", "", "", ""],
    num_format: "{n}", num_style: "1", start: 1, prefix: "", suffix: "", digits: 6, file_name: "", text_scale: 0,
  };
  if (kind === "watermark") return { ...base, text: "대외비", style: { ...defaultStyle, size: 72, bold: true, color: "#B39DDB" }, opacity: 0.35, rotation: 45, position: "mc", text_scale: 60 };
  if (kind === "background") return { ...base, fill: "#FFF8E1", opacity: 1, behind: true, image_scale: 100 };
  if (kind === "header") return { ...base, hf: ["", "", "<<date>>", "", "<<page>> / <<pages>>", ""], style: { ...defaultStyle, size: 9, color: "#444444" } };
  if (kind === "pagenum") return { ...base, position: "bc", style: { ...defaultStyle, size: 10, color: "#333333" } };
  return { ...base, prefix: "", position: "br", style: { ...defaultStyle, size: 9, color: "#C62828" }, margin: [36, 28, 36, 18] };
}

export const BUILTIN_TEMPLATES: Record<string, { name: string; params: Partial<DecoParams> }[]> = {
  watermark: [
    { name: "대외비 (대각선)", params: { text: "대외비", rotation: 45, opacity: 0.3 } },
    { name: "CONFIDENTIAL (대각선)", params: { text: "CONFIDENTIAL", rotation: 45, opacity: 0.25 } },
    { name: "DRAFT (가로)", params: { text: "DRAFT", rotation: 0, opacity: 0.25 } },
    { name: "사본 (오른쪽 위)", params: { text: "사본", rotation: 0, opacity: 0.6, position: "tr", text_scale: 0, style: { ...defaultStyle, size: 28, bold: true, color: "#C62828" } } },
  ],
  background: [
    { name: "연노랑", params: { fill: "#FFF8E1" } },
    { name: "연회색", params: { fill: "#F2F2F2" } },
    { name: "연보라", params: { fill: "#F3EEFC" } },
  ],
  header: [
    { name: "가운데 아래 쪽 번호", params: { hf: ["", "", "", "", "<<page>>", ""] } },
    { name: "파일 이름 + 날짜 + 쪽 번호", params: { hf: ["<<file>>", "", "<<date>>", "", "- <<page>> -", ""] } },
  ],
  pagenum: [
    { name: "가운데 아래 (1)", params: { position: "bc", num_format: "{n}" } },
    { name: "오른쪽 아래 (1 / N)", params: { position: "br", num_format: "{n} / {total}" } },
    { name: "가운데 아래 (- 1 -)", params: { position: "bc", num_format: "- {n} -" } },
    { name: "오른쪽 위 (Page 1)", params: { position: "tr", num_format: "Page {n}" } },
  ],
  bates: [
    { name: "오른쪽 아래 000001", params: { position: "br", prefix: "", digits: 6 } },
    { name: "가운데 아래 DOC-0001", params: { position: "bc", prefix: "DOC-", digits: 4 } },
  ],
};

function useDoc(): DocView {
  return useApp((s) => s.docs[s.active!]);
}

export function DecoDialog({ kind, editId, initial }: { kind: DecoParams["kind"]; editId?: string; initial?: DecoParams }) {
  const d = useDoc();
  const [p, setP] = useState<DecoParams>(initial ?? defaultDeco(kind));
  const [content, setContent] = useState<"text" | "file" | "color">(p.image ? "file" : kind === "background" ? "color" : "text");
  const [tplName, setTplName] = useState("");
  const set = (x: Partial<DecoParams>) => setP({ ...p, ...x });
  const marginMm = p.margin.map((v) => +mm(v).toFixed(1));
  const saveTemplate = () => {
    const name = tplName.trim();
    if (!name) return toast("템플릿 이름을 입력하세요", "error");
    const t = useApp.getState().settings.templates;
    const list = [...(t[kind] ?? []).filter((x) => x.name !== name), { name, params: { ...p, image: null } as unknown as Record<string, unknown> }];
    saveSettings({ templates: { ...t, [kind]: list } });
    toast(`템플릿 '${name}'을(를) 저장했습니다`, "success");
    setTplName("");
  };
  return (
    <Dlg title={`${KIND_LABEL[kind]} ${editId ? "편집" : "추가"}`} width={640} onOk={async () => {
      const params = { ...p, image: content === "file" ? p.image : null, fill: content === "color" ? p.fill : kind === "background" ? null : p.fill };
      if (kind === "watermark" && content === "text" && !params.text.trim()) { toast("워터마크 내용을 입력하세요", "error"); return false; }
      if (content === "file" && !params.image) { toast("이미지 파일을 선택하세요", "error"); return false; }
      const info = editId ? await edit(`${KIND_LABEL[kind]} 편집`, () => api.updateDeco(d.info.id, editId, params)) : await edit(`${KIND_LABEL[kind]} 추가`, () => api.addDeco(d.info.id, params));
      return !!info;
    }} extraActions={
      <div className="row" style={{ marginRight: "auto" }}>
        <Input size="small" placeholder="템플릿 이름" value={tplName} onChange={(_, v) => setTplName(v.value)} style={{ width: 130 }} />
        <Button size="small" icon={<I.SaveRegular />} onClick={saveTemplate} style={{ whiteSpace: "nowrap", minWidth: "fit-content" }}>템플릿 저장</Button>
      </div>
    }>
      {(kind === "watermark" || kind === "background") && (
        <Section title="내용">
          <RadioGroup layout="horizontal" value={content} onChange={(_, v) => setContent(v.value as "text" | "file" | "color")}>
            {kind === "watermark" && <Radio value="text" label="텍스트" />}
            {kind === "background" && <Radio value="color" label="색상" />}
            <Radio value="file" label="이미지 파일" />
          </RadioGroup>
          {content === "text" && (
            <>
              <Textarea value={p.text} onChange={(_, v) => set({ text: v.value })} placeholder="워터마크 텍스트 (여러 줄 가능)" style={{ width: "100%", margin: "6px 0" }} />
              <StyleEditor value={p.style} onChange={(st) => set({ style: st })} compact />
              <div className="row" style={{ marginTop: 6 }}>
                <Checkbox label="페이지 너비에 맞춰 크기 조정" checked={p.text_scale > 0} onChange={(_, v) => set({ text_scale: v.checked ? 60 : 0 })} />
                {p.text_scale > 0 && <><Slider min={10} max={100} value={p.text_scale} onChange={(_, v) => set({ text_scale: v.value })} /><span className="muted">{p.text_scale}%</span></>}
              </div>
            </>
          )}
          {content === "color" && <div className="row" style={{ marginTop: 6 }}><span className="muted">배경 색</span><ColorPicker value={p.fill ?? "#FFFFFF"} onChange={(c) => set({ fill: c ?? "#FFFFFF" })} /></div>}
          {content === "file" && (
            <div style={{ marginTop: 6 }}>
              <div className="row"><Input value={p.image ?? ""} readOnly style={{ flex: 1 }} placeholder="이미지 선택" /><Button onClick={async () => { const f = await pickFiles(IMAGE_FILTER, false); if (f[0]) set({ image: f[0] }); }}>찾아보기</Button></div>
              <div className="row" style={{ marginTop: 6 }}><span className="muted">크기 (페이지 {kind === "background" ? "채움" : "너비"} 대비)</span><Slider min={5} max={kind === "background" ? 150 : 100} value={p.image_scale} onChange={(_, v) => set({ image_scale: v.value })} /><span className="muted">{p.image_scale}%</span></div>
            </div>
          )}
        </Section>
      )}
      {kind === "header" && (
        <Section title="내용">
          <div className="muted" style={{ marginBottom: 6 }}>쪽 번호 &lt;&lt;page&gt;&gt;, 전체 쪽수 &lt;&lt;pages&gt;&gt;, 날짜 &lt;&lt;date&gt;&gt;, 파일 이름 &lt;&lt;file&gt;&gt;를 넣을 수 있습니다.</div>
          {[["머리글 왼쪽", 0], ["머리글 가운데", 1], ["머리글 오른쪽", 2], ["바닥글 왼쪽", 3], ["바닥글 가운데", 4], ["바닥글 오른쪽", 5]].map(([l, i]) => (
            <div className="row" key={i as number} style={{ marginBottom: 4 }}>
              <span className="muted" style={{ width: 90 }}>{l}</span>
              <Input size="small" style={{ flex: 1 }} value={p.hf[i as number] ?? ""} onChange={(_, v) => set({ hf: p.hf.map((x, j) => (j === i ? v.value : x)) })} />
              <Dropdown size="small" style={{ minWidth: 80 }} placeholder="삽입" value="" onOptionSelect={(_, v) => set({ hf: p.hf.map((x, j) => (j === i ? (x ?? "") + v.optionValue : x)) })}>
                <Option value="<<page>>">쪽 번호</Option><Option value="<<pages>>">전체 쪽수</Option><Option value="<<date>>">날짜</Option><Option value="<<file>>">파일 이름</Option>
              </Dropdown>
            </div>
          ))}
          <div style={{ marginTop: 6 }}><StyleEditor value={p.style} onChange={(st) => set({ style: st })} compact /></div>
          <div className="row" style={{ marginTop: 6 }}><span className="muted">시작 쪽 번호</span><Input size="small" type="number" style={{ width: 80 }} value={String(p.start)} onChange={(_, v) => set({ start: Math.max(1, parseInt(v.value) || 1) })} /></div>
        </Section>
      )}
      {kind === "pagenum" && (
        <Section title="내용">
          <div className="row wrap">
            <Field label="형식">
              <Dropdown value={p.num_format.replace("{n}", "1").replace("{total}", "N")} selectedOptions={[p.num_format]} onOptionSelect={(_, v) => set({ num_format: v.optionValue as string })} style={{ minWidth: 130 }}>
                {["{n}", "{n} / {total}", "- {n} -", "{n}쪽", "Page {n}", "Page {n} of {total}"].map((f) => <Option key={f} value={f}>{f.replace("{n}", "1").replace("{total}", "N")}</Option>)}
              </Dropdown>
            </Field>
            <Field label="번호 스타일">
              <Dropdown value={{ "1": "1, 2, 3", i: "i, ii, iii", I: "I, II, III", a: "a, b, c", A: "A, B, C" }[p.num_style]} selectedOptions={[p.num_style]} onOptionSelect={(_, v) => set({ num_style: v.optionValue as string })} style={{ minWidth: 110 }}>
                <Option value="1">1, 2, 3</Option><Option value="i">i, ii, iii</Option><Option value="I">I, II, III</Option><Option value="a">a, b, c</Option><Option value="A">A, B, C</Option>
              </Dropdown>
            </Field>
            <Field label="시작 번호"><Input type="number" style={{ width: 80 }} value={String(p.start)} onChange={(_, v) => set({ start: Math.max(1, parseInt(v.value) || 1) })} /></Field>
          </div>
          <StyleEditor value={p.style} onChange={(st) => set({ style: st })} compact />
        </Section>
      )}
      {kind === "bates" && (
        <Section title="내용">
          <div className="row wrap">
            <Field label="접두사"><Input style={{ width: 110 }} value={p.prefix} onChange={(_, v) => set({ prefix: v.value })} /></Field>
            <Field label="자릿수"><Input type="number" style={{ width: 70 }} value={String(p.digits)} onChange={(_, v) => set({ digits: Math.max(1, Math.min(12, parseInt(v.value) || 6)) })} /></Field>
            <Field label="시작 번호"><Input type="number" style={{ width: 90 }} value={String(p.start)} onChange={(_, v) => set({ start: Math.max(0, parseInt(v.value) || 0) })} /></Field>
            <Field label="접미사"><Input style={{ width: 90 }} value={p.suffix} onChange={(_, v) => set({ suffix: v.value })} /></Field>
          </div>
          <div className="muted" style={{ marginBottom: 6 }}>예: {p.prefix}{String(p.start).padStart(p.digits, "0")}{p.suffix}</div>
          <StyleEditor value={p.style} onChange={(st) => set({ style: st })} compact />
        </Section>
      )}
      {kind !== "background" && (
        <Section title="위치">
          <div className="row" style={{ alignItems: "flex-start", gap: 18 }}>
            {kind !== "header" && <div><div className="muted" style={{ marginBottom: 4 }}>기준 위치</div><PositionGrid value={p.position} onChange={(v) => set({ position: v })} /></div>}
            <div className="row wrap" style={{ flex: 1 }}>
              {["왼쪽", "위", "오른쪽", "아래"].map((l, i) => (
                <Field key={l} label={`${l} 여백 (mm)`}><Input size="small" type="number" style={{ width: 80 }} value={String(marginMm[i])} onChange={(_, v) => set({ margin: p.margin.map((x, j) => (j === i ? pt(parseFloat(v.value) || 0) : x)) as DecoParams["margin"] })} /></Field>
              ))}
              {kind === "watermark" && (
                <>
                  <Field label="가로 이동 (mm)"><Input size="small" type="number" style={{ width: 80 }} value={String(+mm(p.offset_x).toFixed(1))} onChange={(_, v) => set({ offset_x: pt(parseFloat(v.value) || 0) })} /></Field>
                  <Field label="세로 이동 (mm)"><Input size="small" type="number" style={{ width: 80 }} value={String(+mm(p.offset_y).toFixed(1))} onChange={(_, v) => set({ offset_y: pt(parseFloat(v.value) || 0) })} /></Field>
                </>
              )}
            </div>
          </div>
        </Section>
      )}
      {(kind === "watermark" || kind === "background") && (
        <Section title="설정">
          {kind === "watermark" && (
            <div className="row" style={{ marginBottom: 6 }}>
              <span className="muted" style={{ width: 60 }}>각도</span>
              <Slider min={-180} max={180} value={p.rotation} onChange={(_, v) => set({ rotation: v.value })} />
              <Input size="small" type="number" style={{ width: 70 }} value={String(p.rotation)} onChange={(_, v) => set({ rotation: parseFloat(v.value) || 0 })} />
              {[0, 45, -45, 90].map((a) => <Button key={a} size="small" onClick={() => set({ rotation: a })}>{a}°</Button>)}
            </div>
          )}
          <div className="row" style={{ marginBottom: 6 }}><span className="muted" style={{ width: 60 }}>투명도</span><OpacitySlider value={p.opacity} onChange={(v) => set({ opacity: v })} /></div>
          {kind === "watermark" && (
            <RadioGroup layout="horizontal" value={p.behind ? "behind" : "front"} onChange={(_, v) => set({ behind: v.value === "behind" })}>
              <Radio value="front" label="문서 내용 위에 표시" /><Radio value="behind" label="문서 내용 뒤에 표시" />
            </RadioGroup>
          )}
        </Section>
      )}
      <Section title="페이지 범위">
        <PageRangeField value={p.range} onChange={(v) => set({ range: v })} count={d.info.pages.length} current={d.page} selected={d.selPages} />
        <RadioGroup layout="horizontal" value={p.subset} onChange={(_, v) => set({ subset: v.value })} style={{ marginTop: 4 }}>
          <Radio value="all" label="모든 페이지" /><Radio value="odd" label="홀수 페이지" /><Radio value="even" label="짝수 페이지" />
        </RadioGroup>
      </Section>
    </Dlg>
  );
}

export function DecoTemplatesDialog({ kind }: { kind: DecoParams["kind"] }) {
  const d = useDoc();
  const user = useApp((s) => s.settings.templates[kind] ?? []);
  const all = [...BUILTIN_TEMPLATES[kind].map((t) => ({ ...t, builtin: true })), ...user.map((t) => ({ name: t.name, params: t.params as Partial<DecoParams>, builtin: false }))];
  const [sel, setSel] = useState(0);
  const pick = () => ({ ...defaultDeco(kind), ...all[sel].params, kind });
  return (
    <Dlg title={`템플릿에서 ${KIND_LABEL[kind]} 추가`} okLabel="적용" onOk={async () => !!(await edit(`${KIND_LABEL[kind]} 추가`, () => api.addDeco(d.info.id, pick())))}
      extraActions={<Button style={{ marginRight: "auto" }} icon={<I.EditRegular />} onClick={() => openDialog("deco", { kind, initial: pick() })}>수정 후 적용</Button>}>
      <div style={{ border: "1px solid var(--t-E4DCF4)", borderRadius: 6, maxHeight: 300, overflow: "auto" }}>
        {all.map((t, i) => (
          <div key={i} className={"list-item" + (i === sel ? " active" : "")} onClick={() => setSel(i)} onDoubleClick={() => openDialog("deco", { kind, initial: { ...defaultDeco(kind), ...t.params, kind } })}>
            <I.DocumentCopyRegular />
            <span style={{ flex: 1 }}>{t.name}</span>
            {t.builtin ? <span className="muted">기본</span> : (
              <Button size="small" appearance="subtle" icon={<I.DeleteRegular />} onClick={(e) => { e.stopPropagation(); const tt = useApp.getState().settings.templates; saveSettings({ templates: { ...tt, [kind]: (tt[kind] ?? []).filter((x) => x.name !== t.name) } }); setSel(0); }} />
            )}
          </div>
        ))}
      </div>
      <div className="muted" style={{ marginTop: 8 }}>[{KIND_LABEL[kind]} 추가] 창의 [템플릿 저장]으로 나만의 템플릿을 만들 수 있습니다.</div>
    </Dlg>
  );
}

export function DecoManageDialog({ kind, mode }: { kind: DecoParams["kind"]; mode: "edit" | "remove" }) {
  const d = useDoc();
  const [list, setList] = useState<DecoInfo[] | null>(null);
  const [sel, setSel] = useState<string[]>([]);
  useEffect(() => {
    api.listDecos(d.info.id).then((l) => {
      const f = l.filter((x) => x.kind === kind);
      setList(f);
      setSel(mode === "remove" ? f.map((x) => x.id) : f[0] ? [f[0].id] : []);
    });
  }, []);
  const describe = (x: DecoInfo) => {
    const p = x.params;
    const what = kind === "watermark" ? (p.text ? `"${p.text.split("\n")[0]}"` : "이미지") : kind === "background" ? (p.fill ? `색상 ${p.fill}` : "이미지") : kind === "header" ? p.hf.filter(Boolean).join(" | ") || "(빈 내용)" : kind === "pagenum" ? p.num_format.replace("{n}", "1").replace("{total}", "N") : `${p.prefix}${String(p.start).padStart(p.digits, "0")}`;
    return `${what} · ${x.pages.length}쪽에 적용`;
  };
  return (
    <Dlg title={`${KIND_LABEL[kind]} ${mode === "edit" ? "편집" : "제거"}`} okLabel={mode === "edit" ? "편집" : "제거"} okDisabled={!sel.length} onOk={async () => {
      if (mode === "edit") {
        const x = list!.find((y) => y.id === sel[0]);
        if (x) openDialog("deco", { kind, editId: x.id, initial: x.params });
        return false;
      }
      return !!(await edit(`${KIND_LABEL[kind]} 제거`, () => api.removeDecos(d.info.id, sel, null)));
    }}>
      {list == null ? <Spinner size="tiny" /> : list.length === 0 ? <div>이 문서에는 이 프로그램으로 추가한 {KIND_LABEL[kind]}가 없습니다.</div> : (
        <div style={{ border: "1px solid var(--t-E4DCF4)", borderRadius: 6, maxHeight: 300, overflow: "auto" }}>
          {list.map((x) => (
            <div key={x.id} className={"list-item" + (sel.includes(x.id) ? " active" : "")} onClick={() => setSel(mode === "edit" ? [x.id] : sel.includes(x.id) ? sel.filter((y) => y !== x.id) : [...sel, x.id])}>
              {mode === "remove" && <Checkbox checked={sel.includes(x.id)} />}
              <span>{describe(x)}</span>
            </div>
          ))}
        </div>
      )}
    </Dlg>
  );
}
