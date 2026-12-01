import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { StampChoice } from "../store";

export function StampPreview({ c, width }: { c: StampChoice; width: number }) {
  const m = c.model;
  const ar = c.w / c.h;
  const w = Math.min(width, 46 * ar);
  const h = w / ar;
  if (m.kind === "image" && m.image) {
    return <img src={convertFileSrc(m.image)} style={{ maxWidth: w, maxHeight: 44, objectFit: "contain" }} alt="" />;
  }
  if (m.kind === "drawn") {
    return (
      <svg width={w} height={h} viewBox={`0 0 ${c.w} ${c.h}`}>
        {m.paths.map((p, i) => (
          <polyline key={i} points={p.map((q) => `${q[0] * c.w},${q[1] * c.h}`).join(" ")} fill="none" stroke={m.color} strokeWidth={Math.max(1.5, c.h / 28)} strokeLinecap="round" strokeLinejoin="round" />
        ))}
      </svg>
    );
  }
  if (m.kind === "typed") {
    return <span style={{ fontFamily: `"${m.style?.family ?? "Malgun Gothic"}"`, fontSize: 24, color: m.color, whiteSpace: "nowrap" }}>{m.text}</span>;
  }
  const lines = m.text.split("\n");
  const circle = m.shape === "circle" || m.shape === "ellipse";
  const fs = circle ? (c.h * 0.6) / lines.length : Math.min(c.h * (m.sub ? 0.38 : 0.55), (c.w * 0.85) / Math.max(...lines.map((l) => l.length || 1)) / 1.05);
  return (
    <svg width={w} height={h} viewBox={`0 0 ${c.w} ${c.h}`}>
      {circle ? (
        <ellipse cx={c.w / 2} cy={c.h / 2} rx={c.w / 2 - 2.5} ry={c.h / 2 - 2.5} fill="none" stroke={m.color} strokeWidth={3} />
      ) : (
        <rect x={2} y={2} width={c.w - 4} height={c.h - 4} rx={m.shape === "rect" ? 1 : c.h * 0.18} fill="none" stroke={m.color} strokeWidth={2.5} />
      )}
      {lines.map((l, i) => (
        <text key={i} x={c.w / 2} y={c.h / 2 + (i - (lines.length - 1) / 2) * fs * 1.1 - (m.sub ? c.h * 0.1 : 0)} dominantBaseline="central" textAnchor="middle" fill={m.color} fontWeight={700} fontSize={fs} fontFamily="Malgun Gothic, sans-serif">
          {l}
        </text>
      ))}
      {m.sub && (
        <text x={c.w / 2} y={c.h * 0.78} dominantBaseline="central" textAnchor="middle" fill={m.color} fontSize={c.h * 0.17} fontFamily="Malgun Gothic, sans-serif">
          {m.sub.replace("{name}", "이름").replace("{date}", "날짜")}
        </text>
      )}
    </svg>
  );
}
