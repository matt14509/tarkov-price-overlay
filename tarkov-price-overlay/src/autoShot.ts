export type AutoShotStatus = {
  enabled: boolean;
  in_game: boolean;
  in_raid?: boolean;
  interval_ms?: number;
  count: number;
  error: string | null;
  key?: string;
  manual_key?: string | null;
  game_key?: string;
};

export type AutoShotAction =
  | { kind: "load" | "toggle" }
  | { kind: "set_keys"; key: string; manual_key: string | null };

export function sameAutoShot(a: AutoShotStatus | null, b: AutoShotStatus | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.enabled === b.enabled &&
    a.in_game === b.in_game &&
    a.in_raid === b.in_raid &&
    a.count === b.count &&
    a.key === b.key &&
    a.manual_key === b.manual_key &&
    a.game_key === b.game_key &&
    (a.error ?? null) === (b.error ?? null)
  );
}
