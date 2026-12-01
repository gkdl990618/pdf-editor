import type { StampModel } from "./api";
import type { StampChoice } from "./store";

const RED = "#C62828";
const BLUE = "#1565C0";
const GREEN = "#2E7D32";
const PURPLE = "#6A1B9A";

function std(text: string, color: string, shape = "round"): StampChoice {
  return { name: text, w: Math.max(110, text.length * 26 + 40), h: 46, model: { kind: "standard", text, sub: "", color, paths: [], stroke: 0, shape, white_to_alpha: false, style: null } as StampModel };
}

function dyn(text: string, color: string): StampChoice {
  return { name: `${text} (동적)`, w: 170, h: 58, model: { kind: "dynamic", text, sub: "{name} · {date}", color, paths: [], stroke: 0, shape: "round", white_to_alpha: false, style: null } as StampModel };
}

export const STAMP_GROUPS: { name: string; items: StampChoice[] }[] = [
  {
    name: "표준 비즈니스",
    items: [
      std("승인됨", GREEN), std("검토됨", BLUE), std("반려됨", RED), std("완료", GREEN), std("초안", BLUE), std("최종본", GREEN),
      std("기밀", RED), std("대외비", RED), std("긴급", RED), std("참고용", BLUE), std("사본", BLUE), std("수정 필요", PURPLE),
      std("APPROVED", GREEN), std("CONFIDENTIAL", RED), std("DRAFT", BLUE), std("FINAL", GREEN),
    ],
  },
  { name: "서명", items: [std("여기에 서명", RED, "rect"), std("서명 요청", BLUE, "rect"), std("서명 완료", GREEN, "rect"), std("이니셜", BLUE, "rect")] },
  { name: "동적", items: [dyn("승인", GREEN), dyn("검토", BLUE), dyn("수신", BLUE), dyn("반려", RED), dyn("확인", PURPLE)] },
];

export function sealStamp(name: string, shape: "circle" | "rect" = "circle"): StampChoice {
  const n = name.trim() || "인";
  // 3~4 글자 이름은 두 줄로 배치
  const chars = [...n];
  const text = chars.length === 4 ? chars.slice(0, 2).join("") + "\n" + chars.slice(2).join("") : chars.length === 3 ? chars.slice(0, 2).join("") + "\n" + chars[2] + "인" : n;
  return {
    name: `${shape === "circle" ? "원형" : "사각"} 인장 (${n})`,
    w: 64,
    h: 64,
    model: { kind: "seal", text, sub: "", color: "#D32F2F", paths: [], stroke: 0, shape: shape === "circle" ? "circle" : "rect", white_to_alpha: false, style: { family: "Malgun Gothic", size: 12, bold: true, italic: false, color: "#D32F2F", align: "center", line_height: 1.1, underline: false } } as StampModel,
  };
}
