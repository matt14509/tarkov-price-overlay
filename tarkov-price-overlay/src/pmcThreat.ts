import type { PmcSpawnCluster } from "./pmcSpawns";

export type PmcThreat = {
  p: [number, number, number];
  distM: number;
  etaSec: number;
  reachM: number;
  remainSec: number;
  reached: boolean;
};

export type ThreatOpts = {
  me: { x: number; y: number; z: number };
  pmcSpawns: PmcSpawnCluster[];
  ownAnchor?: { x: number; z: number } | null;
  elapsedSec?: number | null;
  maxWindowSec?: number;
  sprintMps?: number;
  ownSpawnRadiusM?: number;
  maxEnemyDistM?: number;
  topN?: number;
};

export const PMC_THREAT_MAX_WINDOW_SEC = 75;

export function computePmcThreats({
  me,
  pmcSpawns,
  ownAnchor,
  elapsedSec,
  maxWindowSec = PMC_THREAT_MAX_WINDOW_SEC,
  sprintMps = 6.8,
  ownSpawnRadiusM = 35,
  maxEnemyDistM = 450,
  topN = 3,
}: ThreatOpts): PmcThreat[] {
  if (!pmcSpawns.length) return [];
  if (elapsedSec != null && elapsedSec > maxWindowSec) return [];

  const anchor = ownAnchor ?? me;
  const tSec = elapsedSec != null && elapsedSec >= 0 ? elapsedSec : 0;
  const reachM = tSec * sprintMps;

  const list: PmcThreat[] = [];
  for (const sp of pmcSpawns) {
    const anchorDist = Math.hypot(sp.p[0] - anchor.x, sp.p[2] - anchor.z);
    if (anchorDist <= ownSpawnRadiusM) continue;
    const distM = Math.hypot(sp.p[0] - me.x, sp.p[2] - me.z);
    if (distM > maxEnemyDistM) continue;
    const etaSec = Math.round(distM / sprintMps);
    const reached = elapsedSec != null && elapsedSec >= 0 ? reachM >= distM : false;
    const remainSec =
      elapsedSec != null && elapsedSec >= 0 ? Math.max(0, Math.round((distM - reachM) / sprintMps)) : etaSec;
    list.push({ p: sp.p, distM, etaSec, reachM, remainSec, reached });
  }

  list.sort((a, b) => a.distM - b.distM);
  return list.slice(0, topN);
}
