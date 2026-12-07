import type { Strings as LiteralStrings } from "./i18n";
import type { Alarm } from "./priceAlarm";
import { panelStrings, WasmPanel } from "./WasmPanel";

type Strings = { [K in keyof LiteralStrings]: string };
type Direction = Alarm["dir"];
type AlarmId = Pick<Alarm, "id" | "mode">;
type Action = { kind: "set"; alarm?: AlarmId; dir: Direction; price: number } | { kind: "delete"; alarm?: AlarmId };

export function AlarmLine({ alarm, current, t, onSet, onDelete }: {
  alarm: Alarm | null;
  current: number | null;
  t: Strings;
  onSet: (dir: Direction, price: number) => void;
  onDelete: () => void;
}) {
  const handle = (event: Action) => {
    if (event.kind === "set") onSet(event.dir, event.price);
    else onDelete();
  };
  return <WasmPanel name="alarm-line" data={{ alarm, current, t: panelStrings(t, ["alarm"], ["flea"]) }} onAction={handle} />;
}

export function AlarmList({ alarms, t, onDelete, onSet }: {
  alarms: Alarm[];
  t: Strings;
  onDelete: (alarm: Alarm) => void;
  onSet: (alarm: Alarm, dir: Direction, price: number) => void;
}) {
  const handle = (event: Action) => {
    const alarm = alarms.find((entry) => entry.id === event.alarm?.id && entry.mode === event.alarm?.mode);
    if (!alarm) return;
    if (event.kind === "set") onSet(alarm, event.dir, event.price);
    else onDelete(alarm);
  };
  return <WasmPanel name="alarm-list" data={{ alarms, t: panelStrings(t, ["alarm"]) }} onAction={handle} />;
}
