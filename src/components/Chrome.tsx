import React, { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import * as I from "@fluentui/react-icons";
import { Tooltip } from "@fluentui/react-components";
import { useApp, updateDoc, saveSettings } from "../store";
import { saveDoc, undo, redo, quitApp, closeDoc, openFiles, gotoPage, pageStep, setZoom, fit } from "../actions";
import { startSearch } from "./LeftPanel";

export function TitleBar() {
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const author = useApp((s) => s.settings.author);
  const [max, setMax] = useState(false);
  const [q, setQ] = useState("");
  useEffect(() => {
    const w = getCurrentWindow();
    w.isMaximized().then(setMax).catch(() => {});
    const un = w.onResized(() => w.isMaximized().then(setMax).catch(() => {}));
    return () => {
      un.then((f) => f());
    };
  }, []);
  const title = d ? `${d.info.dirty ? "● " : ""}${d.info.name} - PDF editor` : "PDF editor";
  useEffect(() => {
    getCurrentWindow().setTitle(title).catch(() => {});
  }, [title]);
  return (
    <div className="titlebar" data-tauri-drag-region onDoubleClick={(e) => { if ((e.target as HTMLElement).dataset.tauriDragRegion !== undefined) getCurrentWindow().toggleMaximize(); }}>
      <img src="/app-icon.png" className="appicon" alt="" data-tauri-drag-region />
      <div className="qat">
        <Tooltip content="저장 (Ctrl+S)" relationship="label"><button className="qbtn" disabled={!d} onClick={() => saveDoc()}><I.SaveRegular /></button></Tooltip>
        <Tooltip content={d?.info.undo_label ? `실행 취소: ${d.info.undo_label} (Ctrl+Z)` : "실행 취소 (Ctrl+Z)"} relationship="label"><button className="qbtn" disabled={!d?.info.can_undo} onClick={undo}><I.ArrowUndoRegular /></button></Tooltip>
        <Tooltip content={d?.info.redo_label ? `다시 실행: ${d.info.redo_label} (Ctrl+Y)` : "다시 실행 (Ctrl+Y)"} relationship="label"><button className="qbtn" disabled={!d?.info.can_redo} onClick={redo}><I.ArrowRedoRegular /></button></Tooltip>
        <Tooltip content="열기 (Ctrl+O)" relationship="label"><button className="qbtn" onClick={openFiles}><I.FolderOpenRegular /></button></Tooltip>
      </div>
      <div className="title" data-tauri-drag-region>{title}</div>
      <div className="tsearch">
        <I.SearchRegular style={{ color: "var(--t-6A4AAD)" }} />
        <input
          placeholder={d ? "문서에서 검색 (Ctrl+F)" : "검색"}
          value={q}
          disabled={!d}
          id="title-search"
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter" && d && q.trim()) {
              useApp.setState({ left: "search" });
              startSearch(d.info.id, q.trim());
            }
          }}
        />
      </div>
      <Tooltip content={author ? `작성자: ${author}` : "ID 편집 (작성자 이름 설정)"} relationship="label">
        <div className="user" onClick={() => useApp.setState({ dialog: { type: "identity" } })}>{(author || "U").slice(0, 1)}</div>
      </Tooltip>
      <div className="winctl">
        <button onClick={() => getCurrentWindow().minimize()} title="최소화"><I.SubtractRegular /></button>
        <button onClick={() => getCurrentWindow().toggleMaximize()} title={max ? "이전 크기로 복원" : "최대화"}>{max ? <I.SquareMultipleRegular /> : <I.MaximizeRegular />}</button>
        <button className="close" onClick={quitApp} title="닫기"><I.DismissRegular /></button>
      </div>
    </div>
  );
}

export function DocTabs() {
  const order = useApp((s) => s.order);
  const docs = useApp((s) => s.docs);
  const active = useApp((s) => s.active);
  if (!order.length) return null;
  return (
    <div className="dtabs">
      {order.map((id) => {
        const d = docs[id];
        if (!d) return null;
        return (
          <div key={id} className={"dtab" + (id === active ? " active" : "")} onMouseDown={(e) => { if (e.button === 1) { e.preventDefault(); closeDoc(id); } }} onClick={() => useApp.setState({ active: id })} title={d.info.path ?? d.info.name}>
            <I.DocumentPdfRegular style={{ color: "#C62828", flex: "none" }} />
            <span className="nm">{d.info.name}</span>
            {d.info.dirty && <span className="dot" title="저장하지 않은 변경 내용" />}
            <button className="x" onClick={(e) => { e.stopPropagation(); closeDoc(id); }} title="닫기"><I.DismissRegular fontSize={12} /></button>
          </div>
        );
      })}
      <button className="dtab-add" title="PDF 열기" onClick={openFiles}><I.AddRegular /></button>
    </div>
  );
}

export function StatusBar() {
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const tool = useApp((s) => s.tool);
  const [pg, setPg] = useState("");
  useEffect(() => setPg(d ? String(d.page + 1) : ""), [d?.page, d?.info.id]);
  if (!d) return <div className="statusbar"><span>PDF editor</span><div className="grow" /></div>;
  const n = d.info.pages.length;
  const label = d.info.pages[d.page]?.label;
  const pm = d.info.pages[d.page];
  const setMode = (mode: typeof d.mode) => {
    updateDoc(d.info.id, { mode });
    saveSettings({ ui: { ...useApp.getState().settings.ui, mode } });
  };
  const toolNames: Record<string, string> = { select: "선택", hand: "손 도구", highlight: "강조", area: "영역 강조", underline: "밑줄", strikeout: "취소선", squiggly: "구불구불한 선", caret: "삽입 기호", ink: "연필", eraser: "지우개", typewriter: "타자기", textbox: "텍스트 박스", callout: "텍스트 말풍선", square: "사각형", circle: "원", line: "선", arrow: "화살표", polygon: "다각형", polyline: "연결선", note: "노트", distance: "거리 측정", perimeter: "둘레 측정", area_measure: "영역 측정", stamp: "스탬프", file: "첨부 파일", "add-text": "텍스트 추가", "add-image": "이미지 추가", "add-link": "링크 추가", crop: "자르기", "zoom-area": "영역 확대", screenshot: "스크린샷", "edit-text": "기존 텍스트 수정" };
  return (
    <div className="statusbar">
      <span>{pm ? `${(pm.w * 25.4 / 72).toFixed(0)} × ${(pm.h * 25.4 / 72).toFixed(0)} mm` : ""}</span>
      <span className="muted">도구: {toolNames[tool] ?? tool}{tool !== "select" ? " (Esc: 해제)" : ""}</span>
      <div className="grow" />
      <button className="sb" onClick={() => gotoPage(0)} title="첫 페이지"><I.ArrowPreviousRegular /></button>
      <button className="sb" onClick={() => pageStep(-1)} title="이전 페이지"><I.ChevronLeftRegular /></button>
      <input className="pg" value={pg} onChange={(e) => setPg(e.target.value)} onKeyDown={(e) => { e.stopPropagation(); if (e.key === "Enter") { const v = parseInt(pg); if (!Number.isNaN(v)) gotoPage(v - 1); } }} onBlur={() => setPg(String(d.page + 1))} />
      <span>/ {n}{label && label !== String(d.page + 1) ? ` (${label})` : ""}</span>
      <button className="sb" onClick={() => pageStep(1)} title="다음 페이지"><I.ChevronRightRegular /></button>
      <button className="sb" onClick={() => gotoPage(n - 1)} title="마지막 페이지"><I.ArrowNextRegular /></button>
      <div className="grow" />
      <button className={"sb" + (d.mode === "single" ? " on" : "")} onClick={() => setMode("single")} title="단일 페이지"><I.DocumentOnePageRegular /></button>
      <button className={"sb" + (d.mode === "continuous" ? " on" : "")} onClick={() => setMode("continuous")} title="단일 페이지 스크롤"><I.DocumentPageBreakRegular /></button>
      <button className={"sb" + (d.mode === "two-continuous" ? " on" : "")} onClick={() => setMode("two-continuous")} title="두 페이지 스크롤"><I.BookOpenRegular /></button>
      <button className="sb" onClick={() => fit("width")} title="너비 맞추기"><I.ArrowAutofitWidthRegular /></button>
      <button className="sb" onClick={() => fit("page")} title="창 맞추기"><I.PageFitRegular /></button>
      <button className="sb" onClick={() => setZoom(d.zoom / 1.1)} title="축소"><I.SubtractRegular /></button>
      <input type="range" min={10} max={400} value={Math.min(400, d.zoom)} onChange={(e) => setZoom(parseFloat(e.target.value))} />
      <button className="sb" onClick={() => setZoom(d.zoom * 1.1)} title="확대"><I.AddRegular /></button>
      <span style={{ width: 44, textAlign: "right" }}>{Math.round(d.zoom)}%</span>
    </div>
  );
}
