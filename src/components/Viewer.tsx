import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useApp, updateDoc, scaleOf, CSS_PER_PT, type DocView } from "../store";
import PageView from "./PageView";

const GAP = 16;
const PAD = 24;

interface Row { pages: number[]; top: number; height: number; width: number }

export function computeRows(d: DocView, s: number): { rows: Row[]; width: number; height: number } {
  const pages = d.info.pages;
  const rows: Row[] = [];
  const two = d.mode === "two" || d.mode === "two-continuous";
  let groups: number[][] = [];
  if (two) {
    let i = 0;
    if (d.cover && pages.length > 0) {
      groups.push([0]);
      i = 1;
    }
    for (; i < pages.length; i += 2) groups.push(i + 1 < pages.length ? [i, i + 1] : [i]);
  } else {
    groups = pages.map((_, i) => [i]);
  }
  let top = PAD;
  let maxW = 0;
  for (const g of groups) {
    const w = g.reduce((a, p) => a + pages[p].w * s, 0) + GAP * (g.length - 1);
    const h = Math.max(...g.map((p) => pages[p].h * s));
    rows.push({ pages: g, top, height: h, width: w });
    top += h + GAP;
    maxW = Math.max(maxW, w);
  }
  return { rows, width: maxW + PAD * 2, height: top - GAP + PAD };
}

export function rowOfPage(rows: Row[], page: number) {
  return rows.findIndex((r) => r.pages.includes(page));
}

export const viewers = new Map<number, HTMLDivElement>();

export function fitZoom(d: DocView, el: HTMLDivElement, fit: DocView["fit"]): number {
  const two = d.mode === "two" || d.mode === "two-continuous";
  const p = d.info.pages[d.page] ?? d.info.pages[0];
  const maxW = Math.max(...d.info.pages.map((x) => x.w));
  const availW = el.clientWidth - PAD * 2 - 4;
  const availH = el.clientHeight - PAD * 2;
  const wpt = (two ? maxW * 2 + GAP / CSS_PER_PT : maxW) * CSS_PER_PT;
  const zw = (availW / wpt) * 100;
  const zh = (availH / (p.h * CSS_PER_PT)) * 100;
  const z = fit === "width" ? zw : fit === "height" ? zh : Math.min(zw, zh);
  return Math.max(10, Math.min(800, z));
}

export default function Viewer({ docId }: { docId: number }) {
  const d = useApp((s) => s.docs[docId]);
  const tool = useApp((s) => s.tool);
  const bg = useApp((s) => s.settings.ui.bg);
  const rulers = useApp((s) => s.rulers);
  const guides = useApp((s) => s.guides);
  const ref = useRef<HTMLDivElement>(null);
  const [vp, setVp] = useState({ top: 0, h: 800, w: 1000 });
  const s = scaleOf(d);
  const layout = useMemo(() => computeRows(d, s), [d.info.pages, d.mode, d.cover, s]);
  const single = d.mode === "single" || d.mode === "two";
  const curRow = rowOfPage(layout.rows, d.page);

  // register element
  useEffect(() => {
    if (ref.current) viewers.set(docId, ref.current);
    return () => {
      viewers.delete(docId);
    };
  }, [docId]);

  // fit zoom on resize / mode change
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const apply = () => {
      const cur = useApp.getState().docs[docId];
      if (!cur) return;
      if (cur.fit !== "none") {
        const z = fitZoom(cur, el, cur.fit);
        if (Math.abs(z - cur.zoom) > 0.3) updateDoc(docId, { zoom: z });
      }
      setVp({ top: el.scrollTop, h: el.clientHeight, w: el.clientWidth });
    };
    apply();
    const ro = new ResizeObserver(apply);
    ro.observe(el);
    return () => ro.disconnect();
  }, [docId, d.fit, d.mode, d.info.pages.length, d.cover]);

  // scroll requests
  useLayoutEffect(() => {
    const el = ref.current;
    const req = d.scrollReq;
    if (!el || !req) return;
    if (single) {
      el.scrollTop = 0;
      return;
    }
    const ri = rowOfPage(layout.rows, req.page);
    if (ri < 0) return;
    const top = layout.rows[ri].top + (req.top != null ? req.top * s : 0) - (req.top != null ? 40 : PAD / 2);
    el.scrollTop = Math.max(0, top);
  }, [d.scrollReq?.ts]);

  // keep the current page in view when zoom changes
  const prevScale = useRef(s);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || prevScale.current === s) return;
    const ratio = s / prevScale.current;
    prevScale.current = s;
    if (zoomAnchor.current) {
      const { mx, my } = zoomAnchor.current;
      el.scrollLeft = (el.scrollLeft + mx) * ratio - mx;
      el.scrollTop = (el.scrollTop + my) * ratio - my;
      zoomAnchor.current = null;
    } else if (!single) {
      const ri = rowOfPage(layout.rows, d.page);
      if (ri >= 0) el.scrollTop = Math.max(0, layout.rows[ri].top - PAD / 2);
    }
    setVp({ top: el.scrollTop, h: el.clientHeight, w: el.clientWidth });
  }, [s]);
  const zoomAnchor = useRef<{ mx: number; my: number } | null>(null);

  const onScroll = useCallback(() => {
    const el = ref.current;
    if (!el) return;
    setVp({ top: el.scrollTop, h: el.clientHeight, w: el.clientWidth });
    if (single) return;
    const center = el.scrollTop + el.clientHeight * 0.35;
    const rows = layout.rows;
    let lo = 0,
      hi = rows.length - 1,
      found = 0;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if (rows[mid].top <= center) {
        found = mid;
        lo = mid + 1;
      } else hi = mid - 1;
    }
    const p = rows[found]?.pages[0] ?? 0;
    const cur = useApp.getState().docs[docId];
    if (cur && cur.page !== p && !(rows[found]?.pages.includes(cur.page))) updateDoc(docId, { page: p });
  }, [layout, single, docId]);

  // wheel: ctrl = zoom, single-page modes flip pages at the edges
  const onWheel = useCallback(
    (e: React.WheelEvent) => {
      const el = ref.current!;
      const cur = useApp.getState().docs[docId];
      if (!cur) return;
      if (e.ctrlKey) {
        e.preventDefault();
        const rect = el.getBoundingClientRect();
        zoomAnchor.current = { mx: e.clientX - rect.left, my: e.clientY - rect.top };
        const factor = e.deltaY < 0 ? 1.1 : 1 / 1.1;
        updateDoc(docId, { zoom: Math.max(10, Math.min(800, cur.zoom * factor)), fit: "none" });
        return;
      }
      if (single) {
        const atBottom = el.scrollTop + el.clientHeight >= el.scrollHeight - 2;
        const atTop = el.scrollTop <= 0;
        const rows = computeRows(cur, scaleOf(cur)).rows;
        const ri = rowOfPage(rows, cur.page);
        if (e.deltaY > 0 && atBottom && ri < rows.length - 1) {
          updateDoc(docId, { page: rows[ri + 1].pages[0], scrollReq: { page: rows[ri + 1].pages[0], ts: Date.now() } });
        } else if (e.deltaY < 0 && atTop && ri > 0) {
          updateDoc(docId, { page: rows[ri - 1].pages[0], scrollReq: { page: rows[ri - 1].pages[0], ts: Date.now() } });
          requestAnimationFrame(() => {
            if (ref.current) ref.current.scrollTop = ref.current.scrollHeight;
          });
        }
      }
    },
    [docId, single],
  );

  // React attaches wheel listeners as passive; use a native listener for ctrl+wheel preventDefault
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const h = (e: WheelEvent) => {
      if (e.ctrlKey) e.preventDefault();
    };
    el.addEventListener("wheel", h, { passive: false });
    return () => el.removeEventListener("wheel", h);
  }, []);

  // hand tool panning
  const pan = useRef<{ x: number; y: number; sl: number; st: number } | null>(null);
  const onPointerDown = (e: React.PointerEvent) => {
    if (tool !== "hand" && e.button !== 1) return;
    const el = ref.current!;
    pan.current = { x: e.clientX, y: e.clientY, sl: el.scrollLeft, st: el.scrollTop };
    (e.target as HTMLElement).setPointerCapture?.(e.pointerId);
    e.preventDefault();
  };
  const onPointerMove = (e: React.PointerEvent) => {
    if (!pan.current) return;
    const el = ref.current!;
    el.scrollLeft = pan.current.sl - (e.clientX - pan.current.x);
    el.scrollTop = pan.current.st - (e.clientY - pan.current.y);
  };
  const onPointerUp = () => {
    pan.current = null;
  };

  const visibleRows = useMemo(() => {
    if (single) return curRow >= 0 ? [curRow] : [0];
    const a = vp.top - vp.h * 0.8;
    const b = vp.top + vp.h * 1.8;
    const out: number[] = [];
    layout.rows.forEach((r, i) => {
      if (r.top + r.height >= a && r.top <= b) out.push(i);
    });
    return out;
  }, [layout, vp, single, curRow]);

  const canvasW = Math.max(layout.width, vp.w);
  const canvasH = single ? (layout.rows[curRow]?.height ?? 0) + PAD * 2 : layout.height;

  return (
    <div
      className="viewer"
      ref={ref}
      tabIndex={0}
      style={{ background: bg.toUpperCase() === "#ECE8F4" ? "var(--t-ECE8F4)" : bg, cursor: tool === "hand" ? (pan.current ? "grabbing" : "grab") : undefined }}
      onScroll={onScroll}
      onWheel={onWheel}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
    >
      {rulers && <Rulers scale={s} rows={layout.rows} canvasW={canvasW} pages={d.info.pages} single={single} curRow={curRow} />}
      <div className="canvas" style={{ width: canvasW, height: canvasH }}>
        {visibleRows.map((ri) => {
          const r = layout.rows[ri];
          let x = (canvasW - r.width) / 2;
          const top = single ? PAD : r.top;
          return r.pages.map((p) => {
            const pm = d.info.pages[p];
            const left = x;
            x += pm.w * s + GAP;
            return <PageView key={p} docId={docId} page={p} left={left} top={top + (r.height - pm.h * s) / 2} scale={s} />;
          });
        })}
        {guides.v.map((g, i) => (
          <div key={"v" + i} className="guide-v" style={{ left: g }} />
        ))}
        {guides.h.map((g, i) => (
          <div key={"h" + i} className="guide-h" style={{ top: g }} />
        ))}
      </div>
    </div>
  );
}

function Rulers({ scale, rows, canvasW, pages, single, curRow }: { scale: number; rows: Row[]; canvasW: number; pages: DocView["info"]["pages"]; single: boolean; curRow: number }) {
  // ruler in centimeters relative to the first page of the current row
  const r = rows[curRow] ?? rows[0];
  if (!r) return null;
  const p = pages[r.pages[0]];
  const left = (canvasW - r.width) / 2;
  const cm = (72 / 2.54) * scale;
  const ticks: React.ReactNode[] = [];
  for (let i = 0; i * cm <= p.w * scale + 0.5; i++) {
    ticks.push(
      <div key={i} style={{ position: "absolute", left: left + i * cm, top: 0, height: 18, borderLeft: "1px solid var(--t-9C81D5)" }}>
        <span style={{ position: "absolute", left: 2, top: 1, fontSize: 9, color: "var(--t-5B4C75)" }}>{i}</span>
      </div>,
    );
    if (cm > 30)
      ticks.push(<div key={"h" + i} style={{ position: "absolute", left: left + (i + 0.5) * cm, top: 11, height: 7, borderLeft: "1px solid var(--t-BCA9E6)" }} />);
  }
  const onDbl = (e: React.MouseEvent) => {
    const el = (e.currentTarget as HTMLElement).parentElement!;
    const x = e.clientX - el.getBoundingClientRect().left + el.scrollLeft;
    useApp.setState((s) => ({ guides: { ...s.guides, v: [...s.guides.v, x] } }));
  };
  return (
    <div className="ruler-h" style={{ width: canvasW }} onDoubleClick={onDbl} title="더블 클릭하면 안내선이 추가됩니다">
      {ticks}
    </div>
  );
}
