import type { GameMode } from "./i18n";

export type ReferenceSelection = { kind: "quest" | "item" | "key"; id: string; mode?: GameMode };
export type ReferenceView = ReferenceSelection | "raid";

export type ReferenceLocation = {
  map: string;
  map_name: string;
  name: string;
  p: [number, number, number];
};

export type ReferenceAction =
  | { kind: "close" }
  | { kind: "wiki"; url: string }
  | { kind: "map"; location: ReferenceLocation }
  | { kind: "map_overview"; map: string }
  | { kind: "prices"; id: string; name: string };
