import radar as r

fails = 0


def check(name, cond, detail=""):
    global fails
    if not cond:
        fails += 1
        print(f"FAIL {name}: {detail}")
    else:
        print(f"OK   {name}")


def main():
    spots_ru = r.tank_battery_spots({"normalizedName": "reserve"}, "ru")
    spots_en = r.tank_battery_spots({"normalizedName": "reserve"}, "en")
    spots_other = r.tank_battery_spots({"normalizedName": "customs"}, "ru")

    check("reserve returns 15 open tank battery spots", len(spots_ru) == 15, str(len(spots_ru)))
    check("english labels also populated", len(spots_en) == 15 and all(isinstance(s[3], str) and s[3] for s in spots_en))
    check("non-reserve map returns empty list", spots_other == [], str(spots_other))

    joined = " | ".join(s[3] for s in spots_ru)
    for must in ("Тунгуск", "прод.", "бокс", "Таможн", "БМП-1", "БМП-3", "БМП-4"):
        check(f"open wiki spot mentioned: {must}", must.lower() in joined.lower(), joined)
    for banned in ("Комната РБ-СТ", "РБ-ГН", "РБ-МП12", "РБ-МП21", "РБ-МП13", "РБ-МП22", "ключ"):
        check(f"locked room excluded: {banned}", banned.lower() not in joined.lower(), joined)

    real_doc = r._doc
    fake = {
        "regular/items": {
            "items": {
                r._TANK_BATTERY_ID: {
                    "id": r._TANK_BATTERY_ID,
                    "name": f"{r._TANK_BATTERY_ID} Name",
                    "shortName": f"{r._TANK_BATTERY_ID} ShortName",
                    "avg24hPrice": 173000,
                    "basePrice": 168300,
                    "types": ["barter"],
                }
            }
        },
        "regular/items_ru": {f"{r._TANK_BATTERY_ID} ShortName": "АКБ танковый"},
        "regular/items_en": {f"{r._TANK_BATTERY_ID} ShortName": "Tank battery"},
    }
    r._doc = lambda p: fake.get(p)
    try:
        doc = r.compact_map_features({"normalizedName": "reserve", "lootLoose": []}, {}, {}, "ru")
    finally:
        r._doc = real_doc

    check("compact_map_features includes tank_battery on reserve", len(doc.get("tank_battery") or []) == 15)
    check("loose also includes reserve tank battery spots when price >= 100k", len(doc.get("loose") or []) == 15, str(len(doc.get("loose") or [])))
    raise SystemExit(1 if fails else 0)


if __name__ == "__main__":
    main()
