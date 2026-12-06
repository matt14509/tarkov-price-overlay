"""Python interface to the native OCR engine, pending the HTTP migration."""

from native_core import Frame, read_screen, text_rule


def is_price_or_status_line(text: str) -> bool:
    return text_rule(text, 0)


def unwrap_nospace_item(text: str) -> str | None:
    return text_rule(text, 1)


def recognize_text_fragments(image: Frame, skip_bg_filter: bool = False, mag_ratio: float = 1.5) -> list[str]:
    return [text for _, text, _ in read_screen(image, mag_ratio, filter_background=not skip_bg_filter)]


def recognize_text(image: Frame) -> str:
    return " ".join(recognize_text_fragments(image)).strip()
