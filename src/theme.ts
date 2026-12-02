import { createDarkTheme, createLightTheme, type BrandVariants, type Theme } from "@fluentui/react-components";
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
function tintLight(hex: string, t: ColorTheme): string {
  if (t.id === "lavender") return hex.toUpperCase();
  const [h, s, l] = hexToHsl(hex);
  const hue = (t.hue + (h - 265) + 720) % 360;
  const sat = Math.min(1, s * t.sat);
  const light = l < 0.6 ? l * t.dark : l;
  return hslToHex(hue, sat, light);
}

/**
 * Dark mode: light pastel backgrounds become dark surfaces, dark text becomes light text,
 * and mid-tone accents get a little lighter so they stay readable on dark surfaces.
 */
function tintDark(hex: string, t: ColorTheme): string {
  const [h, s, l] = hexToHsl(hex);
  const hue = (t.hue + (h - 265) + 720) % 360;
  let light: number, sat: number;
  if (l >= 0.62) {
    light = 0.115 + (1 - l) * 1.0; // backgrounds, borders
    sat = s * 0.3;
  } else if (l <= 0.45) {
    light = 0.93 - l * 0.45; // text
    sat = s * 0.55;
  } else {
    light = 0.62 + (l - 0.45) * 0.4; // accents
    sat = s * 0.85;
  }
  return hslToHex(hue, Math.min(1, sat * Math.min(1, t.sat)), light);
}

export function tint(hex: string, t: ColorTheme, dark = false): string {
  return dark ? tintDark(hex, t) : tintLight(hex, t);
}

export type ScreenMode = "light" | "dark" | "system";
export const MODES: { id: ScreenMode; name: string }[] = [
  { id: "light", name: "라이트" },
  { id: "dark", name: "다크" },
  { id: "system", name: "Windows 설정 따름" },
];

const darkQuery = typeof window !== "undefined" ? window.matchMedia("(prefers-color-scheme: dark)") : null;
export function isDark(mode: ScreenMode | undefined): boolean {
  if (mode === "dark") return true;
  if (mode === "system") return !!darkQuery?.matches;
  return false;
}
/** Calls back when Windows switches between light and dark. */
export function onSystemModeChange(cb: () => void): () => void {
  if (!darkQuery) return () => {};
  darkQuery.addEventListener("change", cb);
  return () => darkQuery.removeEventListener("change", cb);
}

export function themeById(id: string | undefined): ColorTheme {
  return THEMES.find((t) => t.id === id) ?? THEMES[0];
}

/** Swatch colours shown in the settings. */
export function swatch(t: ColorTheme, dark = false) {
  return { bar: tint("#CBBCF0", t, dark), accent: tint("#7A5AC0", t, dark) };
}

/** Set the CSS variables used by the stylesheet and inline styles. */
export function applyTheme(id: string | undefined, dark = false) {
  const t = themeById(id);
  const el = document.documentElement;
  const root = el.style;
  for (const c of THEMED_COLORS) root.setProperty(`--t-${c}`, tint(`#${c}`, t, dark));
  const b = tint("#7A5AC0", t, dark);
  const n = parseInt(b.slice(1), 16);
  root.setProperty("--t-brand-rgb", `${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}`);
  // neutral surfaces (white in light mode)
  root.setProperty("--c-surface", dark ? tint("#FCFBFE", t, true) : "#FFFFFF");
  root.setProperty("--c-popup", dark ? tint("#DCD4EC", t, true) : "#FFFFFF");
  root.setProperty("--c-wash", dark ? "rgba(255,255,255,.10)" : "rgba(255,255,255,.45)");
  root.setProperty("--c-field", dark ? "rgba(255,255,255,.08)" : "rgba(255,255,255,.72)");
  // toasts stay dark with white text in both modes
  root.setProperty("--c-toast", dark ? tint("#3B2D55", t) : tint("#2A1B47", t));
  root.setProperty("--c-toast-ok", tint("#3A2A66", t));
  // accent fills that carry white text keep their light-mode depth
  root.setProperty("--c-accent", tint(dark ? "#6A4AAD" : "#7A5AC0", t));
  root.setProperty("--c-nav", tint(dark ? "#4B3D66" : "#7A5AC0", t));
  root.setProperty("--c-accent-hover", tint(dark ? "#7A5AC0" : "#6A4AAD", t));
  root.colorScheme = dark ? "dark" : "light";
  el.dataset.mode = dark ? "dark" : "light";
}

export function makeTheme(id: string | undefined, dark = false): Theme {
  const t = themeById(id);
  const brand = Object.fromEntries(Object.entries(baseBrand).map(([k, v]) => [k, tint(v, t)])) as unknown as BrandVariants;
  const base = dark ? createDarkTheme(brand) : createLightTheme(brand);
  const c = (hex: string) => tint(hex, t, dark);
  const theme: Theme = {
    ...base,
    fontFamilyBase: '"Segoe UI Variable Text", "Segoe UI", "Malgun Gothic", "맑은 고딕", system-ui, sans-serif',
    fontFamilyMonospace: 'Consolas, "D2Coding", "Malgun Gothic", monospace',
    colorNeutralBackground1Selected: c("#EFE9FB"),
    colorSubtleBackgroundHover: c("#F1ECFB"),
    colorSubtleBackgroundPressed: c("#E4DAF7"),
    colorSubtleBackgroundSelected: c("#E9E0FA"),
    colorNeutralForeground2BrandSelected: c("#5A3D99"),
  };
  if (dark) {
    // match dialogs and menus to the tinted dark chrome
    Object.assign(theme, {
      colorNeutralBackground1: c("#F5F1FD"),
      colorNeutralBackground1Hover: c("#ECE4FA"),
      colorNeutralBackground1Pressed: c("#E4DAF7"),
      colorNeutralBackground2: c("#FBFAFE"),
      colorNeutralBackground3: c("#FCFBFE"),
      colorNeutralBackground4: c("#FCFBFE"),
      colorNeutralCardBackground: c("#F5F1FD"),
      colorNeutralStroke1: c("#CFC4E6"),
      colorNeutralStroke2: c("#DCD4EC"),
      colorNeutralStroke3: c("#E6E0F2"),
    });
  }
  return theme;
}

/** Default workspace background of the base theme (ui.bg keeps following the theme while unchanged). */
export const DEFAULT_WORKSPACE = "#ECE8F4";

export const PALETTE = [
  "#FFEB3B", "#FFD54F", "#FFAB91", "#F48FB1", "#CE93D8", "#B39DDB", "#90CAF9", "#80DEEA", "#A5D6A7", "#E6EE9C",
  "#000000", "#424242", "#9E9E9E", "#FFFFFF", "#D32F2F", "#F57C00", "#FBC02D", "#388E3C", "#1976D2", "#7B1FA2",
];
