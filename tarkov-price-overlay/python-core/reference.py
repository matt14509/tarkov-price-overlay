"""Project the existing Tarkov.dev catalog into the in-app reference."""

import math
from datetime import datetime, timezone
from urllib.parse import urlencode, urlsplit

import requests

import quest_ko
import radar
from tarkov_api import _item_aliases

WIKI_HOST = "escapefromtarkov.fandom.com"
LANGS = {"ko", "en", "ru"}
ITEM_QUANTITY_TYPES = {"giveItem", "findItem", "plantItem", "findQuestItem", "giveQuestItem"}
PACK_ITEM_TYPES = {"mark", "plantItem"}


def _document(mode: str, suffix: str) -> dict:
    try:
        return radar._jdoc(mode, suffix) or {}
    except (OSError, ValueError, requests.RequestException):
        return {}


def _name(row, loc, en, field="name"):
    key = row.get(field)
    iid = str(row.get("id") or "")
    fallback = key if isinstance(key, str) and key != iid and not key.startswith(iid + " ") else None
    return radar._loc(loc, key) or radar._loc(en, key) or fallback


def _wiki(url, name):
    if isinstance(url, str):
        try:
            parsed = urlsplit(url)
            if parsed.scheme == "https" and parsed.netloc == WIKI_HOST and parsed.path.startswith("/wiki/"):
                return url
        except ValueError:
            pass
    return f"https://{WIKI_HOST}/wiki/Special:Search?{urlencode({'query': name})}"


def _date(mode, suffix):
    try:
        stamp = radar._doc_file(f"{mode}/{suffix}").stat().st_mtime
    except OSError:
        return None
    return datetime.fromtimestamp(stamp, timezone.utc).date().isoformat()


def _id(value):
    return value.get("id") if isinstance(value, dict) else value


def _item_ids(objective):
    return list(dict.fromkeys(i for value in [*(objective.get("items") or []), objective.get("questItem"), objective.get("markerItem")]
                              if isinstance((i := _id(value)), str)))


def _objective_maps(objective):
    return {_id(value) for value in [*(objective.get("maps") or []),
            *(z.get("map") for z in objective.get("zones") or []),
            *(z.get("map") for z in objective.get("possibleLocations") or [])] if value}


def _key_groups(task):
    groups = [group for objective in task.get("objectives") or [] for group in objective.get("requiredKeys") or []]
    groups += [entry.get("keys") or [] for entry in task.get("neededKeys") or []]
    return list(dict.fromkeys(tuple(i for value in group if isinstance((i := _id(value)), str)) for group in groups))


def _location(p, slug, name, text):
    try:
        point = [float(p["x"]), float(p.get("y") or 0), float(p["z"])]
    except (KeyError, TypeError, ValueError):
        return None
    return {"map": slug, "map_name": name, "name": text, "p": point} if all(math.isfinite(n) for n in point) else None


class Catalog:
    def __init__(self, lang: str, game_mode: str):
        self.mode = radar._mode_doc(game_mode)
        self.lang = lang if lang in LANGS else "en"
        self.tasks = radar.all_tasks(_document(self.mode, "tasks"))
        self.items = _document(self.mode, "items").get("items") or {}
        self.task_en = _document(self.mode, "tasks_en")
        self.item_en = _document(self.mode, "items_en")
        self.task_loc = self.task_en if self.lang == "en" else _document(self.mode, f"tasks_{self.lang}")
        self.item_loc = self.item_en if self.lang == "en" else _document(self.mode, f"items_{self.lang}")
        if self.lang == "ko":
            self.task_loc = quest_ko.overlay(self.task_loc)

    def item(self, iid):
        row = self.items.get(iid)
        if not row:
            return None
        name = _name(row, self.item_loc, self.item_en) or _name(row, self.item_loc, self.item_en, "shortName")
        if not name:
            return None
        kind = "key" if "keys" in (row.get("types") or []) else "item"
        return {"id": iid, "kind": kind, "name": name, "english": _name(row, self.item_en, self.item_en)}

    def task(self, tid):
        row = self.tasks.get(tid)
        if not row:
            return None
        name = _name(row, self.task_loc, self.task_en)
        return {"id": tid, "kind": "quest", "name": name, "english": _name(row, self.task_en, self.task_en)} if name else None

    def index(self):
        aliases = {}
        for lang in {"en", self.lang}:
            for name, iid in _item_aliases().get(lang, {}).items():
                aliases.setdefault(iid, []).append(name)
        rows = [row for tid in self.tasks if (row := self.task(tid))]
        for iid, item in self.items.items():
            if row := self.item(iid):
                short = [_name(item, self.item_loc, self.item_en, "shortName"), _name(item, self.item_en, self.item_en, "shortName")]
                row["aliases"] = list(dict.fromkeys(v for v in [*short, *aliases.get(iid, [])] if v and v != row["name"]))
                rows.append(row)
        return {"entries": rows, "partial": not self.tasks or not self.items}

    def quest_locations(self, task, quest):
        objective_maps = set().union(*(_objective_maps(o) for o in task.get("objectives") or []))
        if task.get("map"):
            objective_maps.add(_id(task["map"]))
        maps = _document("regular", "maps").get("maps") or {}
        loc = _document("regular", f"maps_{self.lang}")
        en = _document("regular", "maps_en")
        candidates = {maps[i].get("normalizedName") for i in objective_maps if i in maps}
        use_slugs = {radar.MAP_BASE.get(s, s) for s in candidates}
        locations = []
        for row in maps.values():
            slug = row.get("normalizedName")
            if slug not in use_slugs or not slug:
                continue
            name = _name(row, loc, en) or slug
            targets = radar.build_targets(maps, slug, loc, {quest["id"]: task}, {**self.task_en, **self.task_loc},
                                          {quest["id"]}, {"x": 0.0, "y": 0.0, "z": 0.0})
            for target in targets:
                if target["kind"] == "quest" and (point := _location(target, slug, name, target.get("objective") or quest["name"])):
                    locations.append(point)
        return locations

    def raid(self, slug, active):
        maps = _document("regular", "maps").get("maps") or {}
        loc = _document("regular", f"maps_{self.lang}")
        en = _document("regular", "maps_en")
        choices = [
            {"id": mid, "slug": s, "name": _name(row, loc, en) or s}
            for mid, row in maps.items()
            if (s := row.get("normalizedName")) and s != "ground-zero-tutorial"
            and s not in radar.MAP_LIST_HIDE and s not in radar.EVENT_MAPS
        ]
        choices.sort(key=lambda row: row["name"].casefold())
        canonical = radar.MAP_BASE.get(slug, slug)
        chosen = next((m for m in choices if m["slug"] == canonical), None)
        result = {"maps": [{"slug": m["slug"], "name": m["name"]} for m in choices], "plan": None}
        if chosen is None:
            return result
        slug, name = chosen["slug"], chosen["name"]
        map_ids = {mid for mid, row in maps.items() if radar.MAP_BASE.get(row.get("normalizedName"), row.get("normalizedName")) == slug}
        targets = radar.build_targets(maps, slug, {**en, **loc}, self.tasks, {**self.task_en, **self.task_loc},
                                      active, {"x": 0., "y": 0., "z": 0.}, loc_en=en, lang=self.lang)
        quest_targets = {}
        exits = []
        for target in targets:
            if point := _location(target, slug, name, target.get("objective") or target["name"]):
                if target["kind"] == "quest":
                    quest_targets.setdefault(target["task"], []).append((target, point))
                elif target["kind"] == "extract":
                    exits.append({**target, "location": point})

        quests = []
        for tid in active:
            if not (quest := self.task(tid)):
                continue
            task = self.tasks[tid]
            points = quest_targets.get(tid, [])
            marked = {oid for target, _ in points for oid in (target.get("objs") or [target.get("obj")]) if oid}
            task_here = _id(task.get("map")) in map_ids
            objectives = []
            for objective in task.get("objectives") or []:
                objective_maps = _objective_maps(objective)
                if objective.get("id") in marked or map_ids & objective_maps or (task_here and not objective_maps):
                    objectives.append(objective)
            if not task_here and not objectives and not points:
                continue
            keys = []
            pack = {}
            for objective in objectives:
                if not objective.get("optional"):
                    keys.extend(objective.get("requiredKeys") or [])
                if objective.get("type") not in PACK_ITEM_TYPES or objective.get("optional") or objective.get("foundInRaid"):
                    continue
                items = [item for iid in sorted(_item_ids(objective)) if (item := self.item(iid))]
                if items:
                    ids = tuple(item["id"] for item in items)
                    row = pack.setdefault(ids, {"choices": items, "count": 0})
                    row["count"] += objective.get("count") or 1
            covered = {_id(key) for o in objectives for group in o.get("requiredKeys") or [] for key in group}
            for group in task.get("neededKeys") or []:
                if _id(group.get("map")) in map_ids:
                    keys.extend([key] for key in group.get("keys") or [] if _id(key) not in covered)
            key_ids = list(dict.fromkeys(tuple(sorted({_id(key) for key in group if isinstance(_id(key), str)})) for group in keys))
            key_groups = [group for ids in key_ids if (group := [entry for iid in ids if (entry := self.item(iid))])]
            quests.append({
                "entry": quest, "locations": [point for _, point in points], "keys": key_groups, "supplies": list(pack.values()),
                "objectives": [{"name": text, "optional": bool(o.get("optional"))} for o in objectives
                               if (text := radar._loc(self.task_loc, o.get("description")) or radar._loc(self.task_en, o.get("description")))],
            })
        quests.sort(key=lambda row: row["entry"]["name"].casefold())
        exits.sort(key=lambda row: row["name"].casefold())
        try:
            features = radar.map_features(slug, self.lang, self.mode) or {}
        except (OSError, ValueError, requests.RequestException):
            features = {}
        hazards = features.get("hazards") or []
        result["plan"] = {
            "slug": slug, "raid_min": maps[chosen["id"]].get("raidDuration"), "quests": quests, "exits": exits,
            "bosses": features.get("bosses") or [],
            "mines": sum(h.get("type") == "minefield" and not h.get("nomark") for h in hazards),
            "snipers": sum(h.get("type") == "sniper" for h in hazards),
            "partial": not self.tasks or not self.items,
        }
        return result

    def key_locations(self, item):
        maps = _document("regular", "maps").get("maps") or {}
        loc = _document("regular", f"maps_{self.lang}")
        en = _document("regular", "maps_en")
        locations = []
        for row in maps.values():
            slug = row.get("normalizedName")
            if not slug or slug in radar.MAP_LIST_HIDE or slug in radar.EVENT_MAPS:
                continue
            name = _name(row, loc, en) or slug
            for lock in row.get("locks") or []:
                if _id(lock.get("key")) == item["id"] and (point := _location(lock.get("position"), slug, name, item["name"])):
                    locations.append(point)
        return locations

    def entry(self, kind, iid, progress):
        entry = self.task(iid) if kind == "quest" else self.item(iid)
        if not entry:
            return None
        entry["mode"] = self.mode
        if kind == "quest":
            task = self.tasks[iid]
            entry.update(wiki=_wiki(task.get("wikiLink"), entry["english"] or entry["name"]), fetched=_date(self.mode, "tasks"),
                         level=task.get("minPlayerLevel"), experience=task.get("experience"), progress=progress.get(iid),
                         locations=self.quest_locations(task, entry))
            traders = _document(self.mode, "traders").get("traders") or {}
            trader = traders.get(_id(task.get("trader"))) or {}
            if trader:
                entry["trader"] = _name(trader, _document(self.mode, f"traders_{self.lang}"), _document(self.mode, "traders_en"))
            entry["objectives"] = [
                {"name": name, "optional": bool(o.get("optional"))}
                for o in task.get("objectives") or []
                if (name := radar._loc(self.task_loc, o.get("description")) or radar._loc(self.task_en, o.get("description")))
            ]
            entry["requirements"] = [row for req in task.get("taskRequirements") or [] if (row := self.task(_id(req.get("task"))))]
            entry["unlocks"] = [
                row for tid, other in self.tasks.items()
                if any(_id(req.get("task")) == iid and "complete" in (req.get("status") or [])
                       for req in other.get("taskRequirements") or []) and (row := self.task(tid))
            ]
            entry["keys"] = [group for ids in _key_groups(task) if (group := [row for key in ids if (row := self.item(key))])]
            items = {}
            for o in task.get("objectives") or []:
                if o.get("type") not in ITEM_QUANTITY_TYPES:
                    continue
                for key in _item_ids(o):
                    if row := self.item(key):
                        prev = items.get(key)
                        count = max(o.get("count") or 0, (prev or {}).get("count") or 0)
                        items[key] = {"entry": row, "count": count or None, "fir": bool(o.get("foundInRaid") or (prev or {}).get("fir"))}
            entry["items"] = list(items.values())
        else:
            item = self.items[iid]
            entry.update(wiki=_wiki(item.get("wikiLink"), entry["english"] or entry["name"]), fetched=_date(self.mode, "items"),
                         key_uses=(item.get("properties") or {}).get("uses") if entry["kind"] == "key" else None)
            entry["locations"] = self.key_locations(entry) if entry["kind"] == "key" else []
            tasks = []
            for tid, task in self.tasks.items():
                matching = [o for o in task.get("objectives") or [] if iid in _item_ids(o)]
                needed_key = entry["kind"] == "key" and any(iid in group for group in _key_groups(task))
                if (matching or needed_key) and (quest := self.task(tid)):
                    quantities = [o for o in matching if o.get("type") in ITEM_QUANTITY_TYPES]
                    tasks.append({"entry": quest, "count": max((o.get("count") or 0 for o in quantities), default=0) or None,
                                  "fir": any(o.get("foundInRaid") for o in quantities), "progress": progress.get(tid)})
            entry["items"] = sorted(tasks, key=lambda use: (use["progress"] != "started", use["progress"] == "completed", use["entry"]["name"].casefold()))
        return entry
