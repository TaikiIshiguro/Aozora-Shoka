export type Writing = "vertical" | "horizontal";
export type PageMode = "full" | "single" | "spread";
export type Paper = "white" | "paper" | "dark" | "custom";
export type TurnAnimation = "none" | "slide" | "curl";
/** 縦書き時の英数字: 横倒し / 全角は正立・半角は横倒し / 2桁以下は縦中横 */
export type Alnum = "sideways" | "mixed" | "tcy";

export interface ReaderSettings {
  writing: Writing;
  alnum: Alnum;
  fontSize: number;
  lineHeight: number;
  /** 0 = 自動（画面に合わせる） */
  charsPerLine: number;
  fontFamily: string;
  ruby: boolean;
  paper: Paper;
  customPaper: string;
  customInk: string;
  pageMode: PageMode;
  animation: TurnAnimation;
}

export const DEFAULT_SETTINGS: ReaderSettings = {
  writing: "vertical",
  alnum: "mixed",
  fontSize: 20,
  lineHeight: 1.8,
  charsPerLine: 0,
  fontFamily: '"游明朝", "Yu Mincho", "BIZ UDMincho", serif',
  ruby: true,
  paper: "paper",
  customPaper: "#f0f4f8",
  customInk: "#1a1a1c",
  pageMode: "spread",
  animation: "curl",
};

export const PAPERS: Record<Exclude<Paper, "custom">, { bg: string; ink: string; label: string }> = {
  white: { bg: "#ffffff", ink: "#1a1a1c", label: "白" },
  paper: { bg: "#f7f1e3", ink: "#2b2620", label: "ペーパー" },
  dark: { bg: "#1e1f22", ink: "#d8d6d0", label: "ダーク" },
};

export function paperColors(s: ReaderSettings): { bg: string; ink: string } {
  return s.paper === "custom" ? { bg: s.customPaper, ink: s.customInk } : PAPERS[s.paper];
}
