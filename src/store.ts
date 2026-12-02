import { create } from "zustand";
import { api, errMsg, type DocInfo, type SearchHit, type StampModel, type TextStyle, type MeasureModel, type FontFamily, type Rect } from "./api";

export type Tool =
  | "select" | "hand" | "highlight" | "area" | "underline" | "strikeout" | "squiggly" | "caret"
  | "ink" | "eraser" | "typewriter" | "textbox" | "callout" | "square" | "circle" | "line" | "arrow"
  | "polygon" | "polyline" | "note" | "distance" | "perimeter" | "area_measure" | "stamp" | "file"
  | "add-text" | "add-image" | "add-link" | "crop" | "zoom-area" | "screenshot" | "edit-text" | "form-text" | "form-check";

export type ViewMode = "single" | "continuous" | "two" | "two-continuous";

export interface StampChoice { name: string; model: StampModel; w: number; h: number }

export interface ToolOpts {
  color: string;
  opacity: number;
  width: number;
  fill: string | null;
  dash: boolean;
  style: TextStyle;
  startArrow: string;
  endArrow: string;
  eraserSize: number;
  stamp: StampChoice | null;
  imagePath: string | null;
}

export interface Sel { kind: "annot" | "obj"; page: number; id: string }
export interface TextSel { page: number; start: number; end: number }

export interface SearchState {
  query: string;
  caseSensitive: boolean;
  wholeWord: boolean;
  hits: SearchHit[];
  index: number;
  running: boolean;
  done: boolean;
}

export interface DocView {
  info: DocInfo;
  zoom: number; // percent (100 = actual size)
  fit: "none" | "width" | "height" | "page";
  mode: ViewMode;
  cover: boolean;
  page: number;
  selPages: number[];
  sel: Sel | null;
  textSel: TextSel | null;
  search: SearchState;
  scrollReq: { page: number; top?: number; ts: number } | null;
  overlayVer: number;
}

export interface CustomStamp extends StampChoice { id: string; category: string }
export interface Signature extends StampChoice { id: string }

export interface Settings {
  author: string;
  company: string;
  dept: string;
  position: string;
  recent: { path: string; name: string; time: number }[];
  print?: { fit: "fit" | "shrink" | "actual"; autoRotate: boolean; annots: boolean };
  ai: { provider: AiProvider; targetLang: string; summaryStyle: string; translateStyle: string; withPdf: boolean };
  templates: Record<string, { name: string; params: Record<string, unknown> }[]>;
  stamps: CustomStamp[];
  signatures: Signature[];
  measure: MeasureModel;
  ui: { leftWidth: number; rightWidth: number; bg: string; zoom: number; mode: ViewMode; thumbSize: number };
  /** colour theme id (theme.ts) */
  theme: string;
  /** light / dark / follow Windows */
  mode: "light" | "dark" | "system";
}

export type AiProvider = "chatgpt" | "claude" | "gemini";
export const AI_PROVIDERS: { id: AiProvider; name: string }[] = [
  { id: "chatgpt", name: "ChatGPT" },
  { id: "claude", name: "Claude" },
  { id: "gemini", name: "Gemini" },
];

export const defaultStyle: TextStyle = { family: "Malgun Gothic", size: 12, bold: false, italic: false, color: "#000000", align: "left", line_height: 1.25, underline: false };

const defaultSettings: Settings = {
  author: "",
  company: "",
  dept: "",
  position: "",
  recent: [],
  ai: { provider: "claude", targetLang: "한국어", summaryStyle: "bullets", translateStyle: "academic", withPdf: false },
  templates: {},
  stamps: [],
  signatures: [],
  measure: { from_value: 1, from_unit: "mm", to_value: 1, to_unit: "mm", precision: 2, label: "", value: "" },
  ui: { leftWidth: 240, rightWidth: 320, bg: "#ECE8F4", zoom: 100, mode: "continuous", thumbSize: 150 },
  theme: "lavender",
  mode: "light",
};

export const toolDefaults: Partial<Record<Tool, Partial<ToolOpts>>> = {
  highlight: { color: "#FFEB3B", opacity: 0.6 },
  area: { color: "#FFEB3B", opacity: 0.5 },
  underline: { color: "#E53935", opacity: 1 },
  strikeout: { color: "#E53935", opacity: 1 },
  squiggly: { color: "#1E88E5", opacity: 1 },
  caret: { color: "#2E7D32", opacity: 1 },
  ink: { color: "#7B1FA2", opacity: 1, width: 2 },
  typewriter: { color: "#000000", opacity: 1 },
  textbox: { color: "#5E35B1", opacity: 1, width: 1, fill: "#FFFFFF" },
  callout: { color: "#D81B60", opacity: 1, width: 1, fill: "#FFFFFF" },
  square: { color: "#E53935", opacity: 1, width: 2, fill: null },
  circle: { color: "#E53935", opacity: 1, width: 2, fill: null },
  line: { color: "#E53935", opacity: 1, width: 2 },
  arrow: { color: "#E53935", opacity: 1, width: 2 },
  polygon: { color: "#E53935", opacity: 1, width: 2, fill: null },
  polyline: { color: "#E53935", opacity: 1, width: 2 },
  note: { color: "#FFC107", opacity: 1 },
  distance: { color: "#E65100", opacity: 1, width: 1 },
  perimeter: { color: "#E65100", opacity: 1, width: 1 },
  area_measure: { color: "#00897B", opacity: 1, width: 1 },
  file: { color: "#5E35B1", opacity: 1 },
  "add-link": { color: "#1E88E5", width: 1 },
};

const baseOpts: ToolOpts = {
  color: "#E53935",
  opacity: 1,
  width: 2,
  fill: null,
  dash: false,
  style: defaultStyle,
  startArrow: "None",
  endArrow: "None",
  eraserSize: 10,
  stamp: null,
  imagePath: null,
};

export interface Toast { id: number; kind: "info" | "success" | "error"; text: string; action?: { label: string; run: () => void } }

export interface DialogReq { type: string; props?: Record<string, unknown> }

interface ConfirmReq { title: string; message: string; buttons: { label: string; value: string; primary?: boolean }[]; resolve: (v: string) => void }

export interface State {
  docs: Record<number, DocView>;
  order: number[];
  active: number | null;
  ribbonTab: string;
  backstage: boolean;
  tool: Tool;
  opts: Record<string, ToolOpts>;
  left: "thumbs" | "bookmarks" | "comments" | "attachments" | "search" | "compare" | null;
  right: "props" | "ai" | null;
  showAnnots: boolean;
  grid: boolean;
  rulers: boolean;
  guides: { v: number[]; h: number[] };
  reading: boolean;
  fullscreen: boolean;
  tile: "none" | "vertical" | "horizontal";
  organizer: boolean;
  settings: Settings;
  settingsLoaded: boolean;
  fonts: FontFamily[];
  busy: string | null;
  toasts: Toast[];
  dialog: DialogReq | null;
  confirmReq: ConfirmReq | null;
  aiPrefill: { mode: "summarize" | "translate"; text?: string; ts: number } | null;
  /** the embedded AI chat view is on screen (toasts move out of its way) */
  aiView: boolean;
  pendingImage: { path: string; w: number; h: number } | null;
  /** highlight fillable form fields */
  showFields: boolean;
  /** result of the last PDF comparison (left panel) */
  compare: { left: number; right: number; items: import("./api").DiffItem[]; stats: import("./api").CompareStats } | null;
}

let toastId = 1;

export const useApp = create<State>(() => ({
  docs: {},
  order: [],
  active: null,
  ribbonTab: "home",
  backstage: false,
  tool: "select",
  opts: {},
  left: "thumbs",
  right: null,
  showAnnots: true,
  grid: false,
  rulers: false,
  guides: { v: [], h: [] },
  reading: false,
  fullscreen: false,
  tile: "none",
  organizer: false,
  settings: defaultSettings,
  settingsLoaded: false,
  fonts: [],
  busy: null,
  toasts: [],
  dialog: null,
  confirmReq: null,
  aiPrefill: null,
  aiView: false,
  pendingImage: null,
  showFields: true,
  compare: null,
}));

const set = useApp.setState;
const get = useApp.getState;

export function toast(text: string, kind: Toast["kind"] = "info", action?: Toast["action"]) {
  const id = toastId++;
  set((s) => ({ toasts: [...s.toasts, { id, kind, text, action }] }));
  setTimeout(() => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })), kind === "error" ? 7000 : 3500);
}

export function confirmBox(title: string, message: string, buttons: ConfirmReq["buttons"]): Promise<string> {
  return new Promise((resolve) => set({ confirmReq: { title, message, buttons, resolve } }));
}

export function openDialog(type: string, props?: Record<string, unknown>) {
  set({ dialog: { type, props } });
}
export function closeDialog() {
  set({ dialog: null });
}

export function activeDoc(): DocView | null {
  const s = get();
  return s.active != null ? s.docs[s.active] ?? null : null;
}

export function getOpts(tool: Tool | string): ToolOpts {
  const s = get();
  return s.opts[tool] ?? { ...baseOpts, ...(toolDefaults[tool as Tool] ?? {}), style: { ...defaultStyle, family: s.fonts.some((f) => f.name === "Malgun Gothic") || s.fonts.length === 0 ? "Malgun Gothic" : s.fonts[0].name } };
}

export function setOpts(tool: Tool | string, patch: Partial<ToolOpts>) {
  const cur = getOpts(tool);
  set((s) => ({ opts: { ...s.opts, [tool]: { ...cur, ...patch } } }));
}

export function setTool(tool: Tool) {
  set((s) => {
    const id = s.active;
    const docs = id != null && s.docs[id] ? { ...s.docs, [id]: { ...s.docs[id], sel: null } } : s.docs;
    return { tool, docs };
  });
}

export function updateDoc(id: number, patch: Partial<DocView> | ((d: DocView) => Partial<DocView>)) {
  set((s) => {
    const d = s.docs[id];
    if (!d) return {};
    const p = typeof patch === "function" ? patch(d) : patch;
    return { docs: { ...s.docs, [id]: { ...d, ...p } } };
  });
}

export function applyInfo(info: DocInfo) {
  set((s) => {
    const d = s.docs[info.id];
    if (!d) return {};
    const page = Math.min(d.page, info.pages.length - 1);
    const selPages = d.selPages.filter((p) => p < info.pages.length);
    const pagesChanged = d.info.pages.length !== info.pages.length;
    return {
      docs: {
        ...s.docs,
        [info.id]: { ...d, info, page, selPages, overlayVer: d.overlayVer + 1, textSel: pagesChanged ? null : d.textSel, sel: pagesChanged ? null : d.sel },
      },
    };
  });
}

function newView(info: DocInfo): DocView {
  const ui = get().settings.ui;
  return {
    info,
    zoom: ui.zoom || 100,
    fit: "width",
    mode: ui.mode || "continuous",
    cover: false,
    page: 0,
    selPages: [],
    sel: null,
    textSel: null,
    search: { query: "", caseSensitive: false, wholeWord: false, hits: [], index: -1, running: false, done: false },
    scrollReq: null,
    overlayVer: 0,
  };
}

export function addDoc(info: DocInfo) {
  set((s) => {
    if (s.docs[info.id]) return { active: info.id, backstage: false };
    return { docs: { ...s.docs, [info.id]: newView(info) }, order: [...s.order, info.id], active: info.id, backstage: false };
  });
  if (info.path) addRecent(info.path, info.name);
}

export function addRecent(path: string, name: string) {
  const st = get().settings;
  const recent = [{ path, name, time: Date.now() }, ...st.recent.filter((r) => r.path !== path)].slice(0, 30);
  saveSettings({ recent });
}

let saveTimer: number | undefined;
export function saveSettings(patch: Partial<Settings>) {
  set((s) => ({ settings: { ...s.settings, ...patch } }));
  window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    api.setSettings(get().settings).catch(() => {});
  }, 400);
}

export async function loadSettings() {
  try {
    const raw = (await api.getSettings()) as Partial<Settings>;
    const merged: Settings = {
      ...defaultSettings,
      ...raw,
      ai: { ...defaultSettings.ai, ...(raw.ai ?? {}) },
      measure: { ...defaultSettings.measure, ...(raw.measure ?? {}) },
      ui: { ...defaultSettings.ui, ...(raw.ui ?? {}) },
      templates: raw.templates ?? {},
      stamps: raw.stamps ?? [],
      signatures: raw.signatures ?? [],
      recent: raw.recent ?? [],
    };
    set({ settings: merged, settingsLoaded: true });
  } catch {
    set({ settingsLoaded: true });
  }
}

/** Run an async action with a busy indicator and error toast. */
export async function run<T>(label: string | null, fn: () => Promise<T>): Promise<T | undefined> {
  if (label) set({ busy: label });
  try {
    return await fn();
  } catch (e) {
    toast(errMsg(e), "error");
    return undefined;
  } finally {
    if (label) set({ busy: null });
  }
}

export async function openPath(path: string, password?: string): Promise<void> {
  set({ busy: "문서를 여는 중" });
  try {
    const info = await api.open(path, password);
    addDoc(info);
    if (info.was_encrypted) toast("암호가 걸린 문서입니다. 저장하면 암호가 제거된 상태로 저장됩니다.", "info");
  } catch (e) {
    const m = errMsg(e);
    if (m === "NEED_PASSWORD" || m === "WRONG_PASSWORD") {
      openDialog("password", { path, wrong: m === "WRONG_PASSWORD" });
    } else {
      toast(`문서를 열 수 없음: ${m}`, "error");
    }
  } finally {
    set({ busy: null });
  }
}

export function requestScroll(id: number, page: number, top?: number) {
  updateDoc(id, { page, scrollReq: { page, top, ts: Date.now() } });
}

export function rectUnion(rects: Rect[]): Rect {
  return rects.reduce<Rect>((a, r) => [Math.min(a[0], r[0]), Math.min(a[1], r[1]), Math.max(a[2], r[2]), Math.max(a[3], r[3])], [Infinity, Infinity, -Infinity, -Infinity]);
}

export const CSS_PER_PT = 96 / 72;
export function scaleOf(d: DocView) {
  return (d.zoom / 100) * CSS_PER_PT;
}

export function uid(): string {
  try {
    if (typeof crypto !== "undefined" && "randomUUID" in crypto) return crypto.randomUUID();
  } catch {
    /* fall through */
  }
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    return (c === "x" ? r : (r & 0x3) | 0x8).toString(16);
  });
}

export async function copyText(text: string) {
  try {
    await api.clipboardSetText(text);
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    document.execCommand("copy");
    ta.remove();
  }
}
