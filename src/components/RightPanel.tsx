import React, { useEffect, useRef, useState } from "react";
import * as I from "@fluentui/react-icons";
import { Button, Input, Textarea, Dropdown, Option, Switch, Field } from "@fluentui/react-components";
import { api, type AnnotInfo, type AnnotModel, type ObjInfo, type ObjModel } from "../api";
import { useApp, saveSettings, type DocView } from "../store";
import { edit, deleteSelection } from "../actions";
import { getAnnots, getObjects, usePageData } from "../pageData";
import { ColorPicker, OpacitySlider, SizeInput, StyleEditor, Section, fmtBytes } from "./common";
import AiPanel from "./AiPanel";

const ARROWS = ["None", "OpenArrow", "ClosedArrow", "Circle", "Square", "Diamond", "Butt", "Slash"];
const ARROW_LABEL: Record<string, string> = { None: "없음", OpenArrow: "열린 화살표", ClosedArrow: "닫힌 화살표", Circle: "원", Square: "사각형", Diamond: "마름모", Butt: "직각선", Slash: "사선" };
const KIND_LABEL: Record<string, string> = {
  highlight: "강조", area: "영역 강조", underline: "밑줄", strikeout: "취소선", squiggly: "구불구불한 선", caret: "삽입 기호", ink: "연필",
  freetext: "텍스트 주석", square: "사각형", circle: "원", line: "선", polygon: "다각형", polyline: "연결선", note: "노트", stamp: "스탬프",
  file: "첨부 파일", link: "링크", distance: "거리 측정", perimeter: "둘레 측정", area_measure: "영역 측정",
};

function AnnotProps({ d, a, page }: { d: DocView; a: AnnotInfo; page: number }) {
  const m = a.model;
  const [contents, setContents] = useState(m.contents);
  const [text, setText] = useState(m.text);
  const [uri, setUri] = useState(m.uri ?? "");
  useEffect(() => {
    setContents(m.contents);
    setText(m.text);
    setUri(m.uri ?? "");
  }, [a.id, m.contents, m.text, m.uri]);
  const apply = (patch: Partial<AnnotModel>) => edit(null, () => api.updateAnnot(d.info.id, page, a.id, { model: { ...m, ...patch } }));
  const k = m.kind;
  const hasFill = ["square", "circle", "polygon", "freetext"].includes(k);
  const hasWidth = ["square", "circle", "polygon", "polyline", "line", "ink", "freetext", "distance", "perimeter", "area_measure", "link"].includes(k);
  const hasDash = ["square", "circle", "polygon", "polyline", "line", "freetext", "link"].includes(k);
  if (!a.editable && k !== "stamp") {
    return (
      <div>
        <Section title={KIND_LABEL[k] ?? a.subtype}>
          <div className="muted">다른 프로그램에서 만든 주석입니다. 이동·삭제와 메모 편집이 가능합니다.</div>
        </Section>
        <Field label="메모"><Textarea value={contents} onChange={(_, v) => setContents(v.value)} onBlur={() => contents !== m.contents && apply({ contents })} resize="vertical" /></Field>
        <Button icon={<I.DeleteRegular />} style={{ marginTop: 10 }} onClick={deleteSelection}>삭제</Button>
      </div>
    );
  }
  return (
    <div>
      <Section title={KIND_LABEL[k] ?? a.subtype}>
        {k !== "stamp" && (
          <div className="row" style={{ marginBottom: 8 }}>
            <span className="muted" style={{ width: 56 }}>{k === "freetext" ? "테두리색" : "색"}</span>
            <ColorPicker value={m.color} onChange={(c) => apply({ color: c ?? "#000000" })} />
            {hasFill && (
              <>
                <span className="muted">채우기</span>
                <ColorPicker value={m.fill} allowNone onChange={(c) => apply({ fill: c })} />
              </>
            )}
          </div>
        )}
        <div className="row" style={{ marginBottom: 8 }}>
          <span className="muted" style={{ width: 56 }}>불투명도</span>
          <OpacitySlider value={m.opacity} onChange={(v) => apply({ opacity: v })} />
        </div>
        {hasWidth && (
          <div className="row" style={{ marginBottom: 8 }}>
            <span className="muted" style={{ width: 56 }}>두께</span>
            <SizeInput value={m.width} min={0} max={30} step={0.5} onChange={(v) => apply({ width: v })} />
            {hasDash && <Switch label="점선" checked={m.dash} onChange={(_, v) => apply({ dash: !!v.checked })} />}
          </div>
        )}
        {k === "line" && (
          <div className="row" style={{ marginBottom: 8 }}>
            <span className="muted" style={{ width: 56 }}>화살표</span>
            <Dropdown size="small" style={{ minWidth: 90 }} value={ARROW_LABEL[m.start_arrow] ?? m.start_arrow} selectedOptions={[m.start_arrow]} onOptionSelect={(_, v) => apply({ start_arrow: v.optionValue as string })}>
              {ARROWS.map((x) => <Option key={x} value={x}>{ARROW_LABEL[x]}</Option>)}
            </Dropdown>
            <Dropdown size="small" style={{ minWidth: 90 }} value={ARROW_LABEL[m.end_arrow] ?? m.end_arrow} selectedOptions={[m.end_arrow]} onOptionSelect={(_, v) => apply({ end_arrow: v.optionValue as string })}>
              {ARROWS.map((x) => <Option key={x} value={x}>{ARROW_LABEL[x]}</Option>)}
            </Dropdown>
          </div>
        )}
      </Section>
      {k === "freetext" && (
        <Section title="텍스트">
          <Textarea value={text} onChange={(_, v) => setText(v.value)} onBlur={() => text !== m.text && apply({ text })} resize="vertical" style={{ width: "100%", marginBottom: 8 }} />
          <StyleEditor value={m.style ?? { family: "Malgun Gothic", size: 12, bold: false, italic: false, color: "#000000", align: "left", line_height: 1.25, underline: false }} onChange={(st) => apply({ style: st })} />
        </Section>
      )}
      {k === "link" && (
        <Section title="링크">
          <Field label="웹 주소 (URL)"><Input value={uri} onChange={(_, v) => setUri(v.value)} onBlur={() => uri !== (m.uri ?? "") && apply({ uri })} /></Field>
          <Switch label="테두리 표시" checked={m.border} onChange={(_, v) => apply({ border: !!v.checked })} />
        </Section>
      )}
      {m.measure && (
        <Section title="측정">
          <div style={{ fontSize: 15, fontWeight: 600, color: "var(--t-5A3D99)", marginBottom: 6 }}>{m.measure.value || m.contents}</div>
          <div className="muted">축척: {m.measure.from_value} {m.measure.from_unit} = {m.measure.to_value} {m.measure.to_unit}</div>
          <Button size="small" style={{ marginTop: 6 }} onClick={() => apply({ measure: { ...useApp.getState().settings.measure } })}>현재 측정 설정으로 다시 계산</Button>
        </Section>
      )}
      {k !== "freetext" && (
        <Section title="메모">
          <Textarea value={contents} onChange={(_, v) => setContents(v.value)} onBlur={() => contents !== m.contents && apply({ contents })} resize="vertical" style={{ width: "100%" }} placeholder="이 주석에 메모를 남길 수 있습니다" />
        </Section>
      )}
      <div className="muted" style={{ marginBottom: 10 }}>작성자: {m.author || "(없음)"}</div>
      <Button icon={<I.DeleteRegular />} onClick={deleteSelection}>삭제</Button>
    </div>
  );
}

function ObjProps({ d, o, page }: { d: DocView; o: ObjInfo; page: number }) {
  const m = o.model;
  const [text, setText] = useState(m.text);
  useEffect(() => setText(m.text), [o.id, m.text]);
  const apply = (patch: Partial<ObjModel>) => edit(null, () => api.updateObject(d.info.id, page, o.id, { model: { ...m, ...patch } }));
  return (
    <div>
      <Section title={m.kind === "image" ? "이미지" : "추가한 텍스트"}>
        {m.kind === "text" && (
          <>
            <Textarea value={text} onChange={(_, v) => setText(v.value)} onBlur={() => text !== m.text && apply({ text })} resize="vertical" style={{ width: "100%", marginBottom: 8 }} />
            <StyleEditor value={m.style} onChange={(st) => apply({ style: st })} />
            <div className="row" style={{ marginTop: 8 }}>
              <span className="muted">배경</span>
              <ColorPicker value={m.fill ?? null} allowNone onChange={(c) => apply({ fill: c })} />
              <span className="muted">테두리</span>
              <ColorPicker value={m.border ?? null} allowNone onChange={(c) => apply({ border: c })} />
            </div>
          </>
        )}
        <div className="row" style={{ marginTop: 8 }}>
          <span className="muted">불투명도</span>
          <OpacitySlider value={m.opacity} onChange={(v) => apply({ opacity: v })} />
        </div>
      </Section>
      <div className="muted" style={{ marginBottom: 10 }}>페이지 내용으로 저장되며, 이 프로그램에서 다시 선택해 편집할 수 있습니다.</div>
      <Button icon={<I.DeleteRegular />} onClick={deleteSelection}>삭제</Button>
    </div>
  );
}

function SelectionProps({ d }: { d: DocView }) {
  const sel = d.sel;
  const page = sel?.page ?? 0;
  const rev = d.info.pages[page]?.rev ?? 0;
  const annots = usePageData(getAnnots, d.info.id, page, rev, !!sel && sel.kind === "annot");
  const objs = usePageData(getObjects, d.info.id, page, rev, !!sel && sel.kind === "obj");
  if (!sel) {
    return (
      <div>
        <Section title="문서 정보">
          <div className="muted" style={{ lineHeight: 1.8 }}>
            파일: {d.info.name}<br />
            페이지: {d.info.pages.length}쪽<br />
            PDF 버전: {d.info.version}<br />
            크기: {fmtBytes(d.info.file_size)}
          </div>
        </Section>
        <div className="muted">주석이나 추가한 개체를 선택하면 여기에서 속성을 바꿀 수 있습니다.</div>
      </div>
    );
  }
  if (sel.kind === "annot") {
    const a = annots?.find((x) => x.id === sel.id);
    return a ? <AnnotProps d={d} a={a} page={page} /> : null;
  }
  const o = objs?.find((x) => x.id === sel.id);
  return o ? <ObjProps d={d} o={o} page={page} /> : null;
}

export default function RightPanel() {
  const right = useApp((s) => s.right);
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const width = useApp((s) => s.settings.ui.rightWidth);
  const drag = useRef<{ x: number; w: number } | null>(null);
  if (!right) return null;
  return (
    <>
      <div
        className="resizer"
        onPointerDown={(e) => { drag.current = { x: e.clientX, w: width }; (e.target as HTMLElement).setPointerCapture(e.pointerId); }}
        onPointerMove={(e) => { if (drag.current) saveSettings({ ui: { ...useApp.getState().settings.ui, rightWidth: Math.max(260, Math.min(720, drag.current.w - (e.clientX - drag.current.x))) } }); }}
        onPointerUp={() => (drag.current = null)}
      />
      <div className="rpanel" style={{ width }}>
        <div className="phead">
          <div className="row" style={{ gap: 2 }}>
            <Button size="small" appearance={right === "props" ? "primary" : "subtle"} onClick={() => useApp.setState({ right: "props" })}>속성</Button>
            <Button size="small" appearance={right === "ai" ? "primary" : "subtle"} icon={<I.SparkleRegular />} onClick={() => useApp.setState({ right: "ai" })}>AI</Button>
          </div>
          <Button size="small" appearance="subtle" icon={<I.DismissRegular />} onClick={() => useApp.setState({ right: null })} />
        </div>
        <div className="pbody" style={right === "ai" ? { padding: 0, display: "flex", flexDirection: "column" } : undefined}>
          {right === "props" && (d ? <SelectionProps d={d} /> : <div className="muted">문서를 열면 속성을 볼 수 있습니다.</div>)}
          {right === "ai" && <AiPanel />}
        </div>
      </div>
    </>
  );
}
