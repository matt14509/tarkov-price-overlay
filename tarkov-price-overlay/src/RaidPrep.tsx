import type { RadarTarget } from "./Radar";
import type { LootPlan } from "./LootPlan";
import { panelStrings, WasmPanel } from "./WasmPanel";

type Strings = Record<string, string>;
type Props = {
  t: Strings;
  mapName: string;
  raidMin: number | null;
  side: "pmc" | "scav" | null;
  targets: RadarTarget[];
  bosses: { name: string; bosses: { name: string; chance: number }[]; anywhere?: boolean }[];
  mines: number;
  snipers: number;
  plans: LootPlan[];
  planId: string | null;
  planKeys: { name: string; own: boolean }[];
  onPickPlan: (id: string) => void;
  showPlans?: boolean;
};

const EXIT_LABELS = ["radarSwitch", "radarKey", "radarFlare", "radarItem", "radarPaid", "radarCoop", "radarNoBag", "radarClimb", "radarTime"];

export function RaidPrep({ t, plans, onPickPlan, showPlans = true, ...card }: Props) {
  const strings = panelStrings(t, ["radarPrep", "radarPlan", "radarSide"], EXIT_LABELS);
  return <WasmPanel name="raid-prep" data={{ ...card, t: strings, showPlans, plans: plans.map(({ id, name, spawn, stops }) => ({ id, name, spawn, stops: stops.length })) }} onAction={onPickPlan} />;
}
