"""Regression tests for grouping OCR fragments and matching exit names."""

import radar

fails = 0


def eq(name, got, want):
    global fails
    ok = got == want
    if not ok:
        fails += 1
    print(("OK   " if ok else "FAIL ") + name + ("" if ok else f"\n     got  {got!r}\n     want {want!r}"))


names = ["Klimov Street (Flare)", "Klimov Shopping Mall Exfil", "Pinewood Basement (Co-Op)", "Courtyard", "Primorsky Ave Taxi V-Ex", "Crash Site"]
eq("원문 'Klimov Street (Flare)' ↔ 한국어 화면 'Klimov Street (조명탄 탈출구)'",
   radar.match_exfils(["탈출지점05 Klimov Street (조명단 탈출구)"], names), {"Klimov Street (Flare)"})
eq("괄호까지 같은 이름은 그대로", radar.match_exfils(["06 Pinewood Basement (Co-Op)"], names), {"Pinewood Basement (Co-Op)"})
eq("한두 글자 틀림(Caurtyard)은 비슷한 이름으로", radar.match_exfils(["탈출지점01 Caurtyard ??:??:??"], names), {"Courtyard"})
dup = ["Smugglers' Path (Co-op)", "Smugglers' Path"]
eq("괄호 빼면 다른 탈출구와 같아지는 이름은 괄호 뺀 열쇠를 안 만듦", radar.match_exfils(["Smugglers' Path"], dup), {"Smugglers' Path"})


class R:  # readtext 결과 흉내: (상자, 글자, 신뢰도)
    @staticmethod
    def box(x, y):
        return [[x, y], [x + 50, y], [x + 50, y + 20], [x, y + 20]]


res = [(R.box(300, 100), "V-Ex", 0.9), (R.box(10, 101), "42x/:02 Primorsky Ave", 0.9), (R.box(200, 99), "Taxi", 0.9),
       (R.box(10, 150), "03 Crash Site", 0.9), (R.box(10, 200), "흐림", 0.1)]
lines = radar._join_rows(res, tol=8)
eq("같은 높이 조각을 x 순서로 한 줄로", lines, ["42x/:02 Primorsky Ave Taxi V-Ex", "03 Crash Site"])
eq("이은 줄로 'Primorsky Ave Taxi V-Ex' 맞춤", radar.match_exfils(lines, names), {"Primorsky Ave Taxi V-Ex", "Crash Site"})
# 두 줄로 접힌 긴 이름(실측 16:24 시내 스캐브): 아랫줄 'Parking' 이 같은 줄로 붙어 앞에 오면 안 된다
wrap = [(R.box(10, 300), "게임종료03 Cardinal Apartment Complex", 0.9), (R.box(10, 322), "Parking", 0.9), (R.box(10, 360), "게임종료04 Klimov Shopping Mall Exfil", 0.9)]
wl = radar._join_rows(wrap)
eq("접힌 아랫줄은 따로(글자 높이 절반 기준)", wl[1], "Parking")
eq("접힌 이름은 이웃 줄 이어 붙여 맞춤", radar.match_exfils(wl, ["Cardinal Apartment Complex Parking", "Klimov Shopping Mall Exfil"]),
   {"Cardinal Apartment Complex Parking", "Klimov Shopping Mall Exfil"})

eq("단어 순서가 바뀐 줄(실측 'rarking Cardinal Apartment Complex')도 맞춤",
   radar.match_exfils(["게임종료03 rarking Cardinal Apartment Complex"], ["Cardinal Apartment Complex Parking", "Courtyard"]),
   {"Cardinal Apartment Complex Parking"})
eq("단어 맞추기는 이웃 줄을 이은 것엔 안 씀(서로 다른 탈출구 단어가 섞인 오탐 방지)",
   radar.match_exfils(["01 Smugglers Boat", "02 Path to Lighthouse"], ["Smugglers' Path", "Smugglers' Boat", "Path to Lighthouse"]),
   {"Smugglers' Boat", "Path to Lighthouse"})

RES = ["Armored Train", "Heating Pipe", "Exit to Woods", "Hole in the Wall by the Mountains", "Cliff Descent", "Sewer Manhole", "D-2",
       "Checkpoint Fence", "Bunker Hermetic Door", "Scav Lands (Co-Op)", "Depot Hermetic Door"]
eq("12-04 리저브 실사진 글자 — 6개 전부(접힌 'Hole in the Wall…' 포함)", radar.match_exfils(
    ["게임종료01 Armored Train ??:??:??", "게임종료02 Scav Lands (Co-Op)", "게임종료03 Sewer Manhale", "게임종료04 Maentaing Hale in the Wall by the",
     "게임종료05 Depot Hermetic Daor", "게임종료06 Checkpaint Fence", "지역이동01 세관으로 이동", "지역이동02 삼림으로 이동"], RES),
   {"Armored Train", "Scav Lands (Co-Op)", "Sewer Manhole", "Hole in the Wall by the Mountains", "Depot Hermetic Door", "Checkpoint Fence"})
eq("단어 하나가 아예 다르면 안 맞춤", radar.match_exfils(["04 Path to Shoreline"], ["Path to Lighthouse", "Armored Train"]), set())

RU_SHORE = [
    ("Road to North V-Ex", "Road to North V-Ex"),
    ("А-Выход дорога на север", "Road to North V-Ex"),
    ("Tunnel", "Tunnel"),
    ("Тоннель", "Tunnel"),
    ("Lighthouse", "Lighthouse"),
    ("Маяк", "Lighthouse"),
    ("Path to Lighthouse", "Path to Lighthouse"),
    ("Переход на Маяк", "Path to Lighthouse"),
    ("Smugglers' Path (Co-op)", "Smugglers' Path (Co-op)"),
    ("Путь контрабандиста (Совм.)", "Smugglers' Path (Co-op)"),
    ("Pier Boat", "Pier Boat"),
    ("Лодка на причале", "Pier Boat"),
    ("Climber's Trail", "Climber's Trail"),
    ("Тропа альпиниста", "Climber's Trail"),
    ("Road to Customs", "Road to Customs"),
    ("Дорога на Таможню", "Road to Customs"),
    ("Railway Bridge", "Railway Bridge"),
    ("ЖД-мост", "Railway Bridge"),
]
eq(
    "RU Shoreline OCR (typographic errors + timer + transit suppression)",
    radar.match_exfils(
        [
            "ВЫХОД01 А-Выход дорога на север",
            "ВЫХОД02 Тоннель",
            "ВЫХОД0З Перехад на Маяк",
            "ВЫХОД04 Путь контрабандиста (Совм:)",
            "ВЫХОД05 Лодка на причале ?2.?2:??",
            "ВЫХОД0Б Тропа альпиниста",
            "ПЕРЕХОД01 Переход на Маяк",
        ],
        RU_SHORE,
    ),
    {"Road to North V-Ex", "Tunnel", "Path to Lighthouse", "Smugglers' Path (Co-op)", "Pier Boat", "Climber's Trail"},
)
eq(
    "RU Streets OCR (mixed Cyrillic+Latin + dropped preposition + transit skip)",
    radar.match_exfils(
        [
            "ВЫХОД01 Вход катакомбы",
            "ВЫХОД02 Вентиляционная шахта",
            "ВЫХОДОЗ Канализация",
            "ВЫХОД04 Подвал в Pinewood (Совм:)",
            "ПЕРЕХОД01 Переход на Эпицентр",
        ],
        [
            ("Вход в катакомбы", "Entrance to Catacombs"),
            ("Вентиляционная шахта", "Ventilation Shaft"),
            ("Канализация", "Sewer Manhole"),
            ("Подвал в Pinewood (Совм.)", "Pinewood Basement (Co-Op)"),
        ],
    ),
    {"Entrance to Catacombs", "Ventilation Shaft", "Sewer Manhole", "Pinewood Basement (Co-Op)"},
)
eq(
    "RU Reserve D-2 and homoglyph Road to Customs",
    radar.match_exfils(
        ["ВЫХОД02 Дорога Ha ТаможнЮ", "ВЫХОД03 Д-2", "ВЫХОД01 Ворота 2"],
        [("Дорога на Таможню", "Road to Customs"), ("Д-2", "D-2"), ("Ворота 2", "Gate 2"), ("Ворота 3", "Gate 3")],
    ),
    {"Road to Customs", "D-2", "Gate 2"},
)

print("\n" + ("전부 통과" if not fails else f"실패 {fails}"))
raise SystemExit(1 if fails else 0)
