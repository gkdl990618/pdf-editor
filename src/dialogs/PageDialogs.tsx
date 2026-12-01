import React, { useEffect, useState } from "react";
import { Field, Input, Dropdown, Option, Checkbox, RadioGroup, Radio, Button, Slider, SpinButton, Spinner } from "@fluentui/react-components";
import * as I from "@fluentui/react-icons";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, errMsg, pageUrl, type Rect, type LabelRange, type DocProps, type CompressOpts, type OutlineItem } from "../api";
import { useApp, activeDoc, applyInfo, addDoc, toast, run, closeDialog, updateDoc, saveSettings, type DocView } from "../store";
import { edit, pickPdf, pickFiles, pickFolder, pickSave, IMAGE_FILTER, reveal, selectedPagesOrCurrent, openExternalFile, printPages } from "../actions";
import { PageRangeField, parseRanges, toRanges, PAGE_SIZES, mm, pt, fmtBytes, Section } from "../components/common";
import { Dlg } from "./Dlg";

function useDoc(): DocView {
  return useApp((s) => s.docs[s.active!]);
}

function defRange(d: DocView) {
  return d.selPages.length ? toRanges(d.selPages) : String(d.page + 1);
}

export function ExtractDialog() {
  const d = useDoc();
  const [range, setRange] = useState(defRange(d));
  const [subset, setSubset] = useState("all");
  const [del, setDel] = useState(false);
  return (
    <Dlg title="페이지 추출" okLabel="추출" onOk={async () => {
      let pages = parseRanges(range, d.info.pages.length);
      if (subset === "odd") pages = pages.filter((p) => p % 2 === 0);
      if (subset === "even") pages = pages.filter((p) => p % 2 === 1);
      if (!pages.length) { toast("추출할 페이지가 없습니다", "error"); return false; }
      if (del && pages.length >= d.info.pages.length) { toast("모든 페이지를 추출 후 삭제할 수는 없습니다", "error"); return false; }
      const src = d.info.id;
      const info = await run("페이지를 추출하는 중", () => api.extractPages(src, pages, del));
      if (!info) return false;
      if (del) { const si = await api.info(src); applyInfo(si); }
      addDoc(info);
      toast("추출한 페이지를 새 문서로 열었습니다. 저장하려면 [저장]을 누르세요.", "success");
    }}>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
      <Field label="범위 안에서">
        <RadioGroup layout="horizontal" value={subset} onChange={(_, v) => setSubset(v.value)}>
          <Radio value="all" label="모든 페이지" /><Radio value="odd" label="홀수 페이지만" /><Radio value="even" label="짝수 페이지만" />
        </RadioGroup>
      </Field>
      <Checkbox label="추출 후 원본에서 페이지 삭제" checked={del} onChange={(_, v) => setDel(!!v.checked)} />
    </Dlg>
  );
}

export function SplitDialog() {
  const d = useDoc();
  const [mode, setMode] = useState("every");
  const [value, setValue] = useState("1");
  const [dir, setDir] = useState<string>(d.info.path ? d.info.path.replace(/[\\/][^\\/]*$/, "") : "");
  const [base, setBase] = useState(d.info.name.replace(/\.pdf$/i, ""));
  const [result, setResult] = useState<string[] | null>(null);
  if (result)
    return (
      <Dlg title="PDF 분할 완료" hideOk>
        <div style={{ marginBottom: 10 }}>{result.length}개 파일로 분할했습니다.</div>
        <div className="muted" style={{ maxHeight: 160, overflow: "auto", marginBottom: 10 }}>{result.map((r) => <div key={r}>{r}</div>)}</div>
        <Button icon={<I.FolderOpenRegular />} onClick={() => result[0] && reveal(result[0])}>폴더 열기</Button>
      </Dlg>
    );
  return (
    <Dlg title="PDF 분할" okLabel="분할" onOk={async () => {
      if (!dir) { toast("저장 위치를 선택하세요", "error"); return false; }
      const r = await run("분할하는 중", () => api.splitDocument(d.info.id, { mode, value, out_dir: dir, base_name: base || "분할" }));
      if (r) setResult(r);
      return false;
    }}>
      <Field label="분할 유형">
        <RadioGroup value={mode} onChange={(_, v) => { setMode(v.value); setValue(v.value === "every" ? "1" : v.value === "size" ? "5" : v.value === "ranges" ? "1-3; 4-" : ""); }}>
          <Radio value="every" label="페이지 수 기준 (N쪽마다)" />
          <Radio value="size" label="파일 크기 기준 (MB)" />
          <Radio value="bookmarks" label="최상위 북마크 기준" />
          <Radio value="ranges" label="페이지 범위 지정 (세미콜론으로 구분)" />
        </RadioGroup>
      </Field>
      {mode !== "bookmarks" && <Field label={mode === "every" ? "페이지 수" : mode === "size" ? "최대 크기 (MB)" : "범위 (예: 1-3; 4-6; 7-)"}><Input value={value} onChange={(_, v) => setValue(v.value)} /></Field>}
      <Field label="파일 이름"><Input value={base} onChange={(_, v) => setBase(v.value)} contentAfter={<span className="muted">_01.pdf</span>} /></Field>
      <Field label="저장 위치">
        <div className="row"><Input value={dir} readOnly style={{ flex: 1 }} /><Button onClick={async () => { const f = await pickFolder(); if (f) setDir(f); }}>찾아보기</Button></div>
      </Field>
    </Dlg>
  );
}

export function PageSplitDialog() {
  const d = useDoc();
  const [range, setRange] = useState(defRange(d));
  const [vert, setVert] = useState<number[]>([0.5]);
  const [horiz, setHoriz] = useState<number[]>([]);
  const pm = d.info.pages[d.page];
  const W = 220, H = (W * pm.h) / pm.w;
  return (
    <Dlg title="페이지 분할" width={560} onOk={async () => {
      const pages = parseRanges(range, d.info.pages.length);
      if (!vert.length && !horiz.length) { toast("분할선을 추가하세요", "error"); return false; }
      const info = await edit("페이지를 분할하는 중", () => api.splitPageRegions(d.info.id, pages, vert, horiz));
      return !!info;
    }}>
      <div className="row" style={{ alignItems: "flex-start", gap: 18 }}>
        <div style={{ position: "relative", width: W, height: H, boxShadow: "0 1px 4px rgba(0,0,0,.25)", flex: "none" }}>
          <img src={`${convertFileSrc(`${d.info.id}_${d.page}_${Math.round((W / pm.w) * 2000)}_${pm.rev}_1`, "pdfpage")}`} style={{ width: "100%", height: "100%" }} alt="" />
          {vert.map((v, i) => <div key={"v" + i} style={{ position: "absolute", top: 0, bottom: 0, left: v * W, borderLeft: "2px dashed #E53935" }} />)}
          {horiz.map((v, i) => <div key={"h" + i} style={{ position: "absolute", left: 0, right: 0, top: v * H, borderTop: "2px dashed #E53935" }} />)}
        </div>
        <div style={{ flex: 1 }}>
          <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
          <Section title="세로 분할선 (왼쪽 → 오른쪽 %)">
            {vert.map((v, i) => (
              <div className="row" key={i}><Slider min={5} max={95} value={Math.round(v * 100)} onChange={(_, x) => setVert(vert.map((y, j) => (j === i ? x.value / 100 : y)))} /><span className="muted">{Math.round(v * 100)}%</span><Button size="small" appearance="subtle" icon={<I.DeleteRegular />} onClick={() => setVert(vert.filter((_, j) => j !== i))} /></div>
            ))}
            <Button size="small" icon={<I.AddRegular />} onClick={() => setVert([...vert, 0.5])}>세로 분할선 추가</Button>
          </Section>
          <Section title="가로 분할선 (위 → 아래 %)">
            {horiz.map((v, i) => (
              <div className="row" key={i}><Slider min={5} max={95} value={Math.round(v * 100)} onChange={(_, x) => setHoriz(horiz.map((y, j) => (j === i ? x.value / 100 : y)))} /><span className="muted">{Math.round(v * 100)}%</span><Button size="small" appearance="subtle" icon={<I.DeleteRegular />} onClick={() => setHoriz(horiz.filter((_, j) => j !== i))} /></div>
            ))}
            <Button size="small" icon={<I.AddRegular />} onClick={() => setHoriz([...horiz, 0.5])}>가로 분할선 추가</Button>
          </Section>
          <div className="muted">스캔한 두 쪽 펼침면을 한 쪽씩 나눌 때 사용합니다.</div>
        </div>
      </div>
    </Dlg>
  );
}

export function InsertDialog({ mode: initial, at: atProp }: { mode?: string; at?: number }) {
  const d = useDoc();
  const [mode, setMode] = useState(initial ?? "blank");
  const [where, setWhere] = useState(atProp != null ? "end" : "after");
  const [pageNo, setPageNo] = useState(String((d.selPages.length ? Math.max(...d.selPages) : d.page) + 1));
  const [count, setCount] = useState(1);
  const [size, setSize] = useState("same");
  const [file, setFile] = useState<string | null>(null);
  const [srcRange, setSrcRange] = useState("");
  const n = d.info.pages.length;
  const at = () => {
    const p = Math.max(1, Math.min(n, parseInt(pageNo) || 1));
    return where === "first" ? 0 : where === "end" ? n : where === "before" ? p - 1 : p;
  };
  return (
    <Dlg title="페이지 삽입" okLabel="삽입" onOk={async () => {
      if (mode === "blank") {
        const cur = d.info.pages[d.page];
        const ps = size === "same" ? { w: cur.rot % 180 ? cur.h : cur.w, h: cur.rot % 180 ? cur.w : cur.h } : PAGE_SIZES.find((x) => x.name === size)!;
        return !!(await edit("빈 페이지 삽입", () => api.insertBlank(d.info.id, at(), ps.w, ps.h, count)));
      }
      if (!file) { toast("삽입할 파일을 선택하세요", "error"); return false; }
      return !!(await edit("페이지를 삽입하는 중", () => api.insertPdf(d.info.id, file, mode === "pdf" ? srcRange : "", at())));
    }}>
      <Field label="삽입할 내용">
        <RadioGroup layout="horizontal" value={mode} onChange={(_, v) => { setMode(v.value); setFile(null); }}>
          <Radio value="blank" label="빈 페이지" /><Radio value="pdf" label="PDF에서" /><Radio value="image" label="이미지에서" />
        </RadioGroup>
      </Field>
      {mode === "blank" && (
        <div className="row" style={{ marginBottom: 10 }}>
          <Field label="페이지 수"><SpinButton value={count} min={1} max={500} onChange={(_, v) => setCount(v.value ?? (parseInt(v.displayValue ?? "1") || 1))} style={{ width: 90 }} /></Field>
          <Field label="크기">
            <Dropdown value={size === "same" ? "현재 페이지와 같게" : size} selectedOptions={[size]} onOptionSelect={(_, v) => setSize(v.optionValue as string)} style={{ minWidth: 200 }}>
              <Option value="same">현재 페이지와 같게</Option>
              {PAGE_SIZES.map((p) => <Option key={p.name} value={p.name}>{p.name}</Option>)}
            </Dropdown>
          </Field>
        </div>
      )}
      {mode !== "blank" && (
        <Field label="파일">
          <div className="row">
            <Input value={file ?? ""} readOnly style={{ flex: 1 }} placeholder="파일을 선택하세요" />
            <Button onClick={async () => { const f = mode === "pdf" ? await pickPdf(false) : await pickFiles(IMAGE_FILTER, false); if (f[0]) setFile(f[0]); }}>찾아보기</Button>
          </div>
        </Field>
      )}
      {mode === "pdf" && <Field label="가져올 페이지 (비우면 전체)"><Input value={srcRange} onChange={(_, v) => setSrcRange(v.value)} placeholder="예: 1-3, 5" /></Field>}
      <Field label="위치">
        <div className="row">
          <Dropdown value={{ first: "맨 앞", before: "다음 페이지의 앞", after: "다음 페이지의 뒤", end: "맨 뒤" }[where]} selectedOptions={[where]} onOptionSelect={(_, v) => setWhere(v.optionValue as string)} style={{ minWidth: 160 }}>
            <Option value="first">맨 앞</Option><Option value="before">다음 페이지의 앞</Option><Option value="after">다음 페이지의 뒤</Option><Option value="end">맨 뒤</Option>
          </Dropdown>
          {(where === "before" || where === "after") && <Input value={pageNo} onChange={(_, v) => setPageNo(v.value)} style={{ width: 70 }} contentAfter={<span className="muted">쪽</span>} />}
        </div>
      </Field>
    </Dlg>
  );
}

export function CropDialog({ rect, page }: { rect?: Rect; page?: number }) {
  const d = useDoc();
  const p = page ?? d.page;
  const pm = d.info.pages[p];
  const init = rect ? [rect[0], rect[1], pm.w - rect[2], pm.h - rect[3]] : [0, 0, 0, 0];
  const [m, setM] = useState(init.map((v) => +mm(Math.max(0, v)).toFixed(1)));
  const [range, setRange] = useState(rect ? String(p + 1) : defRange(d));
  const labels = ["왼쪽", "위", "오른쪽", "아래"];
  return (
    <Dlg title="자르기" onOk={async () => {
      const pages = parseRanges(range, d.info.pages.length);
      const margins = m.map((v) => pt(v)) as Rect;
      return !!(await edit("자르기", () => api.cropPages(d.info.id, pages, margins, null)));
    }}>
      <div className="muted" style={{ marginBottom: 10 }}>잘라낼 여백을 mm 단위로 입력합니다. 현재 보이는 영역 기준입니다. ({mm(pm.w).toFixed(0)} × {mm(pm.h).toFixed(0)} mm)</div>
      <div className="row wrap" style={{ marginBottom: 10 }}>
        {labels.map((l, i) => (
          <Field key={l} label={`${l} (mm)`}><Input type="number" value={String(m[i])} onChange={(_, v) => setM(m.map((x, j) => (j === i ? parseFloat(v.value) || 0 : x)))} style={{ width: 90 }} /></Field>
        ))}
      </div>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
      <div className="muted">팁: [홈] 탭의 [자르기] 도구로 페이지 위에서 영역을 드래그해도 됩니다.</div>
    </Dlg>
  );
}

export function RotateDialog() {
  const d = useDoc();
  const [dir, setDir] = useState("90");
  const [range, setRange] = useState(defRange(d));
  const [subset, setSubset] = useState("all");
  return (
    <Dlg title="페이지 회전" onOk={async () => {
      let pages = parseRanges(range, d.info.pages.length);
      if (subset === "odd") pages = pages.filter((p) => p % 2 === 0);
      if (subset === "even") pages = pages.filter((p) => p % 2 === 1);
      if (subset === "portrait") pages = pages.filter((p) => d.info.pages[p].h >= d.info.pages[p].w);
      if (subset === "landscape") pages = pages.filter((p) => d.info.pages[p].w > d.info.pages[p].h);
      if (!pages.length) { toast("회전할 페이지가 없습니다", "error"); return false; }
      return !!(await edit("페이지 회전", () => api.rotatePages(d.info.id, pages, parseInt(dir))));
    }}>
      <Field label="방향">
        <RadioGroup value={dir} onChange={(_, v) => setDir(v.value)}>
          <Radio value="90" label="시계 방향 90°" /><Radio value="-90" label="시계 반대 방향 90°" /><Radio value="180" label="180°" />
        </RadioGroup>
      </Field>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
      <Field label="범위 안에서">
        <Dropdown value={{ all: "모든 페이지", odd: "홀수 페이지", even: "짝수 페이지", portrait: "세로 페이지", landscape: "가로 페이지" }[subset]} selectedOptions={[subset]} onOptionSelect={(_, v) => setSubset(v.optionValue as string)}>
          <Option value="all">모든 페이지</Option><Option value="odd">홀수 페이지</Option><Option value="even">짝수 페이지</Option><Option value="portrait">세로 페이지</Option><Option value="landscape">가로 페이지</Option>
        </Dropdown>
      </Field>
    </Dlg>
  );
}

export function ResizeDialog() {
  const d = useDoc();
  const cur = d.info.pages[d.page];
  const [size, setSize] = useState(PAGE_SIZES[0].name);
  const [cw, setCw] = useState(+mm(cur.w).toFixed(1));
  const [ch, setCh] = useState(+mm(cur.h).toFixed(1));
  const [orient, setOrient] = useState(cur.w > cur.h ? "landscape" : "portrait");
  const [mode, setMode] = useState("fit");
  const [range, setRange] = useState("");
  return (
    <Dlg title="페이지 크기" onOk={async () => {
      let w: number, h: number;
      if (size === "custom") { w = pt(cw); h = pt(ch); } else { const p = PAGE_SIZES.find((x) => x.name === size)!; w = p.w; h = p.h; }
      if (orient === "landscape" && h > w) [w, h] = [h, w];
      if (orient === "portrait" && w > h) [w, h] = [h, w];
      const pages = parseRanges(range, d.info.pages.length);
      return !!(await edit("페이지 크기를 바꾸는 중", () => api.resizePages(d.info.id, pages, w, h, mode)));
    }}>
      <div className="muted" style={{ marginBottom: 10 }}>현재 페이지 크기: {mm(cur.w).toFixed(1)} × {mm(cur.h).toFixed(1)} mm</div>
      <Field label="페이지 크기">
        <Dropdown value={size === "custom" ? "사용자 지정" : size} selectedOptions={[size]} onOptionSelect={(_, v) => setSize(v.optionValue as string)}>
          {PAGE_SIZES.map((p) => <Option key={p.name} value={p.name}>{p.name}</Option>)}
          <Option value="custom">사용자 지정</Option>
        </Dropdown>
      </Field>
      {size === "custom" && (
        <div className="row" style={{ marginBottom: 10 }}>
          <Field label="너비 (mm)"><Input type="number" value={String(cw)} onChange={(_, v) => setCw(parseFloat(v.value) || 0)} style={{ width: 100 }} /></Field>
          <Field label="높이 (mm)"><Input type="number" value={String(ch)} onChange={(_, v) => setCh(parseFloat(v.value) || 0)} style={{ width: 100 }} /></Field>
        </div>
      )}
      <Field label="방향">
        <RadioGroup layout="horizontal" value={orient} onChange={(_, v) => setOrient(v.value)}><Radio value="portrait" label="세로" /><Radio value="landscape" label="가로" /></RadioGroup>
      </Field>
      <Field label="내용 배치">
        <RadioGroup layout="horizontal" value={mode} onChange={(_, v) => setMode(v.value)}><Radio value="fit" label="크기에 맞게 확대/축소" /><Radio value="none" label="원래 크기로 가운데 배치" /></RadioGroup>
      </Field>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
    </Dlg>
  );
}

export function ReplaceDialog() {
  const d = useDoc();
  const [range, setRange] = useState(defRange(d));
  const [file, setFile] = useState<string | null>(null);
  const [src, setSrc] = useState("1");
  return (
    <Dlg title="페이지 바꾸기" okLabel="바꾸기" onOk={async () => {
      if (!file) { toast("대상 PDF를 선택하세요", "error"); return false; }
      const pages = parseRanges(range, d.info.pages.length);
      return !!(await edit("페이지를 바꾸는 중", () => api.replacePages(d.info.id, pages, file, src)));
    }}>
      <Field label="현재 문서에서 바꿀 페이지"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
      <Field label="대상 파일">
        <div className="row"><Input value={file ?? ""} readOnly style={{ flex: 1 }} placeholder="PDF 파일 선택" /><Button onClick={async () => { const f = await pickPdf(false); if (f[0]) setFile(f[0]); }}>찾아보기</Button></div>
      </Field>
      <Field label="대상 파일에서 가져올 페이지"><Input value={src} onChange={(_, v) => setSrc(v.value)} placeholder="예: 1-3" /></Field>
    </Dlg>
  );
}

export function LabelsDialog() {
  const d = useDoc();
  const [ranges, setRanges] = useState<LabelRange[] | null>(null);
  useEffect(() => {
    api.getLabels(d.info.id).then((r) => setRanges(r.length ? r : [{ start: 0, style: "D", prefix: "", first: 1 }])).catch(() => setRanges([]));
  }, []);
  const styles: [string, string][] = [["D", "1, 2, 3"], ["r", "i, ii, iii"], ["R", "I, II, III"], ["a", "a, b, c"], ["A", "A, B, C"], ["", "없음 (접두사만)"]];
  const n = d.info.pages.length;
  return (
    <Dlg title="페이지 레이블" width={620} onOk={async () => !!ranges && !!(await edit("페이지 레이블", () => api.setLabels(d.info.id, ranges)))}>
      <div className="muted" style={{ marginBottom: 10 }}>각 구간의 시작 페이지부터 다음 구간 전까지 같은 번호 스타일이 적용됩니다. (예: 목차는 i, ii / 본문은 1, 2)</div>
      {ranges == null ? <Spinner size="tiny" /> : ranges.map((r, i) => (
        <div className="row" key={i} style={{ marginBottom: 6 }}>
          <Input style={{ width: 80 }} type="number" value={String(r.start + 1)} onChange={(_, v) => setRanges(ranges.map((x, j) => (j === i ? { ...x, start: Math.max(0, Math.min(n - 1, (parseInt(v.value) || 1) - 1)) } : x)))} contentAfter={<span className="muted">쪽부터</span>} />
          <Dropdown style={{ minWidth: 130 }} value={styles.find((s) => s[0] === r.style)?.[1]} selectedOptions={[r.style]} onOptionSelect={(_, v) => setRanges(ranges.map((x, j) => (j === i ? { ...x, style: v.optionValue as string } : x)))}>
            {styles.map(([k, l]) => <Option key={k} value={k}>{l}</Option>)}
          </Dropdown>
          <Input style={{ width: 90 }} placeholder="접두사" value={r.prefix} onChange={(_, v) => setRanges(ranges.map((x, j) => (j === i ? { ...x, prefix: v.value } : x)))} />
          <Input style={{ width: 80 }} type="number" value={String(r.first)} onChange={(_, v) => setRanges(ranges.map((x, j) => (j === i ? { ...x, first: Math.max(1, parseInt(v.value) || 1) } : x)))} contentBefore={<span className="muted">시작</span>} />
          <Button appearance="subtle" icon={<I.DeleteRegular />} onClick={() => setRanges(ranges.filter((_, j) => j !== i))} />
        </div>
      ))}
      <Button size="small" icon={<I.AddRegular />} onClick={() => setRanges([...(ranges ?? []), { start: d.page, style: "D", prefix: "", first: 1 }])}>구간 추가</Button>
    </Dlg>
  );
}

export function BoxesDialog() {
  const d = useDoc();
  const [which, setWhich] = useState("crop");
  const [boxes, setBoxes] = useState<Record<string, Rect> | null>(null);
  const [m, setM] = useState([0, 0, 0, 0]);
  const [range, setRange] = useState(defRange(d));
  useEffect(() => {
    api.getBoxes(d.info.id, d.page).then(setBoxes).catch(() => setBoxes({}));
  }, []);
  useEffect(() => {
    if (!boxes) return;
    const media = boxes.media;
    const b = boxes[which] ?? media;
    if (!media || !b) return;
    // margins relative to the media box (unrotated)
    setM([b[0] - media[0], media[3] - b[3], media[2] - b[2], b[1] - media[1]].map((v) => +mm(Math.max(0, v)).toFixed(1)));
  }, [which, boxes]);
  const names: Record<string, string> = { crop: "자르기 상자 (CropBox)", trim: "재단 상자 (TrimBox)", bleed: "도련 상자 (BleedBox)", art: "아트 상자 (ArtBox)", media: "미디어 상자 (MediaBox)" };
  const media = boxes?.media;
  return (
    <Dlg title="페이지 박스" onOk={async () => {
      const pages = parseRanges(range, d.info.pages.length);
      return !!(await edit("페이지 박스", () => api.setBox(d.info.id, pages, which, m.map((v) => pt(v)) as Rect)));
    }}>
      <Field label="적용할 상자">
        <Dropdown value={names[which]} selectedOptions={[which]} onOptionSelect={(_, v) => setWhich(v.optionValue as string)}>
          {Object.entries(names).map(([k, l]) => <Option key={k} value={k}>{l}</Option>)}
        </Dropdown>
      </Field>
      {media && <div className="muted" style={{ marginBottom: 8 }}>미디어 상자 크기: {mm(media[2] - media[0]).toFixed(1)} × {mm(media[3] - media[1]).toFixed(1)} mm · 여백은 미디어 상자 기준(mm)</div>}
      <div className="row wrap" style={{ marginBottom: 10 }}>
        {["왼쪽", "위", "오른쪽", "아래"].map((l, i) => (
          <Field key={l} label={`${l} 여백`}><Input type="number" value={String(m[i])} onChange={(_, v) => setM(m.map((x, j) => (j === i ? parseFloat(v.value) || 0 : x)))} style={{ width: 90 }} /></Field>
        ))}
      </div>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
    </Dlg>
  );
}

export function MergeDialog() {
  const [items, setItems] = useState<{ path: string; ranges: string }[]>([]);
  const [bookmarks, setBookmarks] = useState(true);
  const [saveTo, setSaveTo] = useState<string | null>(null);
  const cur = activeDoc();
  const add = async () => {
    const f = await pickFiles([{ name: "PDF 및 이미지", extensions: ["pdf", "png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"] }], true);
    setItems([...items, ...f.map((p) => ({ path: p, ranges: "" }))]);
  };
  const move = (i: number, dir: number) => {
    const j = i + dir;
    if (j < 0 || j >= items.length) return;
    const n = [...items];
    [n[i], n[j]] = [n[j], n[i]];
    setItems(n);
  };
  return (
    <Dlg title="PDF 병합" width={640} okLabel="병합" okDisabled={items.length < 1} onOk={async () => {
      const info = await run("병합하는 중", () => api.merge(items, bookmarks, saveTo));
      if (!info) return false;
      addDoc(info);
      toast(saveTo ? "병합한 파일을 저장하고 열었습니다" : "병합한 문서를 열었습니다. [저장]으로 파일을 저장하세요.", "success");
    }}>
      <div className="row" style={{ marginBottom: 8 }}>
        <Button icon={<I.AddRegular />} onClick={add}>파일 추가</Button>
        {cur?.info.path && <Button onClick={() => setItems([...items, { path: cur.info.path!, ranges: "" }])}>현재 문서 추가</Button>}
        <span className="muted">PDF와 이미지를 함께 병합할 수 있습니다.</span>
      </div>
      <div style={{ border: "1px solid var(--t-E4DCF4)", borderRadius: 6, minHeight: 160, maxHeight: 300, overflow: "auto", marginBottom: 10 }}>
        {items.length === 0 && <div className="muted" style={{ padding: 14 }}>[파일 추가]를 눌러 병합할 파일을 고르세요.</div>}
        {items.map((it, i) => (
          <div key={i} className="list-item" style={{ cursor: "default" }}>
            <span className="muted" style={{ width: 18 }}>{i + 1}</span>
            <I.DocumentPdfRegular style={{ color: "#C62828", flex: "none" }} />
            <span style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }} title={it.path}>{it.path.split(/[\\/]/).pop()}</span>
            <Input size="small" style={{ width: 110 }} placeholder="전체 페이지" value={it.ranges} onChange={(_, v) => setItems(items.map((x, j) => (j === i ? { ...x, ranges: v.value } : x)))} />
            <Button size="small" appearance="subtle" icon={<I.ArrowUpRegular />} onClick={() => move(i, -1)} />
            <Button size="small" appearance="subtle" icon={<I.ArrowDownRegular />} onClick={() => move(i, 1)} />
            <Button size="small" appearance="subtle" icon={<I.DeleteRegular />} onClick={() => setItems(items.filter((_, j) => j !== i))} />
          </div>
        ))}
      </div>
      <Checkbox label="파일마다 북마크 추가" checked={bookmarks} onChange={(_, v) => setBookmarks(!!v.checked)} />
      <Field label="저장 위치 (비우면 새 문서로 열기만 함)">
        <div className="row"><Input value={saveTo ?? ""} readOnly style={{ flex: 1 }} placeholder="새 문서로 열기" /><Button onClick={async () => { const p = await pickSave("병합된 문서.pdf"); if (p) setSaveTo(p); }}>찾아보기</Button>{saveTo && <Button appearance="subtle" icon={<I.DismissRegular />} onClick={() => setSaveTo(null)} />}</div>
      </Field>
    </Dlg>
  );
}

export const PRESETS: Record<string, CompressOpts> = {
  low: { images: false, max_dim: 4000, quality: 90, remove_metadata: false, object_streams: true },
  medium: { images: true, max_dim: 2000, quality: 75, remove_metadata: false, object_streams: true },
  high: { images: true, max_dim: 1400, quality: 60, remove_metadata: true, object_streams: true },
};

export function CompressDialog() {
  const cur = activeDoc();
  const [target, setTarget] = useState<"current" | "files">(cur ? "current" : "files");
  const [files, setFiles] = useState<string[]>([]);
  const [level, setLevel] = useState("medium");
  const [o, setO] = useState<CompressOpts>(PRESETS.medium);
  const [results, setResults] = useState<{ before: number; after: number; path: string }[] | null>(null);
  if (results)
    return (
      <Dlg title="PDF 압축 완료" hideOk>
        {results.map((r) => (
          <div key={r.path} style={{ marginBottom: 10 }}>
            <div style={{ fontWeight: 600 }}>{r.path.split(/[\\/]/).pop()}</div>
            <div>{fmtBytes(r.before)} → <b>{fmtBytes(r.after)}</b> ({r.before ? Math.round((1 - r.after / r.before) * 100) : 0}% 감소)</div>
          </div>
        ))}
        <div className="row">
          <Button icon={<I.FolderOpenRegular />} onClick={() => results[0] && reveal(results[0].path)}>폴더 열기</Button>
          <Button icon={<I.OpenRegular />} onClick={async () => { closeDialog(); const { openPath } = await import("../store"); for (const r of results) await openPath(r.path); }}>파일 열기</Button>
        </div>
      </Dlg>
    );
  return (
    <Dlg title="PDF 압축" width={520} okLabel="압축" onOk={async () => {
      if (target === "current" && cur) {
        const p = await pickSave(`${cur.info.name.replace(/\.pdf$/i, "")}_압축.pdf`);
        if (!p) return false;
        const r = await run("압축하는 중", () => api.compressOpen(cur.info.id, o, p));
        if (r) setResults([r]);
        return false;
      }
      if (!files.length) { toast("압축할 파일을 추가하세요", "error"); return false; }
      const dir = await pickFolder();
      if (!dir) return false;
      const r = await run("압축하는 중", () => api.compressFiles(files, o, dir, "_압축"));
      if (r) setResults(r);
      return false;
    }}>
      <Field label="대상">
        <RadioGroup layout="horizontal" value={target} onChange={(_, v) => setTarget(v.value as "current" | "files")}>
          <Radio value="current" label="현재 문서" disabled={!cur} /><Radio value="files" label="여러 파일 일괄" />
        </RadioGroup>
      </Field>
      {target === "files" && (
        <div style={{ marginBottom: 10 }}>
          <Button size="small" icon={<I.AddRegular />} onClick={async () => setFiles([...files, ...(await pickPdf(true))])}>파일 추가</Button>
          <div className="muted" style={{ marginTop: 6, maxHeight: 100, overflow: "auto" }}>{files.map((f) => <div key={f}>{f}</div>)}</div>
        </div>
      )}
      <Field label="압축 수준">
        <RadioGroup value={level} onChange={(_, v) => { setLevel(v.value); if (PRESETS[v.value]) setO(PRESETS[v.value]); }}>
          <Radio value="low" label="낮음 - 화질 유지, 구조만 최적화" />
          <Radio value="medium" label="보통 - 이미지 2000px, 품질 75 (권장)" />
          <Radio value="high" label="높음 - 이미지 1400px, 품질 60, 메타데이터 제거" />
          <Radio value="custom" label="사용자 지정" />
        </RadioGroup>
      </Field>
      {level === "custom" && (
        <div style={{ paddingLeft: 10 }}>
          <Checkbox label="이미지 최적화" checked={o.images} onChange={(_, v) => setO({ ...o, images: !!v.checked })} />
          <div className="row"><span className="muted" style={{ width: 120 }}>이미지 최대 크기</span><Slider min={600} max={4000} step={100} value={o.max_dim} onChange={(_, v) => setO({ ...o, max_dim: v.value })} /><span className="muted">{o.max_dim}px</span></div>
          <div className="row"><span className="muted" style={{ width: 120 }}>JPEG 품질</span><Slider min={30} max={95} value={o.quality} onChange={(_, v) => setO({ ...o, quality: v.value })} /><span className="muted">{o.quality}</span></div>
          <Checkbox label="메타데이터·썸네일 제거" checked={o.remove_metadata} onChange={(_, v) => setO({ ...o, remove_metadata: !!v.checked })} />
        </div>
      )}
    </Dlg>
  );
}

export function ExportImagesDialog() {
  const d = useDoc();
  const [range, setRange] = useState("");
  const [fmt, setFmt] = useState("png");
  const [dpi, setDpi] = useState(150);
  return (
    <Dlg title="이미지로 변환" okLabel="변환" onOk={async () => {
      const dir = await pickFolder();
      if (!dir) return false;
      const pages = parseRanges(range, d.info.pages.length);
      const r = await run(`${pages.length}개 페이지를 이미지로 저장하는 중`, () => api.exportImages(d.info.id, pages, fmt, dpi, dir));
      if (r) toast(`${r.length}개 이미지를 저장했습니다`, "success", { label: "폴더 열기", run: () => reveal(r[0]) });
      return !!r;
    }}>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
      <Field label="형식"><RadioGroup layout="horizontal" value={fmt} onChange={(_, v) => setFmt(v.value)}><Radio value="png" label="PNG" /><Radio value="jpg" label="JPG" /></RadioGroup></Field>
      <Field label="해상도">
        <Dropdown value={`${dpi} DPI`} selectedOptions={[String(dpi)]} onOptionSelect={(_, v) => setDpi(parseInt(v.optionValue as string))}>
          {[72, 96, 150, 200, 300, 600].map((x) => <Option key={x} value={String(x)}>{`${x} DPI`}</Option>)}
        </Dropdown>
      </Field>
    </Dlg>
  );
}

export function ExportTextDialog() {
  const d = useDoc();
  const [range, setRange] = useState("");
  return (
    <Dlg title="텍스트로 변환" okLabel="저장" onOk={async () => {
      const p = await pickSave(`${d.info.name.replace(/\.pdf$/i, "")}.txt`, [{ name: "텍스트", extensions: ["txt"] }]);
      if (!p) return false;
      const pages = parseRanges(range, d.info.pages.length);
      const ok = await run("텍스트를 추출하는 중", () => api.exportText(d.info.id, pages, p));
      if (ok !== undefined) toast("텍스트 파일로 저장했습니다", "success", { label: "열기", run: () => openExternalFile(p) });
    }}>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
      <div className="muted">스캔 문서는 먼저 [도구 → OCR]로 글자를 인식하세요.</div>
    </Dlg>
  );
}

export function PropertiesDialog() {
  const d = useDoc();
  const [p, setP] = useState<DocProps | null>(null);
  useEffect(() => {
    api.props(d.info.id).then(setP).catch((e) => toast(errMsg(e), "error"));
  }, []);
  const row = (k: string, v: React.ReactNode) => (
    <div className="row" style={{ alignItems: "flex-start", marginBottom: 6 }}><span className="muted" style={{ width: 110, flex: "none" }}>{k}</span><span style={{ userSelect: "text", wordBreak: "break-all" }}>{v || "-"}</span></div>
  );
  const fd = (s: string) => { const m = s.match(/D:(\d{4})(\d{2})(\d{2})(\d{2})?(\d{2})?/); return m ? `${m[1]}-${m[2]}-${m[3]} ${m[4] ?? ""}:${m[5] ?? ""}`.replace(/ :$/, "") : s; };
  return (
    <Dlg title="파일 속성" hideOk>
      {!p ? <Spinner size="tiny" /> : (
        <>
          {row("파일 이름", d.info.name)}
          {row("위치", p.path)}
          {row("파일 크기", fmtBytes(p.size))}
          {row("페이지 수", `${p.pages}쪽`)}
          {row("페이지 크기", `${mm(p.page_size[0]).toFixed(1)} × ${mm(p.page_size[1]).toFixed(1)} mm`)}
          {row("PDF 버전", p.version)}
          {row("제목", p.title)}
          {row("작성자", p.author)}
          {row("주제", p.subject)}
          {row("키워드", p.keywords)}
          {row("만든 프로그램", p.creator)}
          {row("PDF 변환기", p.producer)}
          {row("만든 날짜", fd(p.created))}
          {row("수정한 날짜", fd(p.modified))}
        </>
      )}
    </Dlg>
  );
}

export function PrintDialog() {
  const d = useDoc();
  const saved = useApp((s) => s.settings.print);
  const [range, setRange] = useState("");
  const [fit, setFit] = useState<"fit" | "shrink" | "actual">(saved?.fit ?? "fit");
  const [autoRotate, setAutoRotate] = useState(saved?.autoRotate ?? true);
  const [annots, setAnnots] = useState(saved?.annots ?? true);
  const [idx, setIdx] = useState(0);
  const pages = React.useMemo(() => { try { return parseRanges(range, d.info.pages.length); } catch { return []; } }, [range, d.info.pages.length]);
  useEffect(() => setIdx(0), [range]);
  const cur = pages.length ? pages[Math.min(idx, pages.length - 1)] : -1;
  const meta = cur >= 0 ? d.info.pages[cur] : null;
  const BOX_W = 210, BOX_H = 280;
  const sc = meta ? Math.min(BOX_W / meta.w, BOX_H / meta.h) : 1;
  return (
    <Dlg title="인쇄" okLabel="인쇄" width={620} okDisabled={!pages.length} onOk={async () => {
      saveSettings({ print: { fit, autoRotate, annots } });
      closeDialog();
      await printPages(d.info.id, { pages, fit, autoRotate, annots });
      return false;
    }}>
      <div style={{ display: "flex", gap: 18 }}>
        <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 10 }}>
          <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
          <Field label="크기 조정">
            <RadioGroup value={fit} onChange={(_, v) => setFit(v.value as typeof fit)}>
              <Radio value="fit" label="용지에 맞춤" />
              <Radio value="shrink" label="큰 페이지만 줄이기" />
              <Radio value="actual" label="실제 크기 (100%)" />
            </RadioGroup>
          </Field>
          <Checkbox label="페이지 방향에 맞춰 자동 회전" checked={autoRotate} onChange={(_, v) => setAutoRotate(!!v.checked)} />
          <Checkbox label="주석 인쇄 (강조, 메모, 도장 등)" checked={annots} onChange={(_, v) => setAnnots(!!v.checked)} />
          <div className="muted">[인쇄]를 누르면 Windows 인쇄 창이 열립니다. 프린터, 용지, 매수, 양면 인쇄는 그 창의 [기본 설정]에서 고릅니다.</div>
        </div>
        <div style={{ width: BOX_W + 20, flex: "none", display: "flex", flexDirection: "column", alignItems: "center", gap: 6 }}>
          <div className="print-preview" style={{ width: BOX_W + 12, height: BOX_H + 12 }}>
            {meta && <img key={`${cur}-${annots}`} src={pageUrl(d.info.id, cur, sc * Math.max(1, window.devicePixelRatio || 1), meta.rev, annots)} style={{ width: meta.w * sc, height: meta.h * sc }} alt="" draggable={false} />}
          </div>
          <div className="row" style={{ gap: 4 }}>
            <Button size="small" appearance="subtle" icon={<I.ChevronLeftRegular />} disabled={idx <= 0} onClick={() => setIdx(idx - 1)} />
            <span className="muted" style={{ minWidth: 86, textAlign: "center" }}>{pages.length ? `${Math.min(idx, pages.length - 1) + 1} / ${pages.length}쪽` : "페이지 없음"}</span>
            <Button size="small" appearance="subtle" icon={<I.ChevronRightRegular />} disabled={idx >= pages.length - 1} onClick={() => setIdx(idx + 1)} />
          </div>
        </div>
      </div>
    </Dlg>
  );
}

export function PasswordDialog({ path, wrong }: { path: string; wrong?: boolean }) {
  const [pw, setPw] = useState("");
  return (
    <Dlg title="암호가 필요한 문서" okLabel="열기" onOk={async () => {
      const { openPath } = await import("../store");
      closeDialog();
      await openPath(path, pw);
      return false;
    }}>
      <div style={{ marginBottom: 10 }}>'{path.split(/[\\/]/).pop()}' 문서는 암호로 보호되어 있습니다.</div>
      {wrong && <div style={{ color: "#B3261E", marginBottom: 8 }}>암호가 올바르지 않습니다.</div>}
      <Input type="password" value={pw} onChange={(_, v) => setPw(v.value)} autoFocus placeholder="문서 열기 암호" style={{ width: "100%" }} />
    </Dlg>
  );
}

export function AutoBookmarkDialog() {
  const d = useDoc();
  const [items, setItems] = useState<OutlineItem[] | null>(null);
  const [mode, setMode] = useState("replace");
  useEffect(() => {
    api.autoOutline(d.info.id).then(setItems).catch((e) => { toast(errMsg(e), "error"); setItems([]); });
  }, []);
  const count = (l: OutlineItem[]): number => l.reduce((a, x) => a + 1 + count(x.children), 0);
  const render = (l: OutlineItem[], depth: number): React.ReactNode => l.map((x, i) => (
    <div key={depth + "-" + i}>
      <div style={{ paddingLeft: depth * 16, fontSize: 12, lineHeight: 1.7 }}>{x.title} <span className="muted">· {(x.page ?? 0) + 1}쪽</span></div>
      {render(x.children, depth + 1)}
    </div>
  ));
  return (
    <Dlg title="자동 북마크" okLabel="북마크 만들기" okDisabled={!items || !items.length} onOk={async () => {
      let next = items!;
      if (mode === "append") next = [...(await api.outline(d.info.id)), ...items!];
      const info = await edit("자동 북마크", () => api.setOutline(d.info.id, next));
      if (info) useApp.setState({ left: "bookmarks" });
      return !!info;
    }}>
      {items == null ? <Spinner label="문서에서 제목을 찾는 중" size="tiny" /> : items.length === 0 ? <div>제목으로 보이는 텍스트를 찾지 못했습니다.</div> : (
        <>
          <div style={{ marginBottom: 8 }}>글자 크기를 분석해 제목 {count(items)}개를 찾았습니다.</div>
          <div style={{ border: "1px solid var(--t-E4DCF4)", borderRadius: 6, padding: 8, maxHeight: 280, overflow: "auto", marginBottom: 10 }}>{render(items, 0)}</div>
          <RadioGroup layout="horizontal" value={mode} onChange={(_, v) => setMode(v.value)}><Radio value="replace" label="기존 북마크 대체" /><Radio value="append" label="기존 북마크 뒤에 추가" /></RadioGroup>
        </>
      )}
    </Dlg>
  );
}

export function MemoDialog() {
  const d = useDoc();
  const kinds: [string, string][] = [["highlight", "강조"], ["area", "영역 강조"], ["underline", "밑줄"], ["strikeout", "취소선"], ["squiggly", "구불구불한 선"], ["square", "사각형"], ["circle", "원"], ["ink", "연필"], ["stamp", "스탬프"]];
  const [sel, setSel] = useState<string[]>(["highlight", "underline", "strikeout", "squiggly"]);
  const [range, setRange] = useState("");
  return (
    <Dlg title="메모 생성" okLabel="적용" onOk={async () => {
      const r = await run("메모를 생성하는 중", () => api.generateMemos(d.info.id, range, sel, useApp.getState().settings.author));
      if (r) { applyInfo(r.info); toast(`${r.count}개 주석에 메모를 만들었습니다`, "success"); }
      return !!r;
    }}>
      <div className="muted" style={{ marginBottom: 10 }}>메모가 없는 주석에 표시된 텍스트(또는 주석 종류)를 메모로 일괄 추가합니다. [주석 목록]에서 확인할 수 있습니다.</div>
      <Field label="주석 유형">
        <div className="row wrap">{kinds.map(([k, l]) => <Checkbox key={k} label={l} checked={sel.includes(k)} onChange={(_, v) => setSel(v.checked ? [...sel, k] : sel.filter((x) => x !== k))} />)}</div>
      </Field>
      <Field label="페이지 범위"><PageRangeField value={range} onChange={setRange} count={d.info.pages.length} current={d.page} selected={d.selPages} /></Field>
    </Dlg>
  );
}

export { selectedPagesOrCurrent, updateDoc };
