import radar  # noqa: F401
import loot_sources

fails = 0


def check(name, cond, detail=""):
    global fails
    if not cond:
        fails += 1
        print(f"FAIL {name}: {detail}")
    else:
        print(f"OK   {name}")


def main():
    thermite = "60391a8b3364dc22b04d0ce5"
    eagle = "5d6fc78386f77449d825f9dc"

    res_ru = loot_sources.search_items("термит", lang="ru", map_slug="customs")
    check("search RU finds Thermite", any(x["id"] == thermite for x in res_ru), str(res_ru[:2]))

    res_yo = loot_sources.search_items("орел", lang="ru", map_slug="customs")
    check("search RU yo/e folding finds Eagle", any(x["id"] == eagle for x in res_yo), str(res_yo[:2]))

    multi = loot_sources.containers_for_ids([thermite, eagle], lang="ru", map_slug="customs")
    check("multi id resolves 2 items", len(multi) == 2, str(len(multi)))
    t_entry = next((x for x in multi if x["id"] == thermite), None)
    check(
        "customs Thermite top container is technical-supply-crate",
        bool(t_entry and t_entry["containers"] and t_entry["containers"][0]["key"] == "technical-supply-crate"),
        str(t_entry),
    )

    raise SystemExit(1 if fails else 0)


if __name__ == "__main__":
    main()
