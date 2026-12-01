import React, { useEffect, useMemo, useRef, useState } from "react";
import { api, pageUrl, type AnnotInfo, type ObjInfo, type Pt, type Rect, type TextStyle, type PageText, type TextLine, type FieldInfo } from "../api";
import { useApp, updateDoc, getOpts, setTool, toast, openDialog, run, type Tool } from "../store";
import { getAnnots, getLinks, getObjects, getText, usePageData, charAt, caretIndex, lineRects, overText, charRect } from "../pageData";
import {
  createAnnot, annotFromTool, edit, addObject, gotoPage, openLink, pickFiles, copySelection, markupSelection, askClaude, deleteSelection, selectedText,
  openExternalFile, setZoom,
} from "../actions";
import { showMenu } from "./ContextMenu";
import { viewers, fitZoom } from "./Viewer";

type Gesture =
  | { type: "text"; anchor: number; markup: string | null; moved: boolean }
  | { type: "rect"; tool: Tool; start: Pt; cur: Pt }
  | { type: "line"; start: Pt; cur: Pt }
  | { type: "ink"; points: Pt[] }
  | { type: "eraser"; points: Pt[] }
  | { type: "move"; kind: "annot" | "obj"; id: string; start: Pt; cur: Pt; rect: Rect }
  | { type: "resize"; kind: "annot" | "obj"; id: string; handle: string; rect: Rect; cur: Rect; keepAspect: boolean }
  | { type: "point"; id: string; index: number; points: Pt[] }
  | { type: "click"; start: Pt };

interface EditorState {
  rect: Rect;
  text: string;
  style: TextStyle;
  multiline: boolean;
  placeholder?: string;
  /** white background that hides the original text while editing it */
  opaque?: boolean;
  /** Enter commits (no line breaks) */
  singleLine?: boolean;
  onCommit: (text: string, rect: Rect) => void;
}

const RECT_TOOLS: Tool[] = ["area", "square", "circle", "add-link", "crop", "zoom-area", "screenshot", "textbox", "add-text", "add-image", "stamp", "form-text", "form-check"];
const LINE_TOOLS: Tool[] = ["line", "arrow", "distance"];
const POLY_TOOLS: Tool[] = ["polygon", "polyline", "perimeter", "area_measure"];
const CLICK_TOOLS: Tool[] = ["typewriter", "note", "caret", "file", "callout"];
const TEXT_TOOLS: Tool[] = ["add-text", "textbox", "typewriter", "callout", "edit-text"];
const MARKUP_TOOLS: Tool[] = ["highlight", "underline", "strikeout", "squiggly"];
const KEEP_TOOLS: Tool[] = ["highlight", "area", "underline", "strikeout", "squiggly", "ink", "eraser", "square", "circle", "line", "arrow", "polygon", "polyline", "distance", "perimeter", "area_measure", "screenshot", "form-text", "form-check"];
const FORM_TOOLS: Tool[] = ["form-text", "form-check"];

const norm = (a: Pt, b: Pt): Rect => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])];
const bbox = (pts: Pt[]): Rect => pts.reduce<Rect>((r, p) => [Math.min(r[0], p[0]), Math.min(r[1], p[1]), Math.max(r[2], p[0]), Math.max(r[3], p[1])], [Infinity, Infinity, -Infinity, -Infinity]);
const union = (rs: Rect[]): Rect => rs.reduce<Rect>((a, r) => [Math.min(a[0], r[0]), Math.min(a[1], r[1]), Math.max(a[2], r[2]), Math.max(a[3], r[3])], [Infinity, Infinity, -Infinity, -Infinity]);

function annotBox(a: AnnotInfo): Rect {
  const m = a.model;
  if (m.kind === "freetext") return m.rect;
  if (m.rects.length) return union(m.rects);
  if (m.points.length >= 2 && ["line", "polygon", "polyline", "distance", "perimeter", "area_measure"].includes(m.kind)) {
    const b = bbox(m.points);
    return [b[0] - 3, b[1] - 3, b[2] + 3, b[3] + 3];
  }
  return m.rect;
}

const RESIZABLE = new Set(["freetext", "square", "circle", "stamp", "link", "ink"]);
const POINTED = new Set(["line", "polygon", "polyline", "distance", "perimeter", "area_measure"]);

function measureLabel(kind: string, pts: Pt[]): string {
  const m = useApp.getState().settings.measure;
  const unitPt: Record<string, number> = { in: 72, mm: 72 / 25.4, cm: 72 / 2.54, pt: 1 };
  const k = m.to_value / Math.max(1e-6, m.from_value) / (unitPt[m.from_unit] ?? 72 / 25.4);
  const len = (a: Pt, b: Pt) => Math.hypot(a[0] - b[0], a[1] - b[1]);
  if (kind === "area_measure" && pts.length >= 3) {
    let s = 0;
    for (let i = 0; i < pts.length; i++) {
      const p = pts[i], q = pts[(i + 1) % pts.length];
      s += p[0] * q[1] - q[0] * p[1];
    }
    return `${((Math.abs(s) / 2) * k * k).toFixed(m.precision)} ${m.to_unit}²`;
  }
  let total = 0;
  for (let i = 1; i < pts.length; i++) total += len(pts[i - 1], pts[i]);
  return `${(total * k).toFixed(m.precision)} ${m.to_unit}`;
}

export default function PageView({ docId, page, left, top, scale }: { docId: number; page: number; left: number; top: number; scale: number }) {
  const d = useApp((s) => s.docs[docId]);
  const tool = useApp((s) => s.tool);
  const showAnnots = useApp((s) => s.showAnnots);
  const grid = useApp((s) => s.grid);
  const pendingImage = useApp((s) => s.pendingImage);
  const pm = d.info.pages[page];
  const rev = pm.rev;
  const w = pm.w * scale;
  const h = pm.h * scale;
  const dpr = window.devicePixelRatio || 1;
  const rscale = Math.min(8, Math.sqrt(16e6 / (pm.w * pm.h)), Math.ceil(scale * dpr * 4) / 4);
  const url = pageUrl(docId, page, rscale, rev, showAnnots);
  const [shown, setShown] = useState(url);
  const [loadedOnce, setLoadedOnce] = useState(false);
  useEffect(() => {
    if (url === shown) return;
    let alive = true;
    const img = new Image();
    img.onload = () => alive && setShown(url);
    img.onerror = () => alive && setShown(url);
    img.src = url;
    return () => {
      alive = false;
    };
  }, [url]);

  const annots = usePageData(getAnnots, docId, page, rev, showAnnots);
  const objs = usePageData(getObjects, docId, page, rev);
  const links = usePageData(getLinks, docId, page, rev);
  const text = usePageData(getText, docId, page, rev);

  const root = useRef<HTMLDivElement>(null);
  const g = useRef<Gesture | null>(null);
  const [, force] = useState(0);
  const redraw = () => force((x) => x + 1);
  const [poly, setPoly] = useState<{ points: Pt[]; cur: Pt | null } | null>(null);
  const [editor, setEditor] = useState<EditorState | null>(null);
  const [hover, setHover] = useState<{ x: number; y: number; text: string; key: string } | null>(null);
  const lastDown = useRef<{ id: string; t: number; x: number; y: number } | null>(null);
  const [lines, setLines] = useState<TextLine[] | null>(null);
  useEffect(() => {
    if (tool !== "edit-text") return setLines(null);
    let alive = true;
    api.textLines(docId, page).then((l) => alive && setLines(l)).catch(() => alive && setLines([]));
    return () => { alive = false; };
  }, [tool, docId, page, rev]);
  // a deleted / changed annotation never fires mouseleave: drop its tooltip with the old data
  useEffect(() => setHover(null), [annots, links, tool]);
  const [cursor, setCursor] = useState<string | undefined>(undefined);
  const showFields = useApp((s) => s.showFields);
  const [fields, setFields] = useState<FieldInfo[]>([]);
  const [choice, setChoice] = useState<FieldInfo | null>(null);
  useEffect(() => {
    let alive = true;
    api.pageFields(docId, page).then((f) => alive && setFields(f)).catch(() => alive && setFields([]));
    return () => { alive = false; };
  }, [docId, page, rev]);

  // reset unfinished polygon when the tool changes
  useEffect(() => {
    setPoly(null);
    g.current = null;
  }, [tool]);

  const toPt = (e: { clientX: number; clientY: number }): Pt => {
    const r = root.current!.getBoundingClientRect();
    return [(e.clientX - r.left) / scale, (e.clientY - r.top) / scale];
  };

  const sel = d.sel && d.sel.page === page ? d.sel : null;
  const textSel = d.textSel && d.textSel.page === page ? d.textSel : null;
  const selRects = useMemo(() => (textSel && text ? lineRects(text, Math.min(textSel.start, textSel.end), Math.max(textSel.start, textSel.end)) : []), [textSel, text]);
  const hits = d.search.hits;

  // ---------------------------------------------------------------- pointer handling
  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || editor) return;
    if (tool === "hand") return;
    const p = toPt(e);
    if (d.page !== page) updateDoc(docId, { page });
    const capture = () => root.current?.setPointerCapture(e.pointerId);
    if (tool === "select") {
      if (text && charAt(text, p[0], p[1], true) >= 0) {
        const anchor = caretIndex(text, p[0], p[1]);
        g.current = { type: "text", anchor, markup: null, moved: false };
        updateDoc(docId, { sel: null, textSel: { page, start: anchor, end: anchor } });
        capture();
      } else {
        g.current = { type: "click", start: p };
        updateDoc(docId, { sel: null, textSel: null });
      }
      return;
    }
    if (TEXT_TOOLS.includes(tool)) {
      const edit = textTargetAt(p);
      if (edit) {
        e.preventDefault();
        edit();
        return;
      }
    }
    if (MARKUP_TOOLS.includes(tool)) {
      if (text && charAt(text, p[0], p[1]) >= 0) {
        const anchor = caretIndex(text, p[0], p[1]);
        g.current = { type: "text", anchor, markup: tool, moved: false };
        updateDoc(docId, { textSel: { page, start: anchor, end: anchor } });
        capture();
      } else if (tool === "highlight") {
        g.current = { type: "rect", tool: "area", start: p, cur: p };
        capture();
      }
      return;
    }
    if (RECT_TOOLS.includes(tool)) {
      g.current = { type: "rect", tool, start: p, cur: p };
      capture();
      redraw();
      return;
    }
    if (LINE_TOOLS.includes(tool)) {
      g.current = { type: "line", start: p, cur: p };
      capture();
      return;
    }
    if (tool === "ink") {
      g.current = { type: "ink", points: [p] };
      capture();
      return;
    }
    if (tool === "eraser") {
      g.current = { type: "eraser", points: [p] };
      capture();
      redraw();
      return;
    }
    if (POLY_TOOLS.includes(tool)) {
      setPoly((pl) => (pl ? { points: [...pl.points, p], cur: p } : { points: [p], cur: p }));
      return;
    }
    if (CLICK_TOOLS.includes(tool)) {
      g.current = { type: "click", start: p };
    }
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const p = toPt(e);
    const cur = g.current;
    if (!cur) {
      if (poly) setPoly({ ...poly, cur: p });
      if (tool === "select") {
        const over = overText(text ?? undefined, p[0], p[1]);
        const l = linkAt(p);
        const c = l ? "pointer" : over ? "text" : undefined;
        if (c !== cursor) setCursor(c);
        const key = l ? `link-${l.rect.join(",")}` : "";
        if (l && hover?.key !== key) setHover({ x: l.rect[0] * scale, y: l.rect[3] * scale + 6, text: l.uri ? l.uri : `${(l.page ?? 0) + 1}쪽으로 이동`, key });
        else if (!l && hover?.key.startsWith("link-")) setHover(null);
      }
      if (tool === "eraser") {
        g.current = null;
        setEraserPos(p);
      }
      return;
    }
    switch (cur.type) {
      case "text": {
        if (!text) return;
        const i = caretIndex(text, p[0], p[1]);
        if (i >= 0) {
          cur.moved = true;
          updateDoc(docId, { textSel: { page, start: cur.anchor, end: i } });
        }
        break;
      }
      case "rect":
        cur.cur = p;
        if (e.shiftKey && (cur.tool === "square" || cur.tool === "circle")) {
          const s = Math.max(Math.abs(p[0] - cur.start[0]), Math.abs(p[1] - cur.start[1]));
          cur.cur = [cur.start[0] + Math.sign(p[0] - cur.start[0]) * s, cur.start[1] + Math.sign(p[1] - cur.start[1]) * s];
        }
        redraw();
        break;
      case "line":
        cur.cur = p;
        if (e.shiftKey) {
          const dx = p[0] - cur.start[0], dy = p[1] - cur.start[1];
          const ang = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
          const len = Math.hypot(dx, dy);
          cur.cur = [cur.start[0] + Math.cos(ang) * len, cur.start[1] + Math.sin(ang) * len];
        }
        redraw();
        break;
      case "ink":
      case "eraser": {
        const last = cur.points[cur.points.length - 1];
        if (Math.hypot(p[0] - last[0], p[1] - last[1]) > 0.8 / scale + 0.4) {
          cur.points.push(p);
          redraw();
        }
        if (cur.type === "eraser") setEraserPos(p);
        break;
      }
      case "move":
        cur.cur = p;
        redraw();
        break;
      case "resize": {
        const r = [...cur.rect] as Rect;
        const hd = cur.handle;
        if (hd.includes("w")) r[0] = Math.min(p[0], r[2] - 4);
        if (hd.includes("e")) r[2] = Math.max(p[0], r[0] + 4);
        if (hd.includes("n")) r[1] = Math.min(p[1], r[3] - 4);
        if (hd.includes("s")) r[3] = Math.max(p[1], r[1] + 4);
        if (cur.keepAspect && hd.length === 2) {
          const ar = (cur.rect[2] - cur.rect[0]) / (cur.rect[3] - cur.rect[1]);
          const nw = r[2] - r[0];
          const nh = nw / ar;
          if (hd.includes("n")) r[1] = r[3] - nh;
          else r[3] = r[1] + nh;
        }
        cur.cur = r;
        redraw();
        break;
      }
      case "point":
        cur.points[cur.index] = p;
        redraw();
        break;
    }
  };

  const [eraserPos, setEraserPos] = useState<Pt | null>(null);

  const onPointerUp = async (e: React.PointerEvent) => {
    const cur = g.current;
    g.current = null;
    const p = toPt(e);
    if (!cur) return;
    try {
      root.current?.releasePointerCapture(e.pointerId);
    } catch {
      /* ignore */
    }
    switch (cur.type) {
      case "click": {
        const moved = Math.hypot(p[0] - cur.start[0], p[1] - cur.start[1]) > 3 / scale;
        if (tool === "select" && !moved) {
          const l = links?.find((x) => p[0] >= x.rect[0] && p[0] <= x.rect[2] && p[1] >= x.rect[1] && p[1] <= x.rect[3]);
          if (l) {
            if (l.page != null) gotoPage(l.page, l.top ?? undefined);
            else if (l.uri) openLink(l.uri);
          }
          return;
        }
        if (!moved) await clickTool(p);
        break;
      }
      case "text": {
        const ts = useApp.getState().docs[docId]?.textSel;
        if (!cur.moved || !ts || ts.start === ts.end) {
          updateDoc(docId, { textSel: null });
          if (tool === "select") {
            const l = links?.find((x) => p[0] >= x.rect[0] && p[0] <= x.rect[2] && p[1] >= x.rect[1] && p[1] <= x.rect[3]);
            if (l) {
              if (l.page != null) gotoPage(l.page, l.top ?? undefined);
              else if (l.uri) openLink(l.uri);
            }
          }
          return;
        }
        if (cur.markup) await markupSelection(cur.markup as "highlight");
        break;
      }
      case "rect":
        await finishRect(cur.tool, norm(cur.start, cur.cur));
        break;
      case "line": {
        if (Math.hypot(cur.cur[0] - cur.start[0], cur.cur[1] - cur.start[1]) < 3) break;
        const kind = tool === "distance" ? "distance" : "line";
        await createAnnot(page, annotFromTool(tool, { kind, points: [cur.start, cur.cur], measure: kind === "distance" ? { ...useApp.getState().settings.measure } : null }));
        break;
      }
      case "ink":
        if (cur.points.length >= 2) await createAnnot(page, annotFromTool("ink", { kind: "ink", paths: [cur.points] }));
        break;
      case "eraser":
        await edit(null, () => api.eraseInk(docId, page, cur.points, getOpts("eraser").eraserSize / 2));
        break;
      case "move": {
        const dx = cur.cur[0] - cur.start[0];
        const dy = cur.cur[1] - cur.start[1];
        if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) break;
        if (cur.kind === "annot") await edit(null, () => api.updateAnnot(docId, page, cur.id, { dx, dy }));
        else await edit(null, () => api.updateObject(docId, page, cur.id, { dx, dy }));
        break;
      }
      case "resize":
        if (cur.kind === "annot") await edit(null, () => api.updateAnnot(docId, page, cur.id, { rect: cur.cur }));
        else await edit(null, () => api.updateObject(docId, page, cur.id, { rect: cur.cur }));
        break;
      case "point": {
        const a = annots?.find((x) => x.id === cur.id);
        const pts = a?.model.kind === "freetext" ? cur.points.slice(0, 2) : cur.points;
        await edit(null, () => api.updateAnnot(docId, page, cur.id, { points: pts }));
        break;
      }
    }
    redraw();
  };

  const finishPoly = async () => {
    if (!poly) return;
    const pts = poly.points.filter((q, i, arr) => i === 0 || Math.hypot(q[0] - arr[i - 1][0], q[1] - arr[i - 1][1]) > 1);
    setPoly(null);
    const min = tool === "polygon" || tool === "area_measure" ? 3 : 2;
    if (pts.length < min) return;
    const kind = tool;
    await createAnnot(page, annotFromTool(tool, { kind, points: pts, measure: kind === "perimeter" || kind === "area_measure" ? { ...useApp.getState().settings.measure } : null }));
  };

  const doneTool = () => {
    if (!KEEP_TOOLS.includes(tool)) setTool("select");
  };

  async function finishRect(t: Tool, r: Rect) {
    const tiny = r[2] - r[0] < 4 && r[3] - r[1] < 4;
    switch (t) {
      case "area":
        if (!tiny) await createAnnot(page, annotFromTool("area", { kind: "area", rect: r, rects: [r] }));
        break;
      case "square":
      case "circle":
        if (!tiny) await createAnnot(page, annotFromTool(t, { kind: t, rect: r }));
        break;
      case "add-link":
        if (!tiny) openDialog("link", { page, rect: r });
        doneTool();
        break;
      case "form-text":
      case "form-check": {
        const check = t === "form-check";
        let rr: Rect;
        if (tiny) rr = check ? [r[0], r[1], r[0] + 14, r[1] + 14] : [r[0], r[1], r[0] + 160, r[1] + 22];
        else if (check) { const sd = Math.max(8, Math.min(r[2] - r[0], r[3] - r[1])); rr = [r[0], r[1], r[0] + sd, r[1] + sd]; }
        else rr = r;
        await edit(null, async () => (await api.addField(docId, page, { kind: check ? "checkbox" : "text", rect: rr, name: "", multiline: !check && rr[3] - rr[1] > 40, font_size: 0 })).info);
        break;
      }
      case "crop":
        if (!tiny) openDialog("crop", { rect: r, page });
        doneTool();
        break;
      case "zoom-area": {
        if (tiny) break;
        const el = viewers.get(docId);
        if (!el) break;
        const zw = (el.clientWidth - 60) / ((r[2] - r[0]) * (96 / 72));
        const zh = (el.clientHeight - 60) / ((r[3] - r[1]) * (96 / 72));
        setZoom(Math.min(zw, zh) * 100);
        setTimeout(() => gotoPage(page, r[1]), 30);
        setTool("select");
        break;
      }
      case "screenshot":
        if (tiny) break;
        await run(null, () => api.copyRegion(docId, page, r, 200));
        toast("선택 영역을 클립보드에 복사했습니다", "success", {
          label: "파일로 저장",
          run: async () => {
            const { pickSave } = await import("../actions");
            const path = await pickSave("캡처.png", [{ name: "PNG 이미지", extensions: ["png"] }, { name: "JPG 이미지", extensions: ["jpg"] }]);
            if (path) await run(null, () => api.saveRegion(docId, page, r, 300, path));
          },
        });
        break;
      case "textbox": {
        const rr: Rect = tiny ? [r[0], r[1], r[0] + 180, r[1] + 48] : r;
        const o = getOpts("textbox");
        setEditor({
          rect: rr, text: "", style: o.style, multiline: true, placeholder: "텍스트 입력",
          onCommit: async (txt, er) => {
            if (txt.trim()) await createAnnot(page, annotFromTool("textbox", { kind: "freetext", variant: "textbox", rect: er, text: txt }));
          },
        });
        doneTool();
        break;
      }
      case "add-text": {
        const o = getOpts("add-text");
        const rr: Rect = tiny ? [r[0], r[1], r[0] + 220, r[1] + o.style.size * 1.6 + 6] : r;
        setEditor({
          rect: rr, text: "", style: o.style, multiline: true, placeholder: "추가할 텍스트 입력",
          onCommit: async (txt, er) => {
            if (txt.trim()) await addObject(page, { kind: "text", rect: tiny ? [er[0], er[1], er[0], er[1]] : er, text: txt, style: o.style, opacity: 1, border_width: 1 });
          },
        });
        doneTool();
        break;
      }
      case "add-image": {
        const img = useApp.getState().pendingImage;
        if (!img) {
          toast("먼저 [이미지 추가]에서 이미지를 선택하세요", "info");
          break;
        }
        const ar = img.w / img.h;
        let rr: Rect;
        if (tiny) {
          const ww = Math.min(240, pm.w * 0.5);
          rr = [r[0], r[1], r[0] + ww, r[1] + ww / ar];
        } else {
          const ww = r[2] - r[0];
          rr = [r[0], r[1], r[2], r[1] + ww / ar];
        }
        await addObject(page, { kind: "image", rect: rr, text: "", style: getOpts("add-text").style, opacity: 1, image: img.path, border_width: 1 });
        useApp.setState({ pendingImage: null });
        setTool("select");
        break;
      }
      case "stamp": {
        const st = getOpts("stamp").stamp;
        if (!st) {
          toast("먼저 [스탬프] 또는 [서명] 메뉴에서 항목을 선택하세요", "info");
          break;
        }
        const rr: Rect = tiny ? [r[0] - st.w / 2, r[1] - st.h / 2, r[0] + st.w / 2, r[1] + st.h / 2] : r;
        const model = { ...st.model };
        if (model.kind === "dynamic") {
          const s = useApp.getState().settings;
          const now = new Date();
          const pad = (n: number) => String(n).padStart(2, "0");
          const stamp = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}`;
          model.sub = (model.sub || "{name} · {date}").replace("{name}", s.author || "사용자").replace("{date}", stamp).replace("{company}", s.company).replace("{dept}", s.dept);
        }
        await createAnnot(page, { kind: "stamp", rect: rr, stamp: model, color: model.color, opacity: getOpts("stamp").opacity, contents: st.name });
        doneTool();
        break;
      }
    }
  }

  async function clickTool(p: Pt) {
    switch (tool) {
      case "typewriter": {
        const o = getOpts("typewriter");
        setEditor({
          rect: [p[0], p[1] - o.style.size * 0.8, p[0] + 220, p[1] + o.style.size * 0.9], text: "", style: o.style, multiline: true, placeholder: "입력",
          onCommit: async (txt, er) => {
            if (txt.trim()) await createAnnot(page, annotFromTool("typewriter", { kind: "freetext", variant: "typewriter", rect: er, text: txt, width: 0, fill: null }));
          },
        });
        doneTool();
        break;
      }
      case "note": {
        setEditor({
          rect: [p[0], p[1], p[0] + 200, p[1] + 90], text: "", style: { ...getOpts("note").style, size: 11, color: "#333333" }, multiline: true, placeholder: "노트 내용",
          onCommit: async (txt) => {
            await createAnnot(page, annotFromTool("note", { kind: "note", points: [p], contents: txt }));
          },
        });
        doneTool();
        break;
      }
      case "caret": {
        let rect: Rect = [p[0] - 3, p[1] - 5, p[0] + 3, p[1] + 5];
        if (text) {
          const i = charAt(text, p[0], p[1]);
          if (i >= 0) {
            const r = charRect(text, i);
            const hh = r[3] - r[1];
            rect = [r[2] - hh * 0.25, r[1] + hh * 0.45, r[2] + hh * 0.25, r[3] + hh * 0.1];
          }
        }
        setEditor({
          rect: [rect[2] + 4, rect[3], rect[2] + 204, rect[3] + 60], text: "", style: { ...getOpts("note").style, size: 11, color: "#333333" }, multiline: true, placeholder: "삽입할 내용 (메모)",
          onCommit: async (txt) => {
            await createAnnot(page, annotFromTool("caret", { kind: "caret", rect, contents: txt }));
          },
        });
        break;
      }
      case "file": {
        const files = await pickFiles([{ name: "모든 파일", extensions: ["*"] }], false);
        if (files[0]) await createAnnot(page, annotFromTool("file", { kind: "file", points: [p], file_path: files[0] }));
        doneTool();
        break;
      }
      case "callout": {
        const o = getOpts("callout");
        const bw = 170, bh = 46;
        let bx = p[0] + 30, by = p[1] - 90;
        if (bx + bw > pm.w) bx = p[0] - 30 - bw;
        if (by < 0) by = p[1] + 40;
        const box: Rect = [bx, by, bx + bw, by + bh];
        const knee: Pt = [(p[0] + (box[0] + box[2]) / 2) / 2, by > p[1] ? box[1] - 12 : box[3] + 12];
        setEditor({
          rect: box, text: "", style: o.style, multiline: true, placeholder: "말풍선 텍스트",
          onCommit: async (txt, er) => {
            if (txt.trim()) await createAnnot(page, annotFromTool("callout", { kind: "freetext", variant: "callout", rect: er, text: txt, points: [p, knee] }));
          },
        });
        doneTool();
        break;
      }
    }
  }

  // ---------------------------------------------------------------- selection interactions
  const startMove = (e: React.PointerEvent, kind: "annot" | "obj", id: string, rect: Rect) => {
    if ((tool !== "select" && tool !== "add-link") || e.button !== 0) return;
    e.stopPropagation();
    const now = performance.now();
    const ld = lastDown.current;
    if (ld && ld.id === id && now - ld.t < 450 && Math.hypot(e.clientX - ld.x, e.clientY - ld.y) < 6) {
      lastDown.current = null;
      e.preventDefault();
      g.current = null;
      if (kind === "obj") {
        const o = objs?.find((x) => x.id === id);
        if (o) editObjText(o);
      } else {
        const a = annots?.find((x) => x.id === id);
        if (a) editAnnotText(a);
      }
      return;
    }
    lastDown.current = { id, t: now, x: e.clientX, y: e.clientY };
    updateDoc(docId, { sel: { kind, page, id }, textSel: null, page });
    const p = toPt(e);
    g.current = { type: "move", kind, id, start: p, cur: p, rect };
    root.current?.setPointerCapture(e.pointerId);
  };

  const startResize = (e: React.PointerEvent, kind: "annot" | "obj", id: string, handle: string, rect: Rect, keepAspect: boolean) => {
    e.stopPropagation();
    g.current = { type: "resize", kind, id, handle, rect, cur: rect, keepAspect };
    root.current?.setPointerCapture(e.pointerId);
  };

  const startPoint = (e: React.PointerEvent, id: string, index: number, points: Pt[]) => {
    e.stopPropagation();
    g.current = { type: "point", id, index, points: points.map((q) => [...q] as Pt) };
    root.current?.setPointerCapture(e.pointerId);
  };

  const editAnnotText = (a: AnnotInfo) => {
    const m = a.model;
    if (m.kind === "link") {
      if (a.editable) openDialog("link", { page, rect: m.rect, annotId: a.id, model: m });
      return;
    }
    if (m.kind === "freetext") {
      setEditor({
        rect: m.rect, text: m.text, style: m.style ?? getOpts("textbox").style, multiline: true,
        onCommit: async (txt) => {
          await edit(null, () => api.updateAnnot(docId, page, a.id, { model: { ...m, text: txt } }));
        },
      });
    } else if (m.kind === "file") {
      const src = `annot:${a.id}`;
      run(null, () => api.attachmentTemp(docId, src, m.file_name ?? "")).then((p) => { if (p) openExternalFile(p); });
    } else {
      const r = m.kind === "note" ? m.rect : annotBox(a);
      setEditor({
        rect: [r[0], r[3] + 4, r[0] + 220, r[3] + 100], text: m.contents, style: { ...getOpts("note").style, size: 11, color: "#333333" }, multiline: true, placeholder: "메모 내용",
        onCommit: async (txt) => {
          await edit(null, () => api.updateAnnot(docId, page, a.id, { model: { ...m, contents: txt } }));
        },
      });
    }
  };

  const editObjText = (o: ObjInfo) => {
    if (o.model.kind !== "text") return;
    setEditor({
      rect: o.model.rect, text: o.model.text, style: o.model.style, multiline: true,
      onCommit: async (txt) => {
        await edit(null, () => api.updateObject(docId, page, o.id, { model: { ...o.model, text: txt } }));
      },
    });
  };

  const fillField = async (f: FieldInfo) => {
    if (f.readonly || f.kind === "button" || f.kind === "signature") return;
    if (f.kind === "checkbox" || f.kind === "radio") {
      if (f.kind === "radio" && f.checked) return;
      await edit(null, () => api.setFieldValue(docId, page, f.id, { text: "", checked: !f.checked }));
      return;
    }
    if (f.kind === "combo" || f.kind === "list") {
      setChoice(f);
      return;
    }
    const hh = f.rect[3] - f.rect[1];
    const size = f.font_size > 0 ? f.font_size : f.multiline ? 10 : Math.max(6, Math.min(12, (hh - 4) * 0.72));
    setEditor({
      rect: f.rect, text: f.value, style: { ...getOpts("add-text").style, size, color: "#000000", bold: false, italic: false, align: "left", line_height: 1.25, underline: false }, multiline: f.multiline, opaque: true, singleLine: !f.multiline,
      onCommit: async (txt) => {
        if (txt === f.value) return;
        await edit(null, () => api.setFieldValue(docId, page, f.id, { text: txt, checked: false }));
      },
    });
  };

  const fieldMenu = (e: React.MouseEvent, f: FieldInfo) => {
    e.preventDefault();
    e.stopPropagation();
    showMenu(e.clientX, e.clientY, [
      ...(!f.readonly && (f.kind === "text" || f.kind === "combo" || f.kind === "list") ? [{ label: "값 입력", onClick: () => fillField(f) }] : []),
      ...(f.kind === "text" && f.value ? [{ label: "값 지우기", onClick: () => edit(null, () => api.setFieldValue(docId, page, f.id, { text: "", checked: false })) }] : []),
      { divider: true },
      { label: `필드 삭제 (${f.name || "이름 없음"})`, onClick: () => edit("양식 필드 삭제", () => api.deleteField(docId, page, f.id)) },
    ]);
  };

  const editLine = (l: TextLine) => {
    setEditor({
      rect: [l.rect[0] - 1, l.rect[1] - 1, Math.max(l.rect[2] + 1, l.rect[0] + 80), l.rect[3] + 1], text: l.text, style: l.style, multiline: false, opaque: true, singleLine: true,
      onCommit: async (txt) => {
        if (txt === l.text) return;
        await edit("텍스트 수정", () => api.replaceText(docId, page, l.rect, txt, l.style));
      },
    });
  };

  const inR = (p: Pt, r: Rect) => p[0] >= Math.min(r[0], r[2]) && p[0] <= Math.max(r[0], r[2]) && p[1] >= Math.min(r[1], r[3]) && p[1] <= Math.max(r[1], r[3]);
  /** link under the pointer (links of the page as PDFium reports them, ours included) */
  const linkAt = (p: Pt) => links?.find((l) => inR(p, l.rect));
  /** our editable link annotation under the pointer */
  const linkAnnotAt = (p: Pt) => annots?.find((a) => a.model.kind === "link" && a.editable && inR(p, a.model.rect));
  /** clicking existing text with a text tool edits it instead of creating a new box */
  const textTargetAt = (p: Pt): (() => void) | null => {
    const o = objs?.find((x) => x.model.kind === "text" && inR(p, x.model.rect));
    if (o) return () => editObjText(o);
    const a = showAnnots ? annots?.find((x) => x.model.kind === "freetext" && inR(p, x.model.rect)) : undefined;
    if (a) return () => editAnnotText(a);
    return null;
  };

  const onContextMenu = async (e: React.MouseEvent) => {
    e.preventDefault();
    const st = useApp.getState().docs[docId];
    const pt = toPt(e);
    const la = tool === "select" && !(st?.sel && st.sel.page === page) ? linkAnnotAt(pt) : undefined;
    if (la) {
      const go = linkAt(pt);
      showMenu(e.clientX, e.clientY, [
        { label: "링크 열기", onClick: () => { if (go?.page != null) gotoPage(go.page, go.top ?? undefined); else if (go?.uri) openLink(go.uri); } },
        { label: "링크 편집", onClick: () => editAnnotText(la) },
        { divider: true },
        { label: "링크 삭제", onClick: async () => { await edit("링크 삭제", () => api.deleteAnnots(docId, page, [la.id])); } },
      ]);
      return;
    }
    if (st?.textSel && st.textSel.page === page && st.textSel.start !== st.textSel.end) {
      const s = await selectedText();
      showMenu(e.clientX, e.clientY, [
        { label: "복사", onClick: copySelection },
        { divider: true },
        { label: "강조", onClick: () => markupSelection("highlight") },
        { label: "밑줄", onClick: () => markupSelection("underline") },
        { label: "취소선", onClick: () => markupSelection("strikeout") },
        { label: "구불구불한 선", onClick: () => markupSelection("squiggly") },
        { divider: true },
        { label: "AI로 요약", onClick: () => askClaude("summarize", s?.text) },
        { label: "AI로 번역", onClick: () => askClaude("translate", s?.text) },
      ]);
    } else if (st?.sel && st.sel.page === page) {
      const a = annots?.find((x) => x.id === st.sel!.id);
      showMenu(e.clientX, e.clientY, [
        ...(a ? [{ label: a.model.kind === "freetext" ? "텍스트 편집" : "메모 편집", onClick: () => editAnnotText(a) }] : []),
        { label: "속성", onClick: () => useApp.setState({ right: "props" }) },
        { divider: true },
        { label: "삭제", onClick: deleteSelection },
      ]);
    }
  };

  // ---------------------------------------------------------------- render
  const s = scale;
  const cur = g.current;
  const R = (r: Rect) => ({ left: r[0] * s, top: r[1] * s, width: (r[2] - r[0]) * s, height: (r[3] - r[1]) * s });
  const interactive = tool === "select";
  const opts = getOpts(tool);

  const cursorFor = (): string | undefined => {
    if (tool === "select") return cursor;
    if (tool === "hand") return undefined;
    if (MARKUP_TOOLS.includes(tool)) return "text";
    if (tool === "eraser") return "none";
    return "crosshair";
  };

  return (
    <div
      ref={root}
      className={"pagebox" + (d.page === page ? " current" : "")}
      style={{ left, top, width: w, height: h, cursor: cursorFor() }}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerLeave={() => setEraserPos(null)}
      onDoubleClick={(e) => {
        if (poly) {
          e.preventDefault();
          finishPoly();
        }
      }}
      onContextMenu={onContextMenu}
    >
      <img className="pimg" src={shown} draggable={false} onLoad={() => setLoadedOnce(true)} alt="" style={{ opacity: loadedOnce ? 1 : 0 }} />
      {grid && <div className="grid-overlay" style={{ backgroundSize: `${(72 / 2.54) * s}px ${(72 / 2.54) * s}px` }} />}
      {hits.map((hit, i) =>
        hit.page === page ? hit.rects.map((r, j) => <div key={`${i}-${j}`} className={"searchhit" + (i === d.search.index ? " cur" : "")} style={R(r)} />) : null,
      )}
      {selRects.map((r, i) => (
        <div key={i} className="textsel" style={R(r)} />
      ))}

      {/* edit objects */}
      {interactive &&
        objs?.map((o) => {
          const isSel = sel?.kind === "obj" && sel.id === o.id;
          let r = o.model.rect;
          if (cur?.type === "move" && cur.id === o.id) r = [r[0] + cur.cur[0] - cur.start[0], r[1] + cur.cur[1] - cur.start[1], r[2] + cur.cur[0] - cur.start[0], r[3] + cur.cur[1] - cur.start[1]];
          if (cur?.type === "resize" && cur.id === o.id) r = cur.cur;
          return (
            <React.Fragment key={o.id}>
              <div className={"obj-hit" + (isSel ? " sel" : "")} style={R(r)} onPointerDown={(e) => startMove(e, "obj", o.id, o.model.rect)} title={o.model.kind === "text" ? "더블 클릭하여 텍스트 편집" : "이미지"} />
              {isSel && <Handles r={r} s={s} onStart={(e, hd) => startResize(e, "obj", o.id, hd, o.model.rect, o.model.kind === "image")} />}
            </React.Fragment>
          );
        })}

      {/* original text lines ("기존 텍스트 수정") */}
      {tool === "edit-text" && !editor &&
        lines?.map((l, i) => (
          <div key={i} className="tline" style={R(l.rect)} title="클릭해서 이 줄 수정"
            onPointerDown={(e) => { if (e.button !== 0) return; e.stopPropagation(); e.preventDefault(); if (textTargetAt(toPt(e))) return textTargetAt(toPt(e))!(); editLine(l); }} />
        ))}

      {/* form fields: fill in with the select tool, manage with the form tools */}
      {(interactive || FORM_TOOLS.includes(tool)) && !editor &&
        fields.map((f) => (
          <div key={f.id}
            className={"field-hit" + (showFields || FORM_TOOLS.includes(tool) ? " shown" : "") + (FORM_TOOLS.includes(tool) ? " manage" : "") + (f.readonly ? " ro" : "")}
            style={R(f.rect)}
            title={`${f.name}${f.readonly ? " (읽기 전용)" : ""}`}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              e.stopPropagation();
              if (FORM_TOOLS.includes(tool)) return;
              e.preventDefault();
              fillField(f);
            }}
            onContextMenu={(e) => fieldMenu(e, f)}
          />
        ))}
      {choice && (
        <select
          className="field-choice"
          autoFocus
          size={choice.kind === "list" ? Math.min(6, Math.max(2, choice.options.length)) : undefined}
          style={{ ...R(choice.rect), height: choice.kind === "list" ? undefined : Math.max(22, (choice.rect[3] - choice.rect[1]) * s) }}
          defaultValue={choice.value}
          onPointerDown={(e) => e.stopPropagation()}
          onKeyDown={(e) => { e.stopPropagation(); if (e.key === "Escape") setChoice(null); }}
          onBlur={() => setChoice(null)}
          onChange={async (e) => {
            const v = e.target.value;
            const f = choice;
            setChoice(null);
            if (v !== f.value) await edit(null, () => api.setFieldValue(docId, page, f.id, { text: v, checked: false }));
          }}
        >
          {!choice.options.includes(choice.value) && <option value={choice.value}>{choice.value || "(선택)"}</option>}
          {choice.options.map((o) => <option key={o} value={o}>{o}</option>)}
        </select>
      )}

      {/* annotations */}
      {(interactive || tool === "add-link") &&
        showAnnots &&
        annots
          ?.filter((a) => (tool === "add-link" ? a.subtype === "Link" && a.editable : a.subtype !== "Link"))
          .map((a) => {
            const isSel = sel?.kind === "annot" && sel.id === a.id;
            let r = annotBox(a);
            const moving = cur?.type === "move" && cur.id === a.id;
            if (moving) r = [r[0] + cur.cur[0] - cur.start[0], r[1] + cur.cur[1] - cur.start[1], r[2] + cur.cur[0] - cur.start[0], r[3] + cur.cur[1] - cur.start[1]];
            if (cur?.type === "resize" && cur.id === a.id) r = cur.cur;
            const pts = cur?.type === "point" && cur.id === a.id ? cur.points : a.model.points;
            const tip = a.model.contents && a.model.kind !== "freetext" ? a.model.contents : "";
            return (
              <React.Fragment key={a.id}>
                <div
                  className={"annot-hit" + (isSel ? " sel" : "")}
                  style={{ ...R(r), outlineStyle: moving ? "dashed" : undefined }}
                  onPointerDown={(e) => startMove(e, "annot", a.id, annotBox(a))}
                  onMouseEnter={() => tip && setHover({ x: r[0] * s, y: r[3] * s + 6, text: tip, key: a.id })}
                  onMouseLeave={() => setHover(null)}
                />
                {isSel && RESIZABLE.has(a.model.kind) && <Handles r={r} s={s} onStart={(e, hd) => startResize(e, "annot", a.id, hd, annotBox(a), a.model.kind === "stamp")} />}
                {isSel && (POINTED.has(a.model.kind) || (a.model.kind === "freetext" && a.model.points.length >= 2)) &&
                  (a.model.kind === "freetext" ? pts.slice(0, 2) : pts).map((p, i) => (
                    <div key={i} className="handle pt" style={{ left: p[0] * s, top: p[1] * s, cursor: "move" }} onPointerDown={(e) => startPoint(e, a.id, i, a.model.kind === "freetext" ? a.model.points.slice(0, 2) : a.model.points)} />
                  ))}
              </React.Fragment>
            );
          })}
      {hover && <div className="annot-tip" style={{ left: hover.x, top: hover.y }}>{hover.text}</div>}

      {/* gesture previews */}
      <svg className="toolsvg" width={w} height={h}>
        {cur?.type === "rect" && (() => {
          const r = norm(cur.start, cur.cur);
          const col = cur.tool === "area" ? getOpts("area").color : cur.tool === "crop" ? "#7A5AC0" : cur.tool === "screenshot" || cur.tool === "zoom-area" ? "#1E88E5" : opts.color;
          if (cur.tool === "circle")
            return <ellipse cx={((r[0] + r[2]) / 2) * s} cy={((r[1] + r[3]) / 2) * s} rx={((r[2] - r[0]) / 2) * s} ry={((r[3] - r[1]) / 2) * s} fill={opts.fill ?? "none"} stroke={col} strokeWidth={opts.width * s} opacity={opts.opacity} />;
          return (
            <rect x={r[0] * s} y={r[1] * s} width={(r[2] - r[0]) * s} height={(r[3] - r[1]) * s}
              fill={cur.tool === "area" ? col : cur.tool === "square" ? opts.fill ?? "none" : "rgba(122,90,192,0.06)"}
              fillOpacity={cur.tool === "area" ? opts.opacity * 0.8 : 1}
              stroke={cur.tool === "area" ? "none" : col} strokeWidth={cur.tool === "square" ? opts.width * s : 1.2} strokeDasharray={["square", "area"].includes(cur.tool) ? undefined : "5 3"} />
          );
        })()}
        {cur?.type === "line" && (
          <>
            <line x1={cur.start[0] * s} y1={cur.start[1] * s} x2={cur.cur[0] * s} y2={cur.cur[1] * s} stroke={opts.color} strokeWidth={Math.max(1, opts.width * s)} />
            {tool === "distance" && <text x={((cur.start[0] + cur.cur[0]) / 2) * s} y={((cur.start[1] + cur.cur[1]) / 2) * s - 6} fill={opts.color} fontSize={12} textAnchor="middle">{measureLabel("distance", [cur.start, cur.cur])}</text>}
          </>
        )}
        {(cur?.type === "ink" || cur?.type === "eraser") && (
          <polyline points={cur.points.map((q) => `${q[0] * s},${q[1] * s}`).join(" ")} fill="none" stroke={cur.type === "eraser" ? "rgba(233,30,99,0.35)" : opts.color} strokeWidth={cur.type === "eraser" ? getOpts("eraser").eraserSize * s : Math.max(1, opts.width * s)} strokeLinecap="round" strokeLinejoin="round" opacity={cur.type === "ink" ? opts.opacity : 1} />
        )}
        {cur?.type === "point" && <polyline points={cur.points.map((q) => `${q[0] * s},${q[1] * s}`).join(" ")} fill="none" stroke="#7A5AC0" strokeDasharray="4 3" />}
        {poly && (
          <>
            <polyline points={[...poly.points, ...(poly.cur ? [poly.cur] : [])].map((q) => `${q[0] * s},${q[1] * s}`).join(" ")} fill={tool === "polygon" || tool === "area_measure" ? "rgba(122,90,192,0.08)" : "none"} stroke={opts.color} strokeWidth={Math.max(1, opts.width * s)} />
            {(tool === "perimeter" || tool === "area_measure") && poly.cur && (
              <text x={poly.cur[0] * s + 8} y={poly.cur[1] * s - 8} fill={opts.color} fontSize={12}>{measureLabel(tool, [...poly.points, poly.cur])}</text>
            )}
            {poly.points.map((q, i) => <circle key={i} cx={q[0] * s} cy={q[1] * s} r={3} fill="#fff" stroke={opts.color} />)}
          </>
        )}
        {tool === "eraser" && eraserPos && <circle cx={eraserPos[0] * s} cy={eraserPos[1] * s} r={(getOpts("eraser").eraserSize / 2) * s} fill="rgba(255,255,255,0.4)" stroke="#E91E63" strokeWidth={1} />}
      </svg>
      {poly && (
        <div className="annot-tip" style={{ left: 8, top: 8, background: "var(--t-F3EEFC)", borderColor: "var(--t-CCBDEE)" }}>
          점을 클릭해 추가하고, 더블 클릭(또는 Enter)으로 완료 · Esc 취소
        </div>
      )}
      {poly && <PolyKeys onFinish={finishPoly} onCancel={() => setPoly(null)} />}
      {editor && <InlineEditor e={editor} scale={s} onClose={() => setEditor(null)} />}
    </div>
  );
}

function PolyKeys({ onFinish, onCancel }: { onFinish: () => void; onCancel: () => void }) {
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (e.key === "Enter") onFinish();
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [onFinish, onCancel]);
  return null;
}

function Handles({ r, s, onStart }: { r: Rect; s: number; onStart: (e: React.PointerEvent, handle: string) => void }) {
  const xs = { w: r[0] * s, c: ((r[0] + r[2]) / 2) * s, e: r[2] * s };
  const ys = { n: r[1] * s, m: ((r[1] + r[3]) / 2) * s, s: r[3] * s };
  const hs: [string, number, number, string][] = [
    ["nw", xs.w, ys.n, "nwse-resize"], ["n", xs.c, ys.n, "ns-resize"], ["ne", xs.e, ys.n, "nesw-resize"],
    ["w", xs.w, ys.m, "ew-resize"], ["e", xs.e, ys.m, "ew-resize"],
    ["sw", xs.w, ys.s, "nesw-resize"], ["s", xs.c, ys.s, "ns-resize"], ["se", xs.e, ys.s, "nwse-resize"],
  ];
  return (
    <>
      {hs.map(([k, x, y, c]) => (
        <div key={k} className="handle" style={{ left: x, top: y, cursor: c }} onPointerDown={(e) => onStart(e, k)} />
      ))}
    </>
  );
}

function InlineEditor({ e, scale, onClose }: { e: EditorState; scale: number; onClose: () => void }) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const [val, setVal] = useState(e.text);
  const done = useRef(false);
  useEffect(() => {
    setTimeout(() => ref.current?.focus(), 0);
  }, []);
  const commit = () => {
    if (done.current) return;
    done.current = true;
    const el = ref.current;
    let rect = e.rect;
    if (el) {
      const w = el.offsetWidth / scale;
      const h = el.offsetHeight / scale;
      rect = [e.rect[0], e.rect[1], e.rect[0] + w, e.rect[1] + h];
    }
    onClose();
    e.onCommit(val, rect);
  };
  const st = e.style;
  return (
    <textarea
      ref={ref}
      className="inline-editor"
      value={val}
      placeholder={e.placeholder}
      onChange={(ev) => setVal(ev.target.value)}
      onPointerDown={(ev) => ev.stopPropagation()}
      onBlur={commit}
      onKeyDown={(ev) => {
        ev.stopPropagation();
        if (ev.key === "Escape") {
          done.current = true;
          onClose();
        }
        if (ev.key === "Enter" && (ev.ctrlKey || ev.metaKey || e.singleLine)) {
          ev.preventDefault();
          commit();
        }
      }}
      style={{
        left: e.rect[0] * scale,
        top: e.rect[1] * scale,
        width: Math.max(60, (e.rect[2] - e.rect[0]) * scale),
        height: Math.max(st.size * scale * 1.5, (e.rect[3] - e.rect[1]) * scale),
        fontFamily: `"${st.family}", "Malgun Gothic", sans-serif`,
        fontSize: st.size * scale,
        fontWeight: st.bold ? 700 : 400,
        fontStyle: st.italic ? "italic" : "normal",
        color: st.color,
        textAlign: st.align,
        lineHeight: e.singleLine ? 1.15 : st.line_height,
        background: e.opaque ? "#FFFFFF" : undefined,
        whiteSpace: e.singleLine ? "nowrap" : undefined,
        overflow: e.singleLine ? "hidden" : undefined,
      }}
    />
  );
}

export type { PageText };
