import unittest
from unittest.mock import patch

import reference


class ReferenceTest(unittest.TestCase):
    def test_key_usage_count_is_not_an_item_quantity(self):
        key = {"id": "key1", "name": "Checkpoint key", "types": ["keys"]}
        quests = {
            "open": {"id": "open", "name": "Open doors", "objectives": [
                {"type": "useItem", "items": ["key1"], "count": 75},
            ]},
            "bring": {"id": "bring", "name": "Bring keys", "objectives": [
                {"type": "giveItem", "items": ["key1"], "count": 2, "foundInRaid": True},
            ]},
        }
        docs = {"items": {"items": {"key1": key}}, "tasks": {"tasks": quests}}
        with patch.object(reference, "_document", side_effect=lambda _, suffix: docs.get(suffix, {})), \
             patch.object(reference, "_date", return_value=None):
            article = reference.Catalog("en", "regular").entry("key", "key1", {"open": "started"})
        self.assertEqual(article["kind"], "key")
        self.assertEqual([(r["entry"]["id"], r["count"], r["fir"]) for r in article["items"]],
                         [("open", None, False), ("bring", 2, True)])

    def test_wiki_links_keep_the_article_or_fall_back_to_wiki_search(self):
        url = "https://escapefromtarkov.fandom.com/wiki/Health_Care_Privacy_-_Part_2"
        self.assertEqual(reference._wiki(url, "Quest"), url)
        self.assertEqual(reference._wiki("https://example.org/wiki/Quest", "A quest"),
                         "https://escapefromtarkov.fandom.com/wiki/Special:Search?query=A+quest")

    def test_raid_packs_only_selected_map_objectives_and_keeps_alternatives(self):
        maps = {
            "map-a": {"normalizedName": "customs", "name": "Customs", "raidDuration": 40},
            "map-b": {"normalizedName": "woods", "name": "Woods"},
        }
        items = {
            iid: {"id": iid, "name": name, "types": ["keys"] if iid.startswith("key") else []}
            for iid, name in [("key-a", "First key"), ("key-b", "Other key"), ("key-c", "Woods key"),
                              ("marker", "Marker"), ("food-a", "First food"), ("food-b", "Other food")]
        }
        tasks = {
            "active": {"id": "active", "name": "Active quest", "objectives": [
                {"id": "a1", "type": "mark", "maps": ["map-a"], "markerItem": "marker", "count": 1,
                 "requiredKeys": [["key-a", "key-b"]]},
                {"id": "a2", "type": "mark", "maps": ["map-a"], "markerItem": "marker", "count": 1},
                {"id": "a3", "type": "plantItem", "maps": ["map-a"], "items": ["food-a", "food-b"], "count": 3},
                {"id": "a4", "type": "mark", "maps": ["map-b"], "markerItem": "marker", "count": 4,
                 "requiredKeys": [["key-c"]]},
                {"id": "a5", "type": "plantItem", "maps": ["map-a"], "items": ["food-b"], "foundInRaid": True},
            ], "neededKeys": [{"map": "map-a", "keys": ["key-a", "key-b"]}, {"map": "map-b", "keys": ["key-c"]}]},
            "inactive": {"id": "inactive", "name": "Inactive quest", "map": "map-a"},
            "elsewhere": {"id": "elsewhere", "name": "Other map", "map": "map-b"},
        }
        docs = {"maps": {"maps": maps}, "items": {"items": items}, "tasks": {"tasks": tasks}}
        with patch.object(reference, "_document", side_effect=lambda _, suffix: docs.get(suffix, {})), \
             patch.object(reference.radar, "map_features", return_value={}):
            result = reference.Catalog("en", "regular").raid("customs", {"active", "elsewhere"})
        plan = result["plan"]
        self.assertEqual(plan["raid_min"], 40)
        self.assertEqual([row["entry"]["id"] for row in plan["quests"]], ["active"])
        quest = plan["quests"][0]
        self.assertEqual([[entry["id"] for entry in group] for group in quest["keys"]], [["key-a", "key-b"]])
        self.assertEqual([([entry["id"] for entry in row["choices"]], row["count"]) for row in quest["supplies"]],
                         [(["marker"], 2), (["food-a", "food-b"], 3)])


if __name__ == "__main__":
    unittest.main()
