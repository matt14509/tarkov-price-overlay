"""캡처 조각 안에 EFT 툴팁 패널(또는 바닥 이름표)이 '떠 있는지' 판정 — 11-04.

왜: 인벤토리에서는 아이템에 마우스를 올리고 잠깐 뒤에야 이름 툴팁이 뜬다. 그 전에 F2 를 누르면 캡처 상자에 툴팁 대신
인벤토리 칸 글자(짧은 이름·개수)가 찍혀 엉뚱한 아이템으로 매칭되거나 못 찾는다(사용자는 '인식을 못한다'로 느낌).
조회 직전에 툴팁이 떠 있는지 보고, 없으면 잠깐 기다렸다 다시 찍는다(main.py _wait_for_tooltip).

판정(11-03 게임 스크린샷 실측, 1.3.0): 툴팁 안쪽은 순검정(회색값 중앙 0), 둘레 1px 테두리는 87 안팎으로 일정하다.
인벤토리 장비 칸·빈 칸도 어둡지만 바탕이 10~28 로 순검정이 아니고 87 테두리가 없다. 그래서
  툴팁  = 순검정 덩어리(어두운 픽셀 중앙 ≤ 6) + 밝은 글자 + 잘리지 않은 면 중 하나 이상이 87 테두리
  이름표 = 순검정 덩어리 + 밝은 글자(바닥 아이템 이름표는 테두리 없음)
닫힘 연산은 쓰지 않는다(1px 테두리가 메워져 바깥 어두운 영역과 합쳐진다). 캡처 상자에 툴팁이 잘려 들어오는 경우가 많아
가장자리에 닿은 덩어리는 가로세로 비율을 따지지 않는다. 거래 화면의 'SPACE 거래하기' 패널(바탕 24)은 툴팁이 아니다.

빗나가도 안전한 방향: 없는 툴팁을 '있다'고 보면 지금처럼 바로 읽고, 있는 툴팁을 '없다'고 보면 최대 대기 시간만큼 늦어질 뿐이다.

11-09 문턱 넓힘(통계: 1.2.7 뒤 같은 설치 64곳의 중간 응답 350→829ms, 1920x1080 은 920ms — 그 화면에선 판정이 늘 '없음'이라 조회마다
상한 0.6초를 다 기다림. 2560x1440·2880x1620 만 정상). 원래 문턱은 이 PC(1440p) 한 곳의 실측에 딱 붙어 있었다: 글자 픽셀(>150) 비율의
중앙이 1.6% 인데 하한이 1%, 테두리는 76~98. 다른 화면 높이는 UI 가 줄거나 커져 글자 획·1px 테두리가 섞인 색으로 그려진다.
이 PC 캡처(툴팁 544장·인벤토리 조각 960장)를 0.75~1.5배로 바꿔 비교(dev/…audit tip_eval): 원래 규칙은 원본 94.7% → 그 밖 0.4~9.6%,
새 규칙(글자 >110 이 1.5% 이상, 테두리 중앙 55~110 + 그 ±18 안에 70%)은 전 배율 93.6~94.7%, 인벤토리 오탐 0.6% → 1.0~1.4%.
바닥 이름표(테두리 없음) 쪽은 넓혀도 검출이 안 늘고 오탐만 늘어 그대로 둔다. 실화면(1080p)으로는 미확인 — 빗나가는 PC 는
main.py 의 자가 보정이 받는다.
"""
from __future__ import annotations

import numpy as np

from native_core import detect_tooltip


# Operation codes of dact_tooltip in native-core/src/lib.rs.
_PANEL = 0
_LABEL_PANEL = 1
_NEAR_CURSOR = 2
_NOSPACE_BANNER = 3
_ANY_LABEL = 4


def find_panel(image: np.ndarray | None, need_border: bool = True) -> dict | None:
    if image is None or image.size == 0:
        return None
    return detect_tooltip(image, _PANEL if need_border else _LABEL_PANEL)


def find_tooltips(image: np.ndarray | None, screen_h: int, cursor: tuple[int, int]) -> list[dict]:
    if image is None or image.size == 0 or screen_h <= 0:
        return []
    return detect_tooltip(image, _NEAR_CURSOR, screen_h, cursor)


def has_tooltip(image: np.ndarray | None) -> bool:
    if image is None or getattr(image, "size", 0) == 0:
        return True
    return find_panel(image, need_border=True) is not None


def has_nospace_banner(image: np.ndarray | None) -> bool:
    if image is None or getattr(image, "size", 0) == 0 or image.ndim < 3:
        return False
    return detect_tooltip(image, _NOSPACE_BANNER)


def has_label(image: np.ndarray | None) -> bool:
    if image is None or getattr(image, "size", 0) == 0:
        return True
    return detect_tooltip(image, _ANY_LABEL)
