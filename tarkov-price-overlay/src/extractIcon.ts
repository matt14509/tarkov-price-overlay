export type ExtractFaction = "pmc" | "scav" | "shared";

export type ExtractTheme = {
  faction: ExtractFaction;
  badge: string;
  text: string;
  zoneFill: string;
  labelClass: string;
};

const THEMES: Record<ExtractFaction, ExtractTheme> = {
  pmc: {
    faction: "pmc",
    badge: "#05e299",
    text: "#15e63b",
    zoneFill: "rgba(5, 226, 153, 0.14)",
    labelClass: "ex-pmc",
  },
  scav: {
    faction: "scav",
    badge: "#e89c0c",
    text: "#e89c0c",
    zoneFill: "rgba(232, 156, 12, 0.16)",
    labelClass: "ex-scav",
  },
  shared: {
    faction: "shared",
    badge: "#1aa8e0",
    text: "#29b6f6",
    zoneFill: "rgba(26, 168, 224, 0.14)",
    labelClass: "ex-shared",
  },
};

export function extractFactionTheme(faction: string): ExtractTheme {
  if (faction === "pmc" || faction === "scav") return THEMES[faction];
  return THEMES.shared;
}

export function isExtractVisible(faction: string, showPmc: boolean, showScav: boolean): boolean {
  if (faction === "pmc") return showPmc;
  if (faction === "scav") return showScav;
  return showPmc || showScav;
}

export function extractBadgeSize(mini: boolean): { w: number; h: number } {
  return mini ? { w: 12, h: 15 } : { w: 16, h: 20 };
}

export const EXTRACT_SHIELD = {
  viewBox: "0 0 24 28",
  outerFill: "#ffffff",
  innerStroke: "#0b0e12",
  runnerFill: "#0b0e12",
  outerPath: "M 1.5 1.5 H 22.5 V 18.5 L 12 26.5 L 1.5 18.5 Z",
  innerPath: "M 3.2 3.2 H 20.8 V 17.6 L 12 24.4 L 3.2 17.6 Z",
  head: { cx: 12.8, cy: 6.8, r: 1.8 },
  runnerStrokes: [
    { d: "M 12.1 9.2 L 11.4 13.8", width: 2.6 },
    { d: "M 7.1 12.2 L 8.9 9.7 L 12.1 10.0 L 14.8 9.6 L 16.9 7.8", width: 1.9 },
    { d: "M 7.4 18.8 L 10.0 16.2 L 11.4 13.8 L 15.3 15.0 L 14.8 19.1", width: 2.1 },
  ],
} as const;
