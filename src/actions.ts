import { open as openDlg, save as saveDlg } from "@tauri-apps/plugin-dialog";
import { openPath as openExternal, openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, errMsg, type AnnotModel, type DocInfo, type ObjModel, type Rect } from "./api";
import {
  useApp, activeDoc, applyInfo, addDoc, run, toast, updateDoc, openDialog, confirmBox, openPath, requestScroll, getOpts, scaleOf, setTool,
  type DocView, type Tool,
} from "./store";
import { viewers, fitZoom, computeRows, rowOfPage } from "./components/Viewer";
import { getText, peekText, textRange } from "./pageData";

const get = useApp.getState;
const set = useApp.setState;

export const PDF_FILTER = [{ name: "PDF 문서", extensions: ["pdf"] }];
export const IMAGE_FILTER = [{ name: "이미지", extensions: ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"] }];

export async function pickPdf(multiple = false): Promise<string[]> {
  const r = await openDlg({ multiple, filters: PDF_FILTER });
  if (!r) return [];
  return Array.isArray(r) ? r : [r];
}

export async function pickFiles(filters = PDF_FILTER, multiple = true): Promise<string[]> {
  const r = await openDlg({ multiple, filters });
  if (!r) return [];
  return Array.isArray(r) ? r : [r];
}

export async function pickFolder(): Promise<string | null> {
  const r = await openDlg({ directory: true });
  return (Array.isArray(r) ? r[0] : r) ?? null;
}

export async function pickSave(defaultPath: string, filters = PDF_FILTER): Promise<string | null> {
  return (await saveDlg({ defaultPath, filters })) ?? null;
}

export async function openFiles() {
  const files = await pickPdf(true);
  for (const f of files) await openPath(f);
}

export async function newBlank() {
  await run("새 문서를 만드는 중", async () => addDoc(await api.newDoc(595.28, 841.89, 1)));
}

export async function createFromImages() {
  const files = await pickFiles(IMAGE_FILTER, true);
  if (!files.length) return;
  await run("이미지를 PDF로 만드는 중", async () => addDoc(await api.fromImages(files)));
}

function stem(name: string) {
  return name.replace(/\.pdf$/i, "");
}

export async function saveDoc(id?: number, as = false, version?: string): Promise<boolean> {
  const d = id != null ? get().docs[id] : activeDoc();
  if (!d) return false;
  let path = d.info.path;
  if (as || !path || version) {
    path = await pickSave(path ?? `${stem(d.info.name)}.pdf`);
    if (!path) return false;
  }
  const info = await run("저장하는 중", () => api.save(d.info.id, path, version ?? null));
  if (info) {
    applyInfo(info);
    toast("저장했습니다", "success");
    if (info.path) {
      const st = get().settings;
      const recent = [{ path: info.path, name: info.name, time: Date.now() }, ...st.recent.filter((r) => r.path !== info.path)].slice(0, 30);
      import("./store").then((m) => m.saveSettings({ recent }));
    }
    return true;
  }
  return false;
}

export async function closeDoc(id: number): Promise<boolean> {
  const d = get().docs[id];
  if (!d) return true;
  if (d.info.dirty) {
    const r = await confirmBox("저장하지 않은 변경 내용", `'${d.info.name}'의 변경 내용을 저장할까요?`, [
      { label: "저장", value: "save", primary: true },
      { label: "저장 안 함", value: "discard" },
      { label: "취소", value: "cancel" },
    ]);
    if (r === "cancel") return false;
    if (r === "save" && !(await saveDoc(id))) return false;
  }
  await api.close(id).catch(() => {});
  set((s) => {
    const docs = { ...s.docs };
    delete docs[id];
    const order = s.order.filter((x) => x !== id);
    const idx = s.order.indexOf(id);
    const active = s.active === id ? (order[Math.min(idx, order.length - 1)] ?? null) : s.active;
    return { docs, order, active };
  });
  return true;
}

export async function closeAll(): Promise<boolean> {
  for (const id of [...get().order]) {
    if (!(await closeDoc(id))) return false;
  }
  return true;
}

export async function quitApp() {
  if (await closeAll()) await getCurrentWindow().destroy();
}

export async function undo() {
  const d = activeDoc();
  if (!d || !d.info.can_undo) return;
  const info = await run(null, () => api.undo(d.info.id));
  if (info) applyInfo(info);
}

export async function redo() {
  const d = activeDoc();
  if (!d || !d.info.can_redo) return;
  const info = await run(null, () => api.redo(d.info.id));
  if (info) applyInfo(info);
}

// ---------------------------------------------------------------- view

export function setZoom(z: number, fit: DocView["fit"] = "none") {
  const d = activeDoc();
  if (!d) return;
  updateDoc(d.info.id, { zoom: Math.max(10, Math.min(800, z)), fit });
}

export function zoomStep(dir: 1 | -1) {
  const d = activeDoc();
  if (!d) return;
  const steps = [10, 25, 33, 50, 67, 75, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500, 600, 800];
  const z = d.zoom;
  const next = dir > 0 ? steps.find((s) => s > z + 0.5) ?? 800 : [...steps].reverse().find((s) => s < z - 0.5) ?? 10;
  setZoom(next);
}

export function fit(mode: "width" | "height" | "page") {
  const d = activeDoc();
  if (!d) return;
  const el = viewers.get(d.info.id);
  if (el) updateDoc(d.info.id, { zoom: fitZoom(d, el, mode), fit: mode });
  else updateDoc(d.info.id, { fit: mode });
}

export function gotoPage(p: number, top?: number) {
  const d = activeDoc();
  if (!d) return;
  const n = d.info.pages.length;
  const page = Math.max(0, Math.min(n - 1, p));
  requestScroll(d.info.id, page, top);
}

export function pageStep(dir: 1 | -1) {
  const d = activeDoc();
  if (!d) return;
  const rows = computeRows(d, scaleOf(d)).rows;
  const ri = rowOfPage(rows, d.page);
  const nr = rows[Math.max(0, Math.min(rows.length - 1, ri + dir))];
  if (nr) gotoPage(nr.pages[0]);
}

export async function rotateView(delta: number) {
  const d = activeDoc();
  if (!d) return;
  const info = await run(null, () => api.setViewRotation(d.info.id, d.info.view_rot + delta));
  if (info) applyInfo(info);
}

export async function toggleFullscreen(on?: boolean) {
  const w = getCurrentWindow();
  const cur = await w.isFullscreen();
  const next = on ?? !cur;
  await w.setFullscreen(next);
  set({ fullscreen: next });
}

export async function readingMode(on: boolean) {
  set({ reading: on });
  await toggleFullscreen(on);
}

// ---------------------------------------------------------------- edits

export async function edit(label: string | null, fn: () => Promise<DocInfo>): Promise<DocInfo | undefined> {
  const info = await run(label, fn);
  if (info) applyInfo(info);
  return info;
}

export function author() {
  return get().settings.author || "";
}

export async function createAnnot(page: number, model: Partial<AnnotModel>): Promise<string | undefined> {
  const d = activeDoc();
  if (!d) return;
  const full = { author: author(), ...model } as AnnotModel;
  const r = await run(null, () => api.createAnnot(d.info.id, page, full));
  if (r) {
    applyInfo(r.info);
    return r.id;
  }
}

export function annotFromTool(tool: Tool, extra: Partial<AnnotModel>): Partial<AnnotModel> {
  const o = getOpts(tool);
  return {
    color: o.color,
    opacity: o.opacity,
    width: o.width,
    fill: o.fill,
    dash: o.dash,
    style: o.style,
    start_arrow: o.startArrow,
    end_arrow: tool === "arrow" ? (o.endArrow === "None" ? "OpenArrow" : o.endArrow) : o.endArrow,
    ...extra,
  };
}

export async function deleteSelection() {
  const d = activeDoc();
  if (!d || !d.sel) return;
  const { kind, page, id } = d.sel;
  updateDoc(d.info.id, { sel: null });
  if (kind === "annot") await edit(null, () => api.deleteAnnots(d.info.id, page, [id]));
  else await edit(null, () => api.deleteObject(d.info.id, page, id));
}

export async function nudgeSelection(dx: number, dy: number) {
  const d = activeDoc();
  if (!d || !d.sel) return;
  const { kind, page, id } = d.sel;
  if (kind === "annot") await edit(null, () => api.updateAnnot(d.info.id, page, id, { dx, dy }));
  else await edit(null, () => api.updateObject(d.info.id, page, id, { dx, dy }));
}

export async function addObject(page: number, model: ObjModel) {
  const d = activeDoc();
  if (!d) return;
  const r = await run(null, () => api.addObject(d.info.id, page, model));
  if (r) {
    applyInfo(r.info);
    updateDoc(d.info.id, { sel: { kind: "obj", page, id: r.id } });
  }
}

export async function selectedText(): Promise<{ page: number; text: string; rects: Rect[] } | null> {
  const d = activeDoc();
  if (!d || !d.textSel) return null;
  const { page, start, end } = d.textSel;
  const t = peekText(d.info.id, page, d.info.pages[page].rev) ?? (await getText(d.info.id, page, d.info.pages[page].rev));
  const { lineRects } = await import("./pageData");
  return { page, text: textRange(t, start, end), rects: lineRects(t, start, end) };
}

export async function copySelection() {
  const s = await selectedText();
  if (s && s.text) {
    const { copyText } = await import("./store");
    await copyText(s.text);
    toast("복사했습니다", "success");
  }
}

export async function markupSelection(kind: "highlight" | "underline" | "strikeout" | "squiggly") {
  const s = await selectedText();
  const d = activeDoc();
  if (!s || !d || !s.rects.length) return;
  await createAnnot(s.page, annotFromTool(kind, { kind, rects: s.rects, contents: "" }));
  updateDoc(d.info.id, { textSel: null });
}

export function askClaude(mode: "summarize" | "translate", text?: string) {
  set({ right: "ai", aiPrefill: { mode, text, ts: Date.now() } });
}

export async function openExternalFile(path: string) {
  try {
    await openExternal(path);
  } catch (e) {
    toast(`파일을 열 수 없음: ${errMsg(e)}`, "error");
  }
}

export async function openLink(url: string) {
  const r = await confirmBox("외부 링크 열기", `다음 주소를 브라우저에서 열까요?\n${url}`, [
    { label: "열기", value: "ok", primary: true },
    { label: "취소", value: "cancel" },
  ]);
  if (r === "ok") openUrl(url).catch((e) => toast(errMsg(e), "error"));
}

export async function reveal(path: string) {
  revealItemInDir(path).catch(() => {});
}

export function selectedPagesOrCurrent(d: DocView): number[] {
  return d.selPages.length ? [...d.selPages].sort((a, b) => a - b) : [d.page];
}

export async function rotateSelected(delta: number) {
  const d = activeDoc();
  if (!d) return;
  await edit("페이지 회전", () => api.rotatePages(d.info.id, selectedPagesOrCurrent(d), delta));
}

export async function deleteSelectedPages() {
  const d = activeDoc();
  if (!d) return;
  const pages = selectedPagesOrCurrent(d);
  if (pages.length >= d.info.pages.length) {
    toast("모든 페이지를 삭제할 수는 없습니다", "error");
    return;
  }
  const r = await confirmBox("페이지 삭제", `선택한 ${pages.length}개 페이지를 삭제할까요?`, [
    { label: "삭제", value: "ok", primary: true },
    { label: "취소", value: "cancel" },
  ]);
  if (r !== "ok") return;
  const info = await edit("페이지 삭제", () => api.deletePages(d.info.id, pages));
  if (info) updateDoc(d.info.id, { selPages: [] });
}

export async function printDoc() {
  const d = activeDoc();
  if (!d) return;
  openDialog("print");
}

export interface PrintChoice { pages: number[]; fit: "fit" | "shrink" | "actual"; autoRotate: boolean; annots: boolean }

/** Windows print dialog + direct (vector) printing. Falls back to the browser preview elsewhere. */
export async function printPages(docId: number, c: PrintChoice) {
  try {
    const printer = await api.printNative(docId, { pages: c.pages, fit: c.fit, auto_rotate: c.autoRotate, annots: c.annots }, ([k, n]) => {
      useApp.setState({ busy: k < n ? `인쇄 중 (${k + 1}/${n}쪽)` : null });
    });
    useApp.setState({ busy: null });
    if (printer) toast(`${c.pages.length}쪽을 '${printer}'(으)로 보냈습니다`, "success");
  } catch (e) {
    useApp.setState({ busy: null });
    const m = errMsg(e);
    if (m === "UNSUPPORTED") return printViaPreview(docId, c.pages, c.annots);
    toast(`인쇄하지 못했습니다: ${m}`, "error", { label: "미리보기 방식으로 인쇄", run: () => printViaPreview(docId, c.pages, c.annots) });
  }
}

/** Old path: page images + the browser print preview (slow for long documents). */
export async function printViaPreview(docId: number, pages: number[], annots = true, dpi = 150) {
  if (pages.length > 300) { toast("이 방식은 한 번에 300쪽까지 인쇄할 수 있습니다. 범위를 나눠 주세요.", "error"); return; }
  const files = await run(`인쇄용 페이지를 준비하는 중 (${pages.length}쪽)`, () => api.printPrepare(docId, pages, dpi, annots));
  if (!files) return;
  const root = document.getElementById("print-root")!;
  root.innerHTML = "";
  await Promise.all(files.map((f) => new Promise<void>((res) => {
    const img = new Image();
    img.onload = () => res();
    img.onerror = () => res();
    img.src = convertFileSrc(f);
    root.appendChild(img);
  })));
  setTimeout(() => { window.print(); setTimeout(() => (root.innerHTML = ""), 1000); }, 100);
}

export function startStampPlacement() {
  setTool("stamp");
}

export { openDialog, openPath, toast };
