"""Python interface to the native OCR engine, pending the HTTP migration."""

import numpy as np

from native_core import read_rgb, text_rule


def is_price_or_status_line(text: str) -> bool:
    return text_rule(text, 0)


def unwrap_nospace_item(text: str) -> str | None:
    return text_rule(text, 1)


def recognize_text_fragments(image: np.ndarray, skip_bg_filter: bool = False, mag_ratio: float = 1.5) -> list[str]:
    rgb = np.repeat(image[:, :, None], 3, axis=2) if image.ndim == 2 else image[:, :, [2, 1, 0]]
    return [text for _, text, _ in read_rgb(rgb, mag_ratio, filter_background=image.ndim == 3 and not skip_bg_filter)]


def recognize_text(image: np.ndarray) -> str:
    return " ".join(recognize_text_fragments(image)).strip()
