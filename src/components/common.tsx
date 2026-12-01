import React, { useMemo, useState } from "react";
import {
  Button, Combobox, Option, Popover, PopoverSurface, PopoverTrigger, Input, Tooltip, ToggleButton, SpinButton, Slider, Dropdown,
} from "@fluentui/react-components";
import { TextBoldRegular, TextItalicRegular, TextUnderlineRegular, TextAlignLeftRegular, TextAlignCenterRegular, TextAlignRightRegular } from "@fluentui/react-icons";
import { useApp } from "../store";
import { PALETTE } from "../theme";
import type { TextStyle } from "../api";

export function ColorPicker({ value, onChange, allowNone, label }: { value: string | null; onChange: (c: string | null) => void; allowNone?: boolean; label?: string }) {
  const [custom, setCustom] = useState(value ?? "#000000");
  return (
    <Popover positioning="below-start" withArrow>
      <PopoverTrigger disableButtonEnhancement>
        <Tooltip content={label ?? "색상"} relationship="label">
          <button className="colorbtn" style={{ width: 30, height: 24, borderRadius: 4, border: "1px solid var(--t-CFC4E6)", background: value ?? "repeating-conic-gradient(#ddd 0 25%, #fff 0 50%) 0 0/8px 8px", padding: 0 }} />
        </Tooltip>
      </PopoverTrigger>
      <PopoverSurface style={{ padding: 10 }}>
        <div className="swatches">
          {PALETTE.map((c) => (
            <button key={c} className={value?.toUpperCase() === c ? "on" : ""} style={{ background: c }} onClick={() => onChange(c)} />
          ))}
        </div>
        <div className="row" style={{ marginTop: 8 }}>
          <input type="color" value={custom} onChange={(e) => { setCustom(e.target.value); onChange(e.target.value.toUpperCase()); }} style={{ width: 36, height: 26, border: 0, padding: 0, background: "none" }} />
          <Input size="small" value={custom} onChange={(_, d) => { setCustom(d.value); if (/^#[0-9a-fA-F]{6}$/.test(d.value)) onChange(d.value.toUpperCase()); }} style={{ width: 90 }} />
          {allowNone && <Button size="small" onClick={() => onChange(null)}>없음</Button>}
        </div>
      </PopoverSurface>
    </Popover>
  );
}

export function FontPicker({ value, onChange, width = 190 }: { value: string; onChange: (f: string) => void; width?: number }) {
  const fonts = useApp((s) => s.fonts);
  const [query, setQuery] = useState<string | null>(null);
  const display = (n: string) => {
    const f = fonts.find((x) => x.name === n);
    return f?.local ? `${f.local}` : n;
  };
  const filtered = useMemo(() => {
    const q = (query ?? "").toLowerCase();
    const list = q ? fonts.filter((f) => f.name.toLowerCase().includes(q) || (f.local ?? "").toLowerCase().includes(q)) : fonts;
    return list.slice(0, 400);
  }, [fonts, query]);
  return (
    <Combobox
      size="small"
      style={{ minWidth: width, width }}
      value={query ?? display(value)}
      selectedOptions={[value]}
      freeform
      onChange={(e) => setQuery((e.target as HTMLInputElement).value)}
      onOptionSelect={(_, d) => { if (d.optionValue) onChange(d.optionValue); setQuery(null); }}
      onBlur={() => setQuery(null)}
      listbox={{ style: { maxHeight: 360 } }}
    >
      {filtered.map((f) => (
        <Option key={f.name} value={f.name} text={f.local ?? f.name}>
          <span style={{ fontFamily: `"${f.name}"`, fontSize: 13 }}>{f.local ?? f.name}</span>
          {f.local && <span className="muted" style={{ marginLeft: 6 }}>{f.name}</span>}
        </Option>
      ))}
    </Combobox>
  );
}

export function SizeInput({ value, onChange, min = 4, max = 400, step = 1, width = 70 }: { value: number; onChange: (v: number) => void; min?: number; max?: number; step?: number; width?: number }) {
  return (
    <SpinButton
      size="small"
      style={{ width }}
      value={value}
      min={min}
      max={max}
      step={step}
      onChange={(_, d) => {
        const v = d.value ?? (d.displayValue != null ? parseFloat(d.displayValue) : NaN);
        if (!Number.isNaN(v) && v != null) onChange(Math.min(max, Math.max(min, v)));
      }}
    />
  );
}

export function StyleEditor({ value, onChange, compact }: { value: TextStyle; onChange: (s: TextStyle) => void; compact?: boolean }) {
  const set = (p: Partial<TextStyle>) => onChange({ ...value, ...p });
  return (
    <div className="row wrap" style={{ gap: 6 }}>
      <FontPicker value={value.family} onChange={(family) => set({ family })} width={compact ? 150 : 190} />
      <SizeInput value={value.size} onChange={(size) => set({ size })} />
      <ToggleButton size="small" icon={<TextBoldRegular />} checked={value.bold} onClick={() => set({ bold: !value.bold })} title="굵게" />
      <ToggleButton size="small" icon={<TextItalicRegular />} checked={value.italic} onClick={() => set({ italic: !value.italic })} title="기울임" />
      <ToggleButton size="small" icon={<TextUnderlineRegular />} checked={value.underline} onClick={() => set({ underline: !value.underline })} title="밑줄" />
      <ColorPicker value={value.color} onChange={(c) => set({ color: c ?? "#000000" })} label="글자 색" />
      {!compact && (
        <>
          <ToggleButton size="small" icon={<TextAlignLeftRegular />} checked={value.align === "left"} onClick={() => set({ align: "left" })} title="왼쪽 정렬" />
          <ToggleButton size="small" icon={<TextAlignCenterRegular />} checked={value.align === "center"} onClick={() => set({ align: "center" })} title="가운데 정렬" />
          <ToggleButton size="small" icon={<TextAlignRightRegular />} checked={value.align === "right"} onClick={() => set({ align: "right" })} title="오른쪽 정렬" />
        </>
      )}
    </div>
  );
}

export function OpacitySlider({ value, onChange }: { value: number; onChange: (v: number) => void }) {
  return (
    <div className="row" style={{ gap: 6 }}>
      <Slider size="small" min={5} max={100} step={5} value={Math.round(value * 100)} onChange={(_, d) => onChange(d.value / 100)} style={{ width: 120 }} />
      <span className="muted" style={{ width: 34 }}>{Math.round(value * 100)}%</span>
    </div>
  );
}

export function PositionGrid({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const cells = ["tl", "tc", "tr", "ml", "mc", "mr", "bl", "bc", "br"];
  const names: Record<string, string> = { tl: "왼쪽 위", tc: "가운데 위", tr: "오른쪽 위", ml: "왼쪽 가운데", mc: "정가운데", mr: "오른쪽 가운데", bl: "왼쪽 아래", bc: "가운데 아래", br: "오른쪽 아래" };
  return (
    <div className="posgrid">
      {cells.map((c) => (
        <button key={c} title={names[c]} className={value === c ? "on" : ""} onClick={() => onChange(c)} />
      ))}
    </div>
  );
}

export function PageRangeField({ value, onChange, count, current, selected }: { value: string; onChange: (v: string) => void; count: number; current?: number; selected?: number[] }) {
  const mode = value === "" ? "all" : value === String((current ?? 0) + 1) ? "current" : selected && selected.length && value === toRanges(selected) ? "selected" : "custom";
  return (
    <div className="row wrap" style={{ gap: 6 }}>
      <Dropdown
        size="small"
        style={{ minWidth: 130 }}
        value={{ all: "모든 페이지", current: "현재 페이지", selected: "선택한 페이지", custom: "페이지 지정" }[mode]}
        selectedOptions={[mode]}
        onOptionSelect={(_, d) => {
          if (d.optionValue === "all") onChange("");
          else if (d.optionValue === "current") onChange(String((current ?? 0) + 1));
          else if (d.optionValue === "selected") onChange(toRanges(selected ?? []));
          else onChange(value || "1");
        }}
      >
        <Option value="all">모든 페이지</Option>
        <Option value="current">현재 페이지</Option>
        {selected && selected.length > 0 && <Option value="selected">선택한 페이지</Option>}
        <Option value="custom">페이지 지정</Option>
      </Dropdown>
      <Input size="small" style={{ width: 140 }} placeholder={`예: 1-3, 5 (전체 ${count}쪽)`} value={value} onChange={(_, d) => onChange(d.value)} />
    </div>
  );
}

export function toRanges(pages: number[]): string {
  const s = [...new Set(pages)].sort((a, b) => a - b);
  const out: string[] = [];
  let i = 0;
  while (i < s.length) {
    let j = i;
    while (j + 1 < s.length && s[j + 1] === s[j] + 1) j++;
    out.push(i === j ? `${s[i] + 1}` : `${s[i] + 1}-${s[j] + 1}`);
    i = j + 1;
  }
  return out.join(", ");
}

export function parseRanges(s: string, count: number): number[] {
  const out: number[] = [];
  if (!s.trim()) return Array.from({ length: count }, (_, i) => i);
  for (const part of s.split(/[,;]/)) {
    const p = part.trim();
    if (!p) continue;
    const m = p.match(/^(\d*)\s*-\s*(\d*)$/);
    if (m) {
      const a = m[1] ? parseInt(m[1]) : 1;
      const b = m[2] ? parseInt(m[2]) : count;
      for (let i = Math.max(1, Math.min(a, b)); i <= Math.min(count, Math.max(a, b)); i++) out.push(i - 1);
    } else if (/^\d+$/.test(p)) {
      const n = parseInt(p);
      if (n >= 1 && n <= count) out.push(n - 1);
    }
  }
  return [...new Set(out)];
}

export function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div style={{ marginBottom: 14 }}>
      <div style={{ fontWeight: 600, color: "var(--t-3C2866)", marginBottom: 6, fontSize: 12.5 }}>{title}</div>
      {children}
    </div>
  );
}

export function fmtBytes(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}

export const PAGE_SIZES: { name: string; w: number; h: number }[] = [
  { name: "A4 (210 × 297 mm)", w: 595.28, h: 841.89 },
  { name: "A3 (297 × 420 mm)", w: 841.89, h: 1190.55 },
  { name: "A5 (148 × 210 mm)", w: 419.53, h: 595.28 },
  { name: "B4 (257 × 364 mm)", w: 728.5, h: 1031.81 },
  { name: "B5 (182 × 257 mm)", w: 515.91, h: 728.5 },
  { name: "Letter (8.5 × 11 in)", w: 612, h: 792 },
  { name: "Legal (8.5 × 14 in)", w: 612, h: 1008 },
];

export const mm = (pt: number) => (pt * 25.4) / 72;
export const pt = (mmv: number) => (mmv * 72) / 25.4;
