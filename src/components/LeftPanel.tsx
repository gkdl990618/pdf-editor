import React, { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import * as I from "@fluentui/react-icons";
import { Button, Checkbox, Input, Spinner, Tooltip, Dropdown, Option } from "@fluentui/react-components";
import { api, pageUrl, errMsg, type AnnotInfo, type AttachmentInfo, type OutlineItem } from "../api";
import { useApp, updateDoc, requestScroll, toast, openDialog, saveSettings, confirmBox, type DocView } from "../store";
import { edit, gotoPage, openExternalFile, pickSave, rotateSelected, deleteSelectedPages } from "../actions";
import { getAnnots } from "../pageData";
import { showMenu } from "./ContextMenu";

// ---------------------------------------------------------------- search
let searchToken = 0;
export async function startSearch(docId: number, query: string, opts?: { caseSensitive?: boolean; wholeWord?: boolean }) {
  const token = ++searchToken;
  const d = useApp.getState().docs[docId];
  if (!d) return;
  const cs = opts?.caseSensitive ?? d.search.caseSensitive;
  const ww = opts?.wholeWord ?? d.search.wholeWord;
  updateDoc(docId, { search: { query, caseSensitive: cs, wholeWord: ww, hits: [], index: -1, running: true, done: false } });
  const n = d.info.pages.length;
  const step = 15;
  let first = true;
  for (let from = 0; from < n; from += step) {
    if (token !== searchToken) return;
    try {
      const hits = await api.search(docId, query, cs, ww, from, Math.min(n, from + step));
      if (token !== searchToken) return;
      if (hits.length) {
        updateDoc(docId, (cur) => ({ search: { ...cur.search, hits: [...cur.search.hits, ...hits], index: first ? 0 : cur.search.index } }));
        if (first) {
          first = false;
          requestScroll(docId, hits[0].page, hits[0].rects[0]?.[1]);
        }
      }
    } catch (e) {
      toast(errMsg(e), "error");
      break;
    }
  }
  if (token === searchToken) updateDoc(docId, (cur) => ({ search: { ...cur.search, running: false, done: true } }));
}

export function searchStep(dir: 1 | -1) {
  const s = useApp.getState();
  const d = s.active != null ? s.docs[s.active] : null;
  if (!d || !d.search.hits.length) return;
  const n = d.search.hits.length;
  const index = (d.search.index + dir + n) % n;
  const hit = d.search.hits[index];
  updateDoc(d.info.id, { search: { ...d.search, index } });
  requestScroll(d.info.id, hit.page, hit.rects[0]?.[1]);
}

function SearchPanel({ d }: { d: DocView }) {
  const [q, setQ] = useState(d.search.query);
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    setTimeout(() => ref.current?.focus(), 50);
  }, []);
  const s = d.search;
  return (
    <div style={{ padding: 10, display: "flex", flexDirection: "column", gap: 8, height: "100%" }}>
      <Input
        ref={ref}
        size="small"
        placeholder="찾을 내용"
        value={q}
        contentBefore={<I.SearchRegular />}
        onChange={(_, v) => setQ(v.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") {
            if (q.trim() && q.trim() !== s.query) startSearch(d.info.id, q.trim());
            else searchStep(e.shiftKey ? -1 : 1);
          }
        }}
      />
      <div className="row" style={{ gap: 4 }}>
        <Checkbox label="대/소문자 구분" checked={s.caseSensitive} onChange={(_, v) => { updateDoc(d.info.id, { search: { ...s, caseSensitive: !!v.checked } }); if (q.trim()) startSearch(d.info.id, q.trim(), { caseSensitive: !!v.checked }); }} />
      </div>
      <div className="row" style={{ gap: 4 }}>
        <Checkbox label="단어 단위" checked={s.wholeWord} onChange={(_, v) => { updateDoc(d.info.id, { search: { ...s, wholeWord: !!v.checked } }); if (q.trim()) startSearch(d.info.id, q.trim(), { wholeWord: !!v.checked }); }} />
      </div>
      <div className="row" style={{ justifyContent: "space-between" }}>
        <span className="muted">{s.running ? "검색 중…" : s.query ? `${s.hits.length}개 결과` : ""}{s.hits.length > 0 && s.index >= 0 ? ` (${s.index + 1}번째)` : ""}</span>
        <div className="row" style={{ gap: 2 }}>
          {s.running && <Spinner size="extra-tiny" />}
          <Button size="small" appearance="subtle" icon={<I.ArrowUpRegular />} disabled={!s.hits.length} onClick={() => searchStep(-1)} title="이전 (Shift+Enter)" />
          <Button size="small" appearance="subtle" icon={<I.ArrowDownRegular />} disabled={!s.hits.length} onClick={() => searchStep(1)} title="다음 (Enter)" />
          <Button size="small" appearance="subtle" icon={<I.DismissRegular />} disabled={!s.query} onClick={() => { searchToken++; updateDoc(d.info.id, { search: { ...s, query: "", hits: [], index: -1, running: false } }); setQ(""); }} title="지우기" />
        </div>
      </div>
      <div style={{ flex: 1, overflow: "auto", margin: "0 -10px" }}>
        {s.hits.map((h, i) => (
          <div key={i} className={"list-item" + (i === s.index ? " active" : "")} style={{ flexDirection: "column", alignItems: "flex-start", gap: 2 }} onClick={() => { updateDoc(d.info.id, { search: { ...s, index: i } }); requestScroll(d.info.id, h.page, h.rects[0]?.[1]); }}>
            <span className="muted">{h.page + 1}페이지</span>
            <span style={{ fontSize: 12, lineHeight: 1.4, userSelect: "text" }}>{h.context}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- thumbnails
// Page reordering uses pointer events (HTML5 drag & drop is unavailable while the
// window accepts file drops on Windows).
export const useThumbDrag = create<{ from: number[] | null; over: number | null; docId: number | null }>(() => ({ from: null, over: null, docId: null }));
let dragJustEnded = false;

function startThumbDrag(e: React.PointerEvent, d: DocView, page: number, horizontal: boolean) {
  if (e.button !== 0) return;
  const sx = e.clientX, sy = e.clientY;
  let dragging = false;
  const move = (ev: PointerEvent) => {
    if (!dragging && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 7) return;
    if (!dragging) {
      dragging = true;
      const sel = d.selPages.includes(page) ? d.selPages : [page];
      useThumbDrag.setState({ from: sel, docId: d.info.id });
      document.body.style.cursor = "grabbing";
    }
    const el = (document.elementFromPoint(ev.clientX, ev.clientY) as HTMLElement | null)?.closest("[data-thumb]") as HTMLElement | null;
    if (!el) return useThumbDrag.setState({ over: null });
    let over = parseInt(el.dataset.thumb!);
    const r = el.getBoundingClientRect();
    if (el.dataset.end !== "1" && (horizontal ? ev.clientX > r.left + r.width / 2 : ev.clientY > r.top + r.height / 2)) over += 1;
    useThumbDrag.setState({ over });
  };
  const up = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    document.body.style.cursor = "";
    const st = useThumbDrag.getState();
    useThumbDrag.setState({ from: null, over: null, docId: null });
    if (dragging) {
      dragJustEnded = true;
      setTimeout(() => (dragJustEnded = false), 50);
      if (st.from && st.over != null) dropPages(d, st.from, st.over);
    }
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

export function Thumb({ d, page, width, onClick, horizontal, selected }: { d: DocView; page: number; width: number; onClick: (e: React.MouseEvent) => void; horizontal?: boolean; selected: boolean }) {
  const pm = d.info.pages[page];
  const h = (width * pm.h) / pm.w;
  const over = useThumbDrag((s) => s.docId === d.info.id && s.from != null && s.over === page);
  const scale = Math.min(2, (width * (window.devicePixelRatio || 1)) / pm.w);
  const q = Math.ceil(scale * 8) / 8;
  return (
    <div
      data-thumb={page}
      className={"thumb" + (d.page === page ? " cur" : "") + (selected ? " sel" : "") + (over ? " drop-before" : "")}
      onClick={(e) => { if (!dragJustEnded) onClick(e); }}
      onPointerDown={(e) => startThumbDrag(e, d, page, !!horizontal)}
      onContextMenu={(e) => {
        e.preventDefault();
        if (!d.selPages.includes(page)) updateDoc(d.info.id, { selPages: [page], page });
        showMenu(e.clientX, e.clientY, [
          { label: "왼쪽으로 회전", onClick: () => rotateSelected(-90) },
          { label: "오른쪽으로 회전", onClick: () => rotateSelected(90) },
          { divider: true },
          { label: "추출", onClick: () => openDialog("extract") },
          { label: "빈 페이지 삽입", onClick: () => openDialog("insert", { mode: "blank" }) },
          { label: "PDF 삽입", onClick: () => openDialog("insert", { mode: "pdf" }) },
          { divider: true },
          { label: "삭제", onClick: deleteSelectedPages },
        ]);
      }}
    >
      <div className="tbox" style={{ width, height: h }}>
        <img src={pageUrl(d.info.id, page, q, pm.rev, true)} loading="lazy" draggable={false} alt="" />
      </div>
      <div className="tlabel">{pm.label}{pm.label !== String(page + 1) ? ` (${page + 1})` : ""}</div>
    </div>
  );
}

function EndDrop({ d }: { d: DocView }) {
  const over = useThumbDrag((s) => s.docId === d.info.id && s.from != null && s.over === d.info.pages.length);
  const dragging = useThumbDrag((s) => s.from != null);
  if (!dragging) return null;
  return <div data-thumb={d.info.pages.length} data-end="1" style={{ height: 30, width: "80%", borderTop: over ? "4px solid var(--t-7A5AC0)" : "2px dashed var(--t-CCBDEE)" }} />;
}

export function selectThumb(d: DocView, page: number, e: React.MouseEvent, scroll = true) {
  let sel: number[];
  if (e.shiftKey && d.selPages.length) {
    const a = d.selPages[d.selPages.length - 1];
    const [lo, hi] = a < page ? [a, page] : [page, a];
    sel = Array.from(new Set([...d.selPages, ...Array.from({ length: hi - lo + 1 }, (_, i) => lo + i)]));
  } else if (e.ctrlKey || e.metaKey) {
    sel = d.selPages.includes(page) ? d.selPages.filter((p) => p !== page) : [...d.selPages, page];
  } else {
    sel = [page];
  }
  updateDoc(d.info.id, { selPages: sel });
  if (scroll) requestScroll(d.info.id, page);
}

export async function dropPages(d: DocView, from: number[], to: number) {
  const moving = [...from].sort((a, b) => a - b);
  if (moving.length === 1 && (moving[0] === to || moving[0] + 1 === to)) return;
  const before = moving.filter((p) => p < to).length;
  const target = to - before;
  const info = await edit("페이지 이동", () => api.movePages(d.info.id, moving, target));
  if (info) updateDoc(d.info.id, { selPages: moving.map((_, i) => target + i) });
}

function Thumbnails({ d }: { d: DocView }) {
  const ref = useRef<HTMLDivElement>(null);
  const width = Math.max(90, useApp((s) => s.settings.ui.leftWidth) - 60);
  useEffect(() => {
    const el = ref.current?.querySelector(".thumb.cur") as HTMLElement | null;
    el?.scrollIntoView({ block: "nearest" });
  }, [d.page]);
  return (
    <div className="thumbs" ref={ref}>
      {d.info.pages.map((_, i) => (
        <Thumb key={i} d={d} page={i} width={width} selected={d.selPages.includes(i)} onClick={(e) => selectThumb(d, i, e)} />
      ))}
      <EndDrop d={d} />
    </div>
  );
}

// ---------------------------------------------------------------- bookmarks
type Path = number[];
function getAt(items: OutlineItem[], path: Path): OutlineItem | null {
  let list = items;
  let it: OutlineItem | null = null;
  for (const i of path) {
    it = list[i];
    if (!it) return null;
    list = it.children;
  }
  return it;
}
function removeAt(items: OutlineItem[], path: Path): OutlineItem[] {
  const copy = structuredClone(items);
  const parent = path.length > 1 ? getAt(copy, path.slice(0, -1))!.children : copy;
  parent.splice(path[path.length - 1], 1);
  return copy;
}

function Bookmarks({ d }: { d: DocView }) {
  const [items, setItems] = useState<OutlineItem[] | null>(null);
  const [sel, setSel] = useState<Path | null>(null);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [renaming, setRenaming] = useState<string | null>(null);
  const rev = d.overlayVer;
  useEffect(() => {
    api.outline(d.info.id).then(setItems).catch(() => setItems([]));
  }, [d.info.id, rev]);
  const save = async (next: OutlineItem[]) => {
    setItems(next);
    await edit(null, () => api.setOutline(d.info.id, next));
  };
  const add = () => {
    const it: OutlineItem = { title: `${d.page + 1}페이지`, page: d.page, top: null, children: [] };
    const next = structuredClone(items ?? []);
    if (sel) {
      const parentPath = sel.slice(0, -1);
      const list = parentPath.length ? getAt(next, parentPath)!.children : next;
      list.splice(sel[sel.length - 1] + 1, 0, it);
      setSel([...parentPath, sel[sel.length - 1] + 1]);
      setRenaming([...parentPath, sel[sel.length - 1] + 1].join("."));
    } else {
      next.push(it);
      setSel([next.length - 1]);
      setRenaming(String(next.length - 1));
    }
    save(next);
  };
  const move = (dir: -1 | 1) => {
    if (!sel || !items) return;
    const next = structuredClone(items);
    const parentPath = sel.slice(0, -1);
    const list = parentPath.length ? getAt(next, parentPath)!.children : next;
    const i = sel[sel.length - 1];
    const j = i + dir;
    if (j < 0 || j >= list.length) return;
    [list[i], list[j]] = [list[j], list[i]];
    setSel([...parentPath, j]);
    save(next);
  };
  const indent = (dir: 1 | -1) => {
    if (!sel || !items) return;
    const next = structuredClone(items);
    const parentPath = sel.slice(0, -1);
    const list = parentPath.length ? getAt(next, parentPath)!.children : next;
    const i = sel[sel.length - 1];
    if (dir === 1) {
      if (i === 0) return;
      const [it] = list.splice(i, 1);
      list[i - 1].children.push(it);
      setSel([...parentPath, i - 1, list[i - 1].children.length - 1]);
    } else {
      if (!parentPath.length) return;
      const [it] = list.splice(i, 1);
      const gp = parentPath.slice(0, -1);
      const glist = gp.length ? getAt(next, gp)!.children : next;
      glist.splice(parentPath[parentPath.length - 1] + 1, 0, it);
      setSel([...gp, parentPath[parentPath.length - 1] + 1]);
    }
    save(next);
  };
  const render = (list: OutlineItem[], path: Path): React.ReactNode =>
    list.map((it, i) => {
      const p = [...path, i];
      const key = p.join(".");
      const isOpen = open.has(key);
      return (
        <div key={key}>
          <div className={"tree-item" + (sel && sel.join(".") === key ? " active" : "")} style={{ paddingLeft: 6 + path.length * 14 }} onClick={() => { setSel(p); if (it.page != null) gotoPage(it.page, it.top ?? undefined); }} onDoubleClick={() => setRenaming(key)}>
            {it.children.length ? (
              <span onClick={(e) => { e.stopPropagation(); const n = new Set(open); isOpen ? n.delete(key) : n.add(key); setOpen(n); }} style={{ display: "inline-flex" }}>
                {isOpen ? <I.ChevronDownRegular fontSize={12} /> : <I.ChevronRightRegular fontSize={12} />}
              </span>
            ) : (
              <span style={{ width: 12 }} />
            )}
            {renaming === key ? (
              <input
                autoFocus
                defaultValue={it.title}
                onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                  if (e.key === "Escape") setRenaming(null);
                }}
                onBlur={(e) => {
                  const v = e.target.value.trim();
                  setRenaming(null);
                  if (v && v !== it.title && items) {
                    const next = structuredClone(items);
                    getAt(next, p)!.title = v;
                    save(next);
                  }
                }}
              />
            ) : (
              <span style={{ overflow: "hidden", textOverflow: "ellipsis" }} title={it.title}>{it.title}</span>
            )}
          </div>
          {isOpen && it.children.length > 0 && render(it.children, p)}
        </div>
      );
    });
  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      <div className="row" style={{ gap: 0, padding: "4px 4px", borderBottom: "1px solid var(--t-EEE8F7)", flexWrap: "wrap" }}>
        <Tooltip content="현재 페이지에 북마크 추가" relationship="label"><Button size="small" appearance="subtle" icon={<I.BookmarkAddRegular />} onClick={add} /></Tooltip>
        <Tooltip content="이름 바꾸기" relationship="label"><Button size="small" appearance="subtle" icon={<I.RenameRegular />} disabled={!sel} onClick={() => sel && setRenaming(sel.join("."))} /></Tooltip>
        <Tooltip content="삭제" relationship="label"><Button size="small" appearance="subtle" icon={<I.DeleteRegular />} disabled={!sel} onClick={() => { if (sel && items) { save(removeAt(items, sel)); setSel(null); } }} /></Tooltip>
        <Tooltip content="위로" relationship="label"><Button size="small" appearance="subtle" icon={<I.ArrowUpRegular />} disabled={!sel} onClick={() => move(-1)} /></Tooltip>
        <Tooltip content="아래로" relationship="label"><Button size="small" appearance="subtle" icon={<I.ArrowDownRegular />} disabled={!sel} onClick={() => move(1)} /></Tooltip>
        <Tooltip content="하위로 (들여쓰기)" relationship="label"><Button size="small" appearance="subtle" icon={<I.ChevronRightRegular />} disabled={!sel} onClick={() => indent(1)} /></Tooltip>
        <Tooltip content="상위로 (내어쓰기)" relationship="label"><Button size="small" appearance="subtle" icon={<I.ChevronLeftRegular />} disabled={!sel} onClick={() => indent(-1)} /></Tooltip>
        <Tooltip content="자동 북마크" relationship="label"><Button size="small" appearance="subtle" icon={<I.WandRegular />} onClick={() => openDialog("auto-bookmark")} /></Tooltip>
      </div>
      <div style={{ flex: 1, overflow: "auto", padding: 4 }}>
        {items == null ? <Spinner size="tiny" /> : items.length === 0 ? <div className="muted" style={{ padding: 10 }}>북마크가 없습니다.<br />[자동 북마크]로 제목을 찾아 만들 수 있습니다.</div> : render(items, [])}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- comments
const KIND_LABEL: Record<string, string> = {
  highlight: "강조", area: "영역 강조", underline: "밑줄", strikeout: "취소선", squiggly: "구불구불한 선", caret: "삽입 기호", ink: "연필",
  freetext: "텍스트", square: "사각형", circle: "원", line: "선", polygon: "다각형", polyline: "연결선", note: "노트", stamp: "스탬프",
  file: "첨부 파일", link: "링크", distance: "거리 측정", perimeter: "둘레 측정", area_measure: "영역 측정",
};

function Comments({ d }: { d: DocView }) {
  const [list, setList] = useState<{ page: number; a: AnnotInfo }[] | null>(null);
  const [filter, setFilter] = useState("all");
  const key = d.info.pages.map((p) => p.rev).join(",");
  useEffect(() => {
    let alive = true;
    (async () => {
      const out: { page: number; a: AnnotInfo }[] = [];
      for (let p = 0; p < d.info.pages.length; p++) {
        const arr = await getAnnots(d.info.id, p, d.info.pages[p].rev).catch(() => []);
        for (const a of arr) if (a.subtype !== "Link") out.push({ page: p, a });
        if (!alive) return;
      }
      if (alive) setList(out);
    })();
    return () => {
      alive = false;
    };
  }, [d.info.id, key]);
  const kinds = Array.from(new Set((list ?? []).map((x) => x.a.model.kind)));
  const shown = (list ?? []).filter((x) => filter === "all" || x.a.model.kind === filter);
  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      <div className="row" style={{ padding: 6, borderBottom: "1px solid var(--t-EEE8F7)" }}>
        <Dropdown size="small" style={{ minWidth: 120 }} value={filter === "all" ? "모든 주석" : KIND_LABEL[filter] ?? filter} selectedOptions={[filter]} onOptionSelect={(_, v) => setFilter(v.optionValue as string)}>
          <Option value="all">모든 주석</Option>
          {kinds.map((k) => <Option key={k} value={k}>{KIND_LABEL[k] ?? k}</Option>)}
        </Dropdown>
        <span className="muted">{shown.length}개</span>
      </div>
      <div style={{ flex: 1, overflow: "auto" }}>
        {list == null && <div style={{ padding: 10 }}><Spinner size="tiny" label="주석을 불러오는 중" /></div>}
        {list != null && shown.length === 0 && <div className="muted" style={{ padding: 10 }}>주석이 없습니다.</div>}
        {shown.map(({ page, a }) => (
          <div key={page + a.id} className={"list-item" + (d.sel?.id === a.id ? " active" : "")} style={{ flexDirection: "column", alignItems: "stretch", gap: 2 }}
            onClick={() => { useApp.setState({ tool: "select" }); updateDoc(d.info.id, { sel: { kind: "annot", page, id: a.id } }); requestScroll(d.info.id, page, a.model.rect[1]); }}>
            <div className="row" style={{ justifyContent: "space-between" }}>
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <span style={{ width: 10, height: 10, borderRadius: 2, background: a.model.color, border: "1px solid rgba(0,0,0,.15)" }} />
                <b style={{ fontWeight: 600 }}>{KIND_LABEL[a.model.kind] ?? a.subtype}</b>
              </span>
              <span className="muted">{page + 1}쪽</span>
            </div>
            {(a.model.kind === "freetext" ? a.model.text : a.model.contents) && <div style={{ fontSize: 12, whiteSpace: "pre-wrap", color: "var(--t-3B2D55)", userSelect: "text" }}>{a.model.kind === "freetext" ? a.model.text : a.model.contents}</div>}
            <div className="muted">{a.model.author}{a.modified ? ` · ${fmtDate(a.modified)}` : ""}</div>
          </div>
        ))}
      </div>
    </div>
  );
}

function fmtDate(s: string) {
  const m = s.match(/D:(\d{4})(\d{2})(\d{2})(\d{2})?(\d{2})?/);
  if (!m) return s;
  return `${m[1]}-${m[2]}-${m[3]}${m[4] ? ` ${m[4]}:${m[5] ?? "00"}` : ""}`;
}

// ---------------------------------------------------------------- attachments
function Attachments({ d }: { d: DocView }) {
  const [list, setList] = useState<AttachmentInfo[] | null>(null);
  useEffect(() => {
    api.attachments(d.info.id).then(setList).catch(() => setList([]));
  }, [d.info.id, d.overlayVer]);
  return (
    <div>
      {list == null && <Spinner size="tiny" />}
      {list?.length === 0 && <div className="muted" style={{ padding: 10 }}>첨부 파일이 없습니다.<br />[주석] 탭의 [첨부 파일]로 추가할 수 있습니다.</div>}
      {list?.map((a, i) => (
        <div key={i} className="list-item" title={a.name}>
          <I.AttachRegular style={{ flex: "none" }} />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{a.name}</div>
            <div className="muted">{(a.size / 1024).toFixed(1)} KB{a.page != null ? ` · ${a.page + 1}쪽` : " · 문서"}</div>
          </div>
          <Tooltip content="열기" relationship="label"><Button size="small" appearance="subtle" icon={<I.OpenRegular />} onClick={async () => { try { const p = await api.attachmentTemp(d.info.id, a.source, a.name); openExternalFile(p); } catch (e) { toast(errMsg(e), "error"); } }} /></Tooltip>
          <Tooltip content="저장" relationship="label"><Button size="small" appearance="subtle" icon={<I.ArrowDownloadRegular />} onClick={async () => { const p = await pickSave(a.name, [{ name: "모든 파일", extensions: ["*"] }]); if (p) { try { await api.saveAttachment(d.info.id, a.source, a.name, p); toast("저장했습니다", "success"); } catch (e) { toast(errMsg(e), "error"); } } }} /></Tooltip>
        </div>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------- panel shell
type PanelId = "thumbs" | "bookmarks" | "comments" | "attachments" | "search" | "compare";
const PANELS: { id: PanelId; label: string; icon: React.ReactElement }[] = [
  { id: "thumbs", label: "페이지 썸네일", icon: <I.ImageMultipleRegular /> },
  { id: "bookmarks", label: "북마크", icon: <I.BookmarkRegular /> },
  { id: "comments", label: "주석", icon: <I.CommentRegular /> },
  { id: "attachments", label: "첨부 파일", icon: <I.AttachRegular /> },
  { id: "search", label: "검색", icon: <I.SearchRegular /> },
];
const COMPARE_PANEL = { id: "compare" as PanelId, label: "비교 결과", icon: <I.SplitVerticalRegular /> };

// ---------------------------------------------------------------- compare results
function ComparePanel() {
  const cmp = useApp((s) => s.compare);
  const docs = useApp((s) => s.docs);
  const [filter, setFilter] = useState<"all" | "insert" | "delete" | "replace">("all");
  const [cur, setCur] = useState(-1);
  if (!cmp) return <div className="muted" style={{ padding: 12 }}>[도구 → PDF 비교]로 두 문서를 비교하세요.</div>;
  const leftOpen = !!docs[cmp.left];
  const rightOpen = !!docs[cmp.right];
  const items = cmp.items.map((it, i) => ({ it, i })).filter(({ it }) => filter === "all" || it.kind === filter);
  const go = (i: number) => {
    const it = cmp.items[i];
    if (!it) return;
    setCur(i);
    if (leftOpen) requestScroll(cmp.left, it.old_page, Math.max(0, it.old_top - 40));
    if (rightOpen) requestScroll(cmp.right, it.new_page, Math.max(0, it.new_top - 40));
  };
  const step = (dir: 1 | -1) => {
    if (!items.length) return;
    const pos = items.findIndex((x) => x.i === cur);
    const next = items[(pos + dir + items.length) % items.length] ?? items[0];
    go(next.i);
  };
  const label = { insert: "추가", delete: "삭제", replace: "변경" } as const;
  const st = cmp.stats;
  return (
    <div className="compare-panel">
      <div className="compare-stats">
        <span className="cbadge ins">추가 {st.inserted}</span>
        <span className="cbadge del">삭제 {st.deleted}</span>
        <span className="cbadge rep">변경 {st.replaced}</span>
      </div>
      <div className="row" style={{ gap: 4, padding: "0 8px 6px" }}>
        <Dropdown size="small" style={{ minWidth: 90 }} value={{ all: "모두", insert: "추가", delete: "삭제", replace: "변경" }[filter]} selectedOptions={[filter]} onOptionSelect={(_, v) => setFilter(v.optionValue as typeof filter)}>
          <Option value="all">모두</Option><Option value="insert">추가</Option><Option value="delete">삭제</Option><Option value="replace">변경</Option>
        </Dropdown>
        <Button size="small" icon={<I.ArrowUpRegular />} onClick={() => step(-1)} title="이전 차이" />
        <Button size="small" icon={<I.ArrowDownRegular />} onClick={() => step(1)} title="다음 차이" />
        <div style={{ flex: 1 }} />
        <Button size="small" appearance="subtle" onClick={() => useApp.setState({ compare: null, left: "thumbs" })}>닫기</Button>
      </div>
      {(!leftOpen || !rightOpen) && <div className="muted" style={{ padding: "0 10px 6px", fontSize: 11.5 }}>비교 사본 중 하나가 닫혀 있습니다.</div>}
      <div className="compare-list">
        {items.length === 0 && <div className="muted" style={{ padding: 10 }}>차이가 없습니다.</div>}
        {items.map(({ it, i }) => (
          <div key={i} className={"citem" + (i === cur ? " on" : "")} onClick={() => go(i)}>
            <div className="row" style={{ gap: 6 }}>
              <span className={`cbadge ${it.kind === "insert" ? "ins" : it.kind === "delete" ? "del" : "rep"}`}>{label[it.kind]}</span>
              <span className="muted" style={{ fontSize: 11 }}>{it.kind === "insert" ? `새 ${it.new_page + 1}쪽` : it.kind === "delete" ? `이전 ${it.old_page + 1}쪽` : `${it.old_page + 1}쪽 → ${it.new_page + 1}쪽`}</span>
            </div>
            {it.old_text && <div className="ctext del">{it.old_text.length > 120 ? it.old_text.slice(0, 120) + "…" : it.old_text}</div>}
            {it.new_text && <div className="ctext ins">{it.new_text.length > 120 ? it.new_text.slice(0, 120) + "…" : it.new_text}</div>}
          </div>
        ))}
      </div>
    </div>
  );
}

export default function LeftPanel() {
  const left = useApp((s) => s.left);
  const hasCompare = useApp((s) => s.compare != null);
  const panels = hasCompare ? [...PANELS, COMPARE_PANEL] : PANELS;
  const d = useApp((s) => (s.active != null ? s.docs[s.active] : null));
  const width = useApp((s) => s.settings.ui.leftWidth);
  const drag = useRef<{ x: number; w: number } | null>(null);
  return (
    <>
      <div className="lrail">
        {panels.map((p) => (
          <Tooltip key={p.id} content={p.label} relationship="label" positioning="after">
            <button className={left === p.id ? "on" : ""} onClick={() => useApp.setState({ left: left === p.id ? null : p.id })}>{p.icon}</button>
          </Tooltip>
        ))}
      </div>
      {left && d && (
        <>
          <div className="lpanel" style={{ width }}>
            <div className="phead">
              <span>{panels.find((p) => p.id === left)?.label}</span>
              <Button size="small" appearance="subtle" icon={<I.DismissRegular />} onClick={() => useApp.setState({ left: null })} />
            </div>
            <div className="pbody">
              {left === "thumbs" && <Thumbnails d={d} />}
              {left === "bookmarks" && <Bookmarks d={d} />}
              {left === "comments" && <Comments d={d} />}
              {left === "attachments" && <Attachments d={d} />}
              {left === "search" && <SearchPanel d={d} />}
              {left === "compare" && <ComparePanel />}
            </div>
          </div>
          <div
            className="resizer"
            onPointerDown={(e) => { drag.current = { x: e.clientX, w: width }; (e.target as HTMLElement).setPointerCapture(e.pointerId); }}
            onPointerMove={(e) => { if (drag.current) saveSettings({ ui: { ...useApp.getState().settings.ui, leftWidth: Math.max(160, Math.min(520, drag.current.w + e.clientX - drag.current.x)) } }); }}
            onPointerUp={() => (drag.current = null)}
          />
        </>
      )}
    </>
  );
}

export { confirmBox };
