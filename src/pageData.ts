import { useEffect, useState } from "react";
import { api, type AnnotInfo, type LinkInfo, type ObjInfo, type PageText, type Rect } from "./api";

type Key = string;
const textCache = new Map<Key, PageText>();
const annotCache = new Map<Key, AnnotInfo[]>();
const objCache = new Map<Key, ObjInfo[]>();
const linkCache = new Map<Key, LinkInfo[]>();
const inflight = new Map<Key, Promise<unknown>>();

const k = (doc: number, page: number, rev: number) => `${doc}:${page}:${rev}`;

function cached<T>(cache: Map<Key, T>, kind: string, key: Key, fetcher: () => Promise<T>): Promise<T> {
  const hit = cache.get(key);
  if (hit) return Promise.resolve(hit);
  const fk = kind + key;
  const p = inflight.get(fk) as Promise<T> | undefined;
  if (p) return p;
  const np = fetcher()
    .then((v) => {
      cache.set(key, v);
      if (cache.size > 400) cache.delete(cache.keys().next().value as Key);
      return v;
    })
    .finally(() => inflight.delete(fk));
  inflight.set(fk, np);
  return np;
}

export const getText = (doc: number, page: number, rev: number) => cached(textCache, "t", k(doc, page, rev), () => api.pageText(doc, page));
export const peekText = (doc: number, page: number, rev: number) => textCache.get(k(doc, page, rev));
export const getAnnots = (doc: number, page: number, rev: number) => cached(annotCache, "a", k(doc, page, rev), () => api.annots(doc, page));
export const getObjects = (doc: number, page: number, rev: number) => cached(objCache, "o", k(doc, page, rev), () => api.objects(doc, page));
export const getLinks = (doc: number, page: number, rev: number) => cached(linkCache, "l", k(doc, page, rev), () => api.links(doc, page));

export function usePageData<T>(fn: (doc: number, page: number, rev: number) => Promise<T>, doc: number, page: number, rev: number, enabled = true): T | null {
  const [v, setV] = useState<T | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    fn(doc, page, rev).then((r) => alive && setV(r)).catch(() => {});
    return () => {
      alive = false;
    };
  }, [doc, page, rev, enabled]);
  return enabled ? v : null;
}

export function charRect(t: PageText, i: number): Rect {
  return [t.boxes[i * 4], t.boxes[i * 4 + 1], t.boxes[i * 4 + 2], t.boxes[i * 4 + 3]];
}

function emptyBox(r: Rect) {
  return Math.abs(r[2] - r[0]) < 0.01 && Math.abs(r[3] - r[1]) < 0.01;
}

/** Char index at a display point (nearest on the same line). Returns -1 when far from text. */
export function charAt(t: PageText, x: number, y: number, strict = false): number {
  let best = -1;
  let bestD = Infinity;
  const n = t.chars.length;
  for (let i = 0; i < n; i++) {
    const r = charRect(t, i);
    if (emptyBox(r)) continue;
    if (x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]) return i;
    if (strict) continue;
    const h = r[3] - r[1];
    const dy = y < r[1] ? r[1] - y : y > r[3] ? y - r[3] : 0;
    const dx = x < r[0] ? r[0] - x : x > r[2] ? x - r[2] : 0;
    if (dy > h * 1.2) continue;
    const d = dx + dy * 8;
    if (d < bestD) {
      bestD = d;
      best = i;
    }
  }
  if (strict) return -1;
  return bestD < 60 ? best : -1;
}

/** Selection end index for dragging: snaps to char halves. */
export function caretIndex(t: PageText, x: number, y: number): number {
  const i = charAt(t, x, y);
  if (i < 0) return -1;
  const r = charRect(t, i);
  return x > (r[0] + r[2]) / 2 ? i + 1 : i;
}

export function lineRects(t: PageText, start: number, end: number): Rect[] {
  const out: Rect[] = [];
  for (let i = Math.max(0, start); i < Math.min(end, t.chars.length); i++) {
    const r = charRect(t, i);
    if (emptyBox(r)) continue;
    const last = out[out.length - 1];
    if (last) {
      const lh = Math.max(0.1, last[3] - last[1]);
      const h = Math.max(0.1, r[3] - r[1]);
      const same = Math.abs((last[1] + last[3]) / 2 - (r[1] + r[3]) / 2) < 0.5 * Math.min(lh, h) && r[0] >= last[0] - h * 0.5 && r[0] <= last[2] + h * 3;
      if (same) {
        last[0] = Math.min(last[0], r[0]);
        last[1] = Math.min(last[1], r[1]);
        last[2] = Math.max(last[2], r[2]);
        last[3] = Math.max(last[3], r[3]);
        continue;
      }
    }
    out.push([...r] as Rect);
  }
  return out;
}

export function textRange(t: PageText, start: number, end: number): string {
  return t.chars.slice(Math.max(0, start), Math.min(end, t.chars.length)).join("").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
}

export function overText(t: PageText | undefined, x: number, y: number): boolean {
  if (!t) return false;
  return charAt(t, x, y, true) >= 0;
}
