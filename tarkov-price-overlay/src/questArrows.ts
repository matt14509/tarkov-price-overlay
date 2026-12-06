export type QuestArrowInput = {
  questId?: string;
  name: string;
  x: number;
  y?: number;
  z: number;
  story?: string;
  otherFloor?: boolean;
  pickName?: string;
};

export type QuestArrow = {
  key: string;
  questId?: string;
  name: string;
  pickName: string;
  p: [number, number, number];
  angleDeg: number;
  radius: number;
  distM: number;
  story: boolean;
  otherFloor: boolean;
};

const CONE_DEG = 14;
const RING_STEP_PX = 8;
const MAX_CONE_ARROWS = 3;

function angularDiffDeg(a: number, b: number): number {
  return Math.abs(((a - b + 540) % 360) - 180);
}

export function computeQuestArrows(params: {
  me: { x: number; y: number; z: number };
  quests: QuestArrowInput[];
  toScreen: (gx: number, gz: number) => { x: number; y: number };
  baseRadius: number;
  minScreenDist?: number;
}): QuestArrow[] {
  const { me, quests, toScreen, baseRadius, minScreenDist = baseRadius + 4 } = params;
  const meScr = toScreen(me.x, me.z);
  const cands: Omit<QuestArrow, "key" | "radius">[] = [];
  for (const q of quests) {
    const qScr = toScreen(q.x, q.z);
    const dx = qScr.x - meScr.x;
    const dy = qScr.y - meScr.y;
    if (Math.hypot(dx, dy) < minScreenDist) continue;
    cands.push({
      questId: q.questId,
      name: q.name,
      pickName: q.pickName ?? q.name,
      p: [q.x, q.y ?? me.y, q.z],
      angleDeg: (Math.atan2(dx, -dy) * 180) / Math.PI,
      distM: Math.hypot(q.x - me.x, q.z - me.z),
      story: !!q.story,
      otherFloor: !!q.otherFloor,
    });
  }
  cands.sort((a, b) => a.distM - b.distM);
  const out: QuestArrow[] = [];
  for (let i = 0; i < cands.length; i++) {
    const c = cands[i];
    let overlaps = 0;
    for (const prev of out) {
      if (angularDiffDeg(c.angleDeg, prev.angleDeg) < CONE_DEG) overlaps++;
    }
    if (overlaps >= MAX_CONE_ARROWS) continue;
    out.push({
      ...c,
      key: `qa${i}`,
      radius: baseRadius + overlaps * RING_STEP_PX,
    });
  }
  return out;
}
