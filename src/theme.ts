import { createLightTheme, type BrandVariants, type Theme } from "@fluentui/react-components";

// Pastel purple brand ramp (80 = primary).
export const brand: BrandVariants = {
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

const base = createLightTheme(brand);

export const theme: Theme = {
  ...base,
  fontFamilyBase: '"Segoe UI Variable Text", "Segoe UI", "Malgun Gothic", "맑은 고딕", system-ui, sans-serif',
  fontFamilyMonospace: 'Consolas, "D2Coding", "Malgun Gothic", monospace',
  colorNeutralBackground1Selected: "#EFE9FB",
  colorSubtleBackgroundHover: "#F1ECFB",
  colorSubtleBackgroundPressed: "#E4DAF7",
  colorSubtleBackgroundSelected: "#E9E0FA",
  colorNeutralForeground2BrandSelected: "#5A3D99",
};

export const colors = {
  titleBar: "#CBBCF0",
  titleText: "#2A1B47",
  tabsBar: "#F5F1FD",
  ribbon: "#FFFFFF",
  workspace: "#ECE8F4",
  accent: "#7A5AC0",
  accentSoft: "#EFE9FB",
  border: "#E2DCEE",
  selection: "rgba(122, 90, 192, 0.28)",
};

export const PALETTE = [
  "#FFEB3B", "#FFD54F", "#FFAB91", "#F48FB1", "#CE93D8", "#B39DDB", "#90CAF9", "#80DEEA", "#A5D6A7", "#E6EE9C",
  "#000000", "#424242", "#9E9E9E", "#FFFFFF", "#D32F2F", "#F57C00", "#FBC02D", "#388E3C", "#1976D2", "#7B1FA2",
];
