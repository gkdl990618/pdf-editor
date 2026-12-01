import { createLightTheme, type BrandVariants, type Theme } from "@fluentui/react-components";
import { THEMED_COLORS } from "./themeColors";

// Base pastel purple brand ramp (80 = primary). Every theme is derived from these colours.
const baseBrand: BrandVariants = {
  10: "#0F0A1A",
  20: "#1E1433",
  30: "#2D1E4D",
  40: "#3C2866",
  50: "#4B3280",
  60: "#5A3D99",
  70: "#6A4AAD",
  80: "#7A5AC0",
  90: "#8B6DCB",
  100: "#9C81D5",
  110: "#AC95DE",
  120: "#BCA9E6",
  130: "#CCBDEE",
  140: "#DCD1F4",
  150: "#EBE5F9",
  160: "#F7F4FD",
};

export interface ColorTheme {
  id: string;
  name: string;
  /** hue that replaces the base purple (≈265°) */
  hue: number;
  /** saturation multiplier */
  sat: number;
  /** lightness multiplier for dark colours (keeps white text readable on buttons) */
  dark: number;
}

export const THEMES: ColorTheme[] = [
  { id: "lavender", name: "라벤더", hue: 265, sat: 1, dark: 1 },
  { id: "periwinkle", name: "페리윙클", hue: 232, sat: 1, dark: 1 },
  { id: "sky", name: "하늘", hue: 205, sat: 1.1, dark: 0.9 },
  { id: "mint", name: "민트", hue: 165, sat: 0.95, dark: 0.75 },
  { id: "sage", name: "세이지", hue: 105, sat: 0.75, dark: 0.75 },
  { id: "lemon", name: "레몬", hue: 48, sat: 1.15, dark: 0.68 },
  { id: "peach", name: "피치", hue: 25, sat: 1.1, dark: 0.82 },
  { id: "coral", name: "코랄", hue: 4, sat: 0.95, dark: 0.88 },
  { id: "rose", name: "로즈", hue: 330, sat: 0.9, dark: 0.92 },
  { id: "stone", name: "스톤 그레이", hue: 220, sat: 0.18, dark: 0.92 },
];

function hexToHsl(hex: string): [number, number, number] {
  const n = parseInt(hex.replace("#", ""), 16);
  const r = ((n >> 16) & 255) / 255, g = ((n >> 8) & 255) / 255, b = (n & 255) / 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  h *= 60;
  return [h, s, l];
}

function hslToHex(h: number, s: number, l: number): string {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  const to = (x: number) => Math.round(Math.max(0, Math.min(1, x)) * 255).toString(16).padStart(2, "0");
  return `#${to(f(0))}${to(f(8))}${to(f(4))}`.toUpperCase();
}

/** Move a purple chrome colour to the theme's hue, keeping how light it is. */
export function tint(hex: string, t: ColorTheme): string {
  if (t.id === "lavender") return hex.toUpperCase();
  const [h, s, l] = hexToHsl(hex);
  const hue = (t.hue + (h - 265) + 720) % 360;
  const sat = Math.min(1, s * t.sat);
  const light = l < 0.6 ? l * t.dark : l;
  return hslToHex(hue, sat, light);
}

export function themeById(id: string | undefined): ColorTheme {
  return THEMES.find((t) => t.id === id) ?? THEMES[0];
}

/** Swatch colours shown in the settings. */
export function swatch(t: ColorTheme) {
  return { bar: tint("#CBBCF0", t), accent: tint("#7A5AC0", t) };
}

/** Set the CSS variables used by the stylesheet and inline styles. */
export function applyTheme(id: string | undefined) {
  const t = themeById(id);
  const root = document.documentElement.style;
  for (const c of THEMED_COLORS) root.setProperty(`--t-${c}`, tint(`#${c}`, t));
  const b = tint("#7A5AC0", t);
  const n = parseInt(b.slice(1), 16);
  root.setProperty("--t-brand-rgb", `${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}`);
}

export function makeTheme(id: string | undefined): Theme {
  const t = themeById(id);
  const brand = Object.fromEntries(Object.entries(baseBrand).map(([k, v]) => [k, tint(v, t)])) as unknown as BrandVariants;
  const base = createLightTheme(brand);
  return {
    ...base,
    fontFamilyBase: '"Segoe UI Variable Text", "Segoe UI", "Malgun Gothic", "맑은 고딕", system-ui, sans-serif',
    fontFamilyMonospace: 'Consolas, "D2Coding", "Malgun Gothic", monospace',
    colorNeutralBackground1Selected: tint("#EFE9FB", t),
    colorSubtleBackgroundHover: tint("#F1ECFB", t),
    colorSubtleBackgroundPressed: tint("#E4DAF7", t),
    colorSubtleBackgroundSelected: tint("#E9E0FA", t),
    colorNeutralForeground2BrandSelected: tint("#5A3D99", t),
  };
}

/** Default workspace background of the base theme (ui.bg keeps following the theme while unchanged). */
export const DEFAULT_WORKSPACE = "#ECE8F4";

export const PALETTE = [
  "#FFEB3B", "#FFD54F", "#FFAB91", "#F48FB1", "#CE93D8", "#B39DDB", "#90CAF9", "#80DEEA", "#A5D6A7", "#E6EE9C",
  "#000000", "#424242", "#9E9E9E", "#FFFFFF", "#D32F2F", "#F57C00", "#FBC02D", "#388E3C", "#1976D2", "#7B1FA2",
];
