"""Regression tests for inventory-full NO SPACE prefix unwrapping and red banner rules."""
import sys
import types

if "easyocr" not in sys.modules:
    stub = types.ModuleType("easyocr")
    stub.Reader = object
    sys.modules["easyocr"] = stub

import ocr  # noqa: E402

fails = 0


def eq(name: str, got, want) -> None:
    global fails
    if got == want:
        print(f"OK   {name}")
    else:
        fails += 1
        print(f"FAIL {name}: got {got!r}, want {want!r}")


eq("RU exact", ocr.unwrap_nospace_item("НЕТ МЕСТА (ЭСЛ)"), "ЭСЛ")
eq("RU Latin homoglyphs HET MECTA", ocr.unwrap_nospace_item("HET MECTA (ЭCЛ)"), "ЭCЛ")
eq("RU mixed homoglyphs", ocr.unwrap_nospace_item("HЕT МECТA (Видеокарта)"), "Видеокарта")
eq("RU clipped prefix", ocr.unwrap_nospace_item("МЕСТА (ЭСЛ)"), "ЭСЛ")
eq("RU Недостаточно места", ocr.unwrap_nospace_item("Недостаточно места (ЭСЛ)"), "ЭСЛ")
eq("RU Недостаточно места not dropped as trader status", ocr.is_price_or_status_line("Недостаточно места (ЭСЛ)"), False)
eq("RU trader Недостаточно still dropped", ocr.is_price_or_status_line("Недостаточно денег"), True)
eq("EN NO SPACE", ocr.unwrap_nospace_item("NO SPACE (LEDX)"), "LEDX")
eq("KO 공간 부족", ocr.unwrap_nospace_item("공간 부족 (프로피탈)"), "프로피탈")
eq("Normal item name with parens unchanged", ocr.unwrap_nospace_item("9x19mm ammo pack (50 pcs)"), None)

print("전부 통과" if fails == 0 else f"{fails}건 실패")
sys.exit(1 if fails else 0)
