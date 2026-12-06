import os
import sys
from datetime import datetime

from native_core import Frame, capture_bgra, displays

DEBUG_DIR = os.path.join(os.path.dirname(__file__), "_debug_captures")
# Set TARKOV_DEBUG_CAPTURE=1 to write each capture to disk (slows lookup).
DEBUG_SAVE = os.environ.get("TARKOV_DEBUG_CAPTURE", "0") == "1"


def capture_region(x: int, y: int, width: int, height: int) -> Frame:
    region = {"left": x, "top": y, "width": width, "height": height}
    if sys.platform == "win32":
        image = capture_bgra(x, y, width, height)
    else:
        import mss

        with mss.mss() as sct:
            shot = sct.grab(region)
            image = Frame(shot.width, shot.height, 4, shot.bgra)

    if DEBUG_SAVE:
        os.makedirs(DEBUG_DIR, exist_ok=True)
        ts = datetime.now().strftime("%H%M%S")
        debug_path = os.path.join(
            DEBUG_DIR, f"capture_{ts}_x{x}_y{y}_{width}x{height}.png"
        )
        image.save_png(debug_path)
        print(f"[capture] region={region} -> {debug_path}")
    else:
        print(f"[capture] region={region}")

    return image


def monitors():
    if sys.platform == "win32":
        return displays()
    import mss

    with mss.mss() as screen:
        return screen.monitors
