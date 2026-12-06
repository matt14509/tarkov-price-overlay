from __future__ import annotations

import gzip
import json
import sys
import threading
from pathlib import Path
from typing import Optional

import radar

_LOCK = threading.Lock()
_INDEX: Optional[dict] = None
_CATALOG_CACHE: dict[str, list[dict]] = {}
_ITEM_BY_ID: dict[str, dict[str, dict]] = {}


def _data_path(name: str = "item_containers.json.gz") -> Path:
    base = Path(getattr(sys, "_MEIPASS", "")) if getattr(sys, "frozen", False) else Path(__file__).resolve().parent
    return base / "data" / name


def _load_index() -> dict:
    global _INDEX
    if _INDEX is not None:
        return _INDEX
    with _LOCK:
        if _INDEX is not None:
            return _INDEX
        p = _data_path()
        if not p.exists():
            _INDEX = {"kinds": [], "global": {}, "maps": {}}
        else:
            _INDEX = json.loads(gzip.decompress(p.read_bytes()).decode("utf-8"))
        return _INDEX


def _fold(s: str) -> str:
    return (s or "").lower().replace("ё", "е").strip()


def _container_names(lang: str) -> dict[str, str]:
    maps_doc = radar._doc("regular/maps") or {}
    loc = radar._doc(f"regular/maps_{lang}") or {}
    loc_en = radar._doc("regular/maps_en") or {}
    out: dict[str, str] = {}
    for c in (maps_doc.get("lootContainers") or {}).values():
        kind = c.get("normalizedName")
        if not kind or kind in out:
            continue
        kname = c.get("name")
        out[kind] = loc.get(kname) or loc_en.get(kname) or kind
    return out


def _catalog(lang: str) -> tuple[list[dict], dict[str, dict]]:
    with _LOCK:
        cached = _CATALOG_CACHE.get(lang)
        by_id = _ITEM_BY_ID.get(lang)
        if cached is not None and by_id is not None:
            return cached, by_id

    idx = _load_index()
    known = idx.get("global") or {}
    items_raw = (radar._doc("regular/items") or {}).get("items") or []
    items_iter = items_raw if isinstance(items_raw, list) else items_raw.values()
    loc = radar._doc(f"regular/items_{lang}") or {}
    loc_en = radar._doc("regular/items_en") or {}

    rows: list[dict] = []
    by_id_map: dict[str, dict] = {}
    for it in items_iter:
        iid = it.get("id")
        if not iid or iid not in known:
            continue
        nk = it.get("name")
        sk = it.get("shortName")
        name = loc.get(nk) or loc_en.get(nk) or nk or iid
        short_name = loc.get(sk) or loc_en.get(sk) or sk or name
        en_name = loc_en.get(nk) or name
        en_short = loc_en.get(sk) or ""
        search_blob = _fold(f"{name} {short_name} {en_name} {en_short}")
        row = {
            "id": iid,
            "name": name,
            "short_name": short_name,
            "icon": it.get("iconLink") or "",
            "_q": search_blob,
            "_nf": _fold(name),
            "_sf": _fold(short_name),
        }
        rows.append(row)
        by_id_map[iid] = row

    with _LOCK:
        if rows:
            _CATALOG_CACHE[lang] = rows
            _ITEM_BY_ID[lang] = by_id_map
    return rows, by_id_map


def _resolve_containers(item_id: str, map_slug: Optional[str], cnames: dict[str, str]) -> list[dict]:
    idx = _load_index()
    kinds = idx.get("kinds") or []
    maps = idx.get("maps") or {}
    slug = radar.EVENT_MAPS.get(map_slug, map_slug) if map_slug else None
    if slug and slug in maps:
        raw = maps[slug].get(item_id) or []
    elif not slug:
        raw = (idx.get("global") or {}).get(item_id) or []
    else:
        raw = (idx.get("global") or {}).get(item_id) or []
    out: list[dict] = []
    for pair in raw:
        if len(pair) < 2:
            continue
        kidx, bp = int(pair[0]), int(pair[1])
        if 0 <= kidx < len(kinds):
            key = kinds[kidx]
            out.append({"key": key, "name": cnames.get(key, key), "pct": round(bp / 1000.0, 3)})
    return out


def _score_row(q_folded: str, tokens: list[str], row: dict) -> Optional[tuple[int, int, str]]:
    blob = row["_q"]
    if not all(t in blob for t in tokens):
        return None
    nf = row["_nf"]
    sf = row["_sf"]
    if sf == q_folded or nf == q_folded:
        rank = 0
    elif nf.startswith(q_folded) or sf.startswith(q_folded):
        rank = 1
    elif q_folded in sf or q_folded in nf:
        rank = 2
    else:
        rank = 3
    return (rank, len(row["name"]), row["name"])


def search_items(query: str, lang: str = "ru", map_slug: Optional[str] = None, limit: int = 20) -> list[dict]:
    qf = _fold(query)
    tokens = [t for t in qf.split() if t]
    if not tokens:
        return []
    rows, _ = _catalog(lang)
    cnames = _container_names(lang)
    scored: list[tuple[tuple[int, int, str], dict]] = []
    for row in rows:
        sc = _score_row(qf, tokens, row)
        if sc is not None:
            scored.append((sc, row))
    scored.sort(key=lambda x: x[0])
    out: list[dict] = []
    for _sc, row in scored[:limit]:
        containers = _resolve_containers(row["id"], map_slug, cnames)
        out.append({
            "id": row["id"],
            "name": row["name"],
            "short_name": row["short_name"],
            "icon": row["icon"],
            "containers": containers,
        })
    return out


def containers_for_ids(ids: list[str], lang: str = "ru", map_slug: Optional[str] = None) -> list[dict]:
    if not ids:
        return []
    _, by_id = _catalog(lang)
    cnames = _container_names(lang)
    out: list[dict] = []
    seen: set[str] = set()
    for iid in ids:
        clean = (iid or "").strip()
        if not clean or clean in seen:
            continue
        seen.add(clean)
        row = by_id.get(clean)
        if not row:
            continue
        out.append({
            "id": clean,
            "name": row["name"],
            "short_name": row["short_name"],
            "icon": row["icon"],
            "containers": _resolve_containers(clean, map_slug, cnames),
        })
    return out
