export type SpawnRow = [number, number, number, string];
export type PmcSpawnCluster = { p: [number, number, number]; slots: number };

export const PMC_SPAWN_STYLE = {
  fill: "#ff477e",
  stroke: "#ffffff",
  inner: "#14060c",
} as const;

export function pmcSpawnRadius(mini: boolean): number {
  return mini ? 4.4 : 5.8;
}

const r1 = (n: number) => Math.round(n * 10) / 10;

export function clusterPmcSpawns(
  spawns: SpawnRow[] | undefined,
  maxDistM = 14,
  maxDy = 3.5
): PmcSpawnCluster[] {
  if (!spawns || !spawns.length) return [];
  const pts: [number, number, number][] = [];
  for (const row of spawns) {
    if (row[3] === "p") pts.push([row[0], row[1], row[2]]);
  }
  const seen = new Array<boolean>(pts.length).fill(false);
  const out: PmcSpawnCluster[] = [];
  for (let i = 0; i < pts.length; i++) {
    if (seen[i]) continue;
    seen[i] = true;
    const stack = [i];
    const grp: [number, number, number][] = [pts[i]];
    while (stack.length) {
      const u = stack.pop()!;
      const pu = pts[u];
      for (let v = 0; v < pts.length; v++) {
        if (seen[v]) continue;
        const pv = pts[v];
        if (Math.hypot(pu[0] - pv[0], pu[2] - pv[2]) <= maxDistM && Math.abs(pu[1] - pv[1]) <= maxDy) {
          seen[v] = true;
          stack.push(v);
          grp.push(pv);
        }
      }
    }
    let sx = 0;
    let sy = 0;
    let sz = 0;
    for (const g of grp) {
      sx += g[0];
      sy += g[1];
      sz += g[2];
    }
    out.push({
      p: [r1(sx / grp.length), r1(sy / grp.length), r1(sz / grp.length)],
      slots: grp.length,
    });
  }
  return out;
}
