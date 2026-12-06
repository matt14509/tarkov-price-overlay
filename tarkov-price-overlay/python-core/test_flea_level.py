import tarkov_api

fails = 0


def eq(name, got, want):
    global fails
    if got != want:
        fails += 1
        print(f"FAIL {name}: got={got!r}, want={want!r}")
    else:
        print(f"OK   {name}")


eq("0 maps to base flea level 15", tarkov_api.resolve_flea_min_level("x", 0, False), 15)
eq("25 passes through", tarkov_api.resolve_flea_min_level("x", 25, False), 25)
eq("40 passes through", tarkov_api.resolve_flea_min_level("x", 40, False), 40)
eq("99 returns None", tarkov_api.resolve_flea_min_level("x", 99, False), None)
eq("no_flea returns None", tarkov_api.resolve_flea_min_level("x", 20, True), None)

m4a1_lv = tarkov_api.resolve_flea_min_level("5447a9cd4bdc2dbd208b4567", None, False)
eq("fallback from mapdata regular/items resolves M4A1 -> 25", m4a1_lv, 25)

raise SystemExit(1 if fails else 0)
