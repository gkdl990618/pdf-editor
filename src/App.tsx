import React, { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { Spinner, Button } from "@fluentui/react-components";
import * as I from "@fluentui/react-icons";
import { api } from "./api";
import { useApp, loadSettings, openPath, toast, setTool, activeDoc, updateDoc, run, addDoc } from "./store";
import { saveDoc, undo, redo, openFiles, closeDoc, quitApp, copyItem, pasteItem, selectAllText, deleteSelection, nudgeSelection, zoomStep, fit, pageStep, gotoPage, readingMode, toggleFullscreen, deleteSelectedPages, isOfficeFile, convertAndOpen } from "./actions";
import { TitleBar, DocTabs, StatusBar } from "./components/Chrome";
import Ribbon from "./components/Ribbon";
import LeftPanel from "./components/LeftPanel";
import RightPanel from "./components/RightPanel";
import Viewer from "./components/Viewer";
import ContextMenu from "./components/ContextMenu";
import { StartScreen, Backstage, Organizer } from "./components/Screens";
import * as PD from "./dialogs/PageDialogs";
import * as DD from "./dialogs/DecoDialogs";
import * as MD from "./dialogs/MiscDialogs";
import * as TD from "./dialogs/ToolDialogs";

function DialogHost() {
  const dlg = useApp((s) => s.dialog);
  const hasDoc = useApp((s) => s.active != null);
  if (!dlg) return null;
  const p = (dlg.props ?? {}) as Record<string, any>;
  const needsDoc = !["merge", "compress", "identity", "measure", "stamp-create", "stamp-manage", "signature", "signature-manage", "password"].includes(dlg.type);
  if (needsDoc && !hasDoc) return null;
  switch (dlg.type) {
    case "extract": return <PD.ExtractDialog />;
    case "split": return <PD.SplitDialog />;
    case "page-split": return <PD.PageSplitDialog />;
    case "insert": return <PD.InsertDialog mode={p.mode} at={p.at} />;
    case "crop": return <PD.CropDialog rect={p.rect} page={p.page} />;
    case "rotate": return <PD.RotateDialog />;
    case "resize": return <PD.ResizeDialog />;
    case "replace": return <PD.ReplaceDialog />;
    case "labels": return <PD.LabelsDialog />;
    case "boxes": return <PD.BoxesDialog />;
    case "merge": return <PD.MergeDialog />;
    case "compress": return <PD.CompressDialog />;
    case "export-images": return <PD.ExportImagesDialog />;
    case "export-text": return <PD.ExportTextDialog />;
    case "properties": return <PD.PropertiesDialog />;
    case "print": return <PD.PrintDialog />;
    case "password": return <PD.PasswordDialog path={p.path} wrong={p.wrong} />;
    case "auto-bookmark": return <PD.AutoBookmarkDialog />;
    case "memo": return <PD.MemoDialog />;
    case "deco": return <DD.DecoDialog key={JSON.stringify(p).slice(0, 80)} kind={p.kind} editId={p.editId} initial={p.initial} />;
    case "deco-templates": return <DD.DecoTemplatesDialog kind={p.kind} />;
    case "deco-manage": return <DD.DecoManageDialog kind={p.kind} mode={p.mode} />;
    case "link": return <MD.LinkDialog page={p.page} rect={p.rect} annotId={p.annotId} model={p.model} />;
    case "identity": return <MD.IdentityDialog />;
    case "measure": return <MD.MeasureDialog />;
    case "stamp-create": return <MD.StampCreateDialog mode={p.mode} />;
    case "stamp-manage": return <MD.StampManageDialog />;
    case "signature": return <MD.SignatureDialog />;
    case "signature-manage": return <MD.SignatureManageDialog />;
    case "convert": return <TD.ConvertDialog format={p.format} />;
    case "office-to-pdf": return <TD.OfficeToPdfDialog />;
    case "security": return <TD.SecurityDialog />;
    case "batch": return <TD.BatchDialog />;
    case "compare": return <TD.CompareDialog />;
    case "ocr": return <TD.OcrDialog />;
    default: return null;
  }
}

function Toasts() {
  const toasts = useApp((s) => s.toasts);
  const aiView = useApp((s) => s.aiView && s.right === "ai");
  const rightWidth = useApp((s) => s.settings.ui.rightWidth);
  return (
    <div className="toasts" style={aiView ? { right: rightWidth + 18 } : undefined}>
      {toasts.map((t) => (
        <div key={t.id} className={"toast " + t.kind}>
          {t.kind === "error" ? <I.ErrorCircleRegular /> : t.kind === "success" ? <I.CheckmarkCircleRegular /> : <I.InfoRegular />}
          <span>{t.text}</span>
          {t.action && <button onClick={t.action.run}>{t.action.label}</button>}
        </div>
      ))}
    </div>
  );
}

function Busy() {
  const busy = useApp((s) => s.busy);
  if (!busy) return null;
  return <div className="busy"><Spinner size="tiny" />{busy}</div>;
}

async function openDropped(paths: string[]) {
  const pdfs = paths.filter((p) => /\.pdf$/i.test(p));
  const imgs = paths.filter((p) => /\.(png|jpe?g|bmp|gif|tiff?|webp)$/i.test(p));
  const office = paths.filter((p) => isOfficeFile(p));
  for (const p of pdfs) await openPath(p);
  if (imgs.length) {
    const info = await run("이미지를 PDF로 만드는 중", () => api.fromImages(imgs));
    if (info) addDoc(info);
  }
  for (const p of office) await convertAndOpen(p);
  if (!pdfs.length && !imgs.length && !office.length && paths.length) toast("PDF, 이미지, Office·한글 파일만 열 수 있습니다", "error");
}

function useGlobalKeys() {
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      const typing = t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable;
      const ctrl = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      const st = useApp.getState();
      const d = activeDoc();
      if (ctrl && k === "o") { e.preventDefault(); openFiles(); return; }
      if (ctrl && k === "s") { e.preventDefault(); saveDoc(undefined, e.shiftKey); return; }
      if (ctrl && k === "p") { e.preventDefault(); if (d) useApp.setState({ dialog: { type: "print" } }); return; }
      if (ctrl && k === "w") { e.preventDefault(); if (d) closeDoc(d.info.id); return; }
      if (ctrl && k === "f") { e.preventDefault(); if (d) { useApp.setState({ left: "search" }); } return; }
      if (ctrl && e.key === "Tab") {
        e.preventDefault();
        const o = st.order;
        if (o.length > 1 && st.active != null) {
          const i = o.indexOf(st.active);
          useApp.setState({ active: o[(i + (e.shiftKey ? -1 : 1) + o.length) % o.length] });
        }
        return;
      }
      if (e.key === "F11") { e.preventDefault(); toggleFullscreen(); return; }
      if (typing) return;
      if (ctrl && k === "z" && !e.shiftKey) { e.preventDefault(); undo(); return; }
      if (ctrl && (k === "y" || (k === "z" && e.shiftKey))) { e.preventDefault(); redo(); return; }
      if (ctrl && k === "a") { e.preventDefault(); selectAllText(); return; }
      if (ctrl && k === "c") { e.preventDefault(); copyItem(false); return; }
      if (ctrl && k === "x") { e.preventDefault(); copyItem(true); return; }
      if (ctrl && k === "v") { e.preventDefault(); pasteItem(); return; }
      if (ctrl && (e.key === "=" || e.key === "+")) { e.preventDefault(); zoomStep(1); return; }
      if (ctrl && e.key === "-") { e.preventDefault(); zoomStep(-1); return; }
      if (ctrl && e.key === "0") { e.preventDefault(); fit("page"); return; }
      if (e.key === "Escape") {
        if (st.backstage) { useApp.setState({ backstage: false }); return; }
        if (st.reading) { readingMode(false); return; }
        if (st.tool !== "select") { setTool("select"); return; }
        if (d) updateDoc(d.info.id, { sel: null, textSel: null });
        return;
      }
      if (!d) return;
      if (e.key === "Delete" || e.key === "Backspace") {
        if (d.sel) { e.preventDefault(); deleteSelection(); }
        else if (st.organizer && d.selPages.length) { e.preventDefault(); deleteSelectedPages(); }
        return;
      }
      if (d.sel && ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) {
        e.preventDefault();
        const s = e.shiftKey ? 10 : 1;
        nudgeSelection(e.key === "ArrowLeft" ? -s : e.key === "ArrowRight" ? s : 0, e.key === "ArrowUp" ? -s : e.key === "ArrowDown" ? s : 0);
        return;
      }
      if (e.key === "PageDown" || (e.key === "ArrowRight" && !st.organizer)) { if (e.key === "PageDown" || d.mode === "single" || d.mode === "two") { e.preventDefault(); pageStep(1); } return; }
      if (e.key === "PageUp" || (e.key === "ArrowLeft" && !st.organizer)) { if (e.key === "PageUp" || d.mode === "single" || d.mode === "two") { e.preventDefault(); pageStep(-1); } return; }
      if (e.key === "Home" && ctrl) { e.preventDefault(); gotoPage(0); return; }
      if (e.key === "End" && ctrl) { e.preventDefault(); gotoPage(d.info.pages.length - 1); return; }
      // single-letter tool shortcuts
      if (!ctrl && !e.altKey) {
        const map: Record<string, Parameters<typeof setTool>[0]> = { v: "select", h: "hand" };
        if (map[k]) setTool(map[k]);
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);
}

export default function App() {
  const active = useApp((s) => s.active);
  const order = useApp((s) => s.order);
  const backstage = useApp((s) => s.backstage);
  const organizer = useApp((s) => s.organizer);
  const reading = useApp((s) => s.reading);
  const tile = useApp((s) => s.tile);
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  useGlobalKeys();

  useEffect(() => {
    loadSettings();
    api.fonts().then((fonts) => useApp.setState({ fonts })).catch(() => {});
    api.startupFiles().then((files) => files.forEach((f) => openPath(f))).catch(() => {});
    const un1 = listen<string[]>("open-files", (e) => e.payload.forEach((f) => openPath(f)));
    // window-level listener: still fires after the claude.ai child view is added to the window
    const un2 = getCurrentWindow().onDragDropEvent((e) => {
      if (e.payload.type === "drop") openDropped(e.payload.paths);
    });
    const un3 = getCurrentWindow().onCloseRequested(async (e) => {
      const dirty = Object.values(useApp.getState().docs).some((x) => x.info.dirty);
      if (dirty) {
        e.preventDefault();
        quitApp();
      }
    });
    // fonts loaded lazily on Windows: retry once after startup
    const t = setTimeout(() => api.fonts().then((fonts) => fonts.length && useApp.setState({ fonts })).catch(() => {}), 4000);
    return () => {
      un1.then((f) => f());
      un2.then((f) => f());
      un3.then((f) => f());
      clearTimeout(t);
    };
  }, []);

  const second = tile !== "none" && order.length > 1 && active != null ? order[(order.indexOf(active) + 1) % order.length] : null;

  return (
    <div className={"app" + (reading ? " reading" : "")}>
      <TitleBar />
      <Ribbon />
      <DocTabs />
      <div className="main">
        <LeftPanel />
        <div className={"center " + (tile !== "none" ? tile : "")}>
          {!d ? (
            <StartScreen />
          ) : organizer ? (
            <Organizer d={d} />
          ) : (
            <>
              <Viewer key={d.info.id} docId={d.info.id} />
              {second != null && <div style={{ width: tile === "vertical" ? 3 : undefined, height: tile === "horizontal" ? 3 : undefined, background: "var(--t-CCBDEE)", flex: "none" }} />}
              {second != null && (
                <div style={{ flex: 1, display: "flex", minWidth: 0, minHeight: 0 }} onPointerDown={() => useApp.setState({ active: second })}>
                  <Viewer key={"t" + second} docId={second} />
                </div>
              )}
            </>
          )}
        </div>
        <RightPanel />
      </div>
      <StatusBar />
      {reading && (
        <div className="reading-exit">
          <Button appearance="primary" icon={<I.DismissRegular />} onClick={() => readingMode(false)}>읽기 모드 종료 (Esc)</Button>
        </div>
      )}
      {backstage && <Backstage />}
      <DialogHost />
      <MD.ConfirmHost />
      <ContextMenu />
      <Toasts />
      <Busy />
    </div>
  );
}
