import radar as r

fails = 0


def eq(name, got, want):
    global fails
    if got != want:
        fails += 1
        print(f"FAIL {name}: got={got!r} want={want!r}")
    else:
        print(f"OK   {name}")


def main():
    real_doc = r._doc
    fake = {
        "regular/items_ru": {
            "6a31807f17005505b70d5827 Name": "Финансовая документация",
            "6a3182b72fd891345e047eef Name": "Пользовательская документация",
        },
        "regular/items_en": {
            "6a31807f17005505b70d5827 Name": "Financial documents",
            "6a3182b72fd891345e047eef Name": "User documentation",
        },
    }
    r._doc = lambda p: fake.get(p)
    try:
        m = {
            "normalizedName": "streets-of-tarkov",
            "lootLoose": [
                {"position": {"x": 10.0, "y": 2.0, "z": 20.0}, "items": ["6a31807f17005505b70d5827", "57347ca924597744596b4e71"]},
                {"position": {"x": 10.4, "y": 2.1, "z": 20.3}, "items": [{"id": "6a3182b72fd891345e047eef"}]},
                {"position": {"x": 50.0, "y": 4.0, "z": 50.0}, "items": ["57347ca924597744596b4e71"]},
            ],
        }
        doc = r.compact_map_features(m, {}, {}, "ru")
    finally:
        r._doc = real_doc

    bp = doc.get("bp_docs")
    eq("bp_docs merges nearby spawns and excludes non-BP loose items", len(bp or []), 1)
    if bp:
        eq(
            "bp_docs collects unique localized names",
            bp[0],
            [10.0, 2.0, 20.0, ["Пользовательская документация", "Финансовая документация"]],
        )
    raise SystemExit(1 if fails else 0)


if __name__ == "__main__":
    main()
