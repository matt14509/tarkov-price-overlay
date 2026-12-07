"""Temporary bindings while the HTTP backend is migrated to Rust."""

import ctypes
from dataclasses import dataclass
from functools import lru_cache
import json
from pathlib import Path
import sys


@dataclass
class Frame:
    width: int
    height: int
    channels: int
    pixels: bytes | bytearray

    @property
    def size(self):
        return len(self.pixels)

    @property
    def ndim(self):
        return 2 if self.channels == 1 else 3

    @property
    def shape(self):
        return (self.height, self.width) if self.channels == 1 else (self.height, self.width, self.channels)

    def save_png(self, path):
        _call(_library().dact_save_png, str(path).encode("utf-8"), _buffer(self.pixels), self.size, self.width, self.height, self.channels)

    def nearly_black(self):
        colors = 1 if self.channels == 1 else 3
        return bool(self.pixels) and all(max(self.pixels[offset::self.channels]) < 8 for offset in range(colors))


def as_frame(image):
    if isinstance(image, Frame):
        return image
    # Existing diagnostics and tests also pass arrays implementing the buffer protocol.
    data = memoryview(image)
    if data.format != "B" or data.ndim not in (2, 3):
        raise ValueError("capture data must contain 8-bit pixels")
    height, width = data.shape[:2]
    return Frame(width, height, 1 if data.ndim == 2 else data.shape[2], data.tobytes())


def _assets():
    if getattr(sys, "frozen", False):
        return Path(sys._MEIPASS) / "native"
    return Path(__file__).resolve().parent.parent / "native-core" / "models"


@lru_cache(maxsize=1)
def _library():
    dll_path = _assets() / "dact_native.dll"
    if not dll_path.is_file():
        raise RuntimeError(f"Native engine missing at {dll_path}. Run scripts\\prepare-native.ps1 before starting from source.")
    library = ctypes.CDLL(str(dll_path))
    library.dact_free.argtypes = [ctypes.c_void_p]
    library.dact_free.restype = None
    library.dact_read_quest_log.argtypes = [ctypes.c_char_p, ctypes.c_uint64]
    library.dact_read_quest_log.restype = ctypes.c_void_p
    library.dact_ocr_init.argtypes = [ctypes.c_char_p]
    library.dact_ocr_init.restype = ctypes.c_void_p
    library.dact_ocr_read.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_float, ctypes.c_uint32]
    library.dact_ocr_read.restype = ctypes.c_void_p
    library.dact_exfil_image.argtypes = [ctypes.c_char_p, ctypes.c_uint32]
    library.dact_exfil_image.restype = ctypes.c_void_p
    library.dact_save_png.argtypes = [ctypes.c_char_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32]
    library.dact_save_png.restype = ctypes.c_void_p
    library.dact_stitch_tiles.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_void_p, ctypes.c_size_t]
    library.dact_stitch_tiles.restype = ctypes.c_void_p
    library.dact_ocr_text_rule.argtypes = [ctypes.c_char_p, ctypes.c_uint32]
    library.dact_ocr_text_rule.restype = ctypes.c_void_p
    library.dact_capture.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int32, ctypes.c_int32, ctypes.c_uint32, ctypes.c_uint32]
    library.dact_capture.restype = ctypes.c_void_p
    library.dact_displays.argtypes = []
    library.dact_displays.restype = ctypes.c_void_p
    library.dact_cursor.argtypes = []
    library.dact_cursor.restype = ctypes.c_void_p
    library.dact_tooltip.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_int32, ctypes.c_int32, ctypes.c_int32]
    library.dact_tooltip.restype = ctypes.c_void_p
    library.dact_shot_pose.argtypes = [ctypes.c_char_p]
    library.dact_shot_pose.restype = ctypes.c_void_p
    library.dact_latest_shot.argtypes = [ctypes.c_char_p]
    library.dact_latest_shot.restype = ctypes.c_void_p
    library.dact_shot_summary.argtypes = [ctypes.c_char_p]
    library.dact_shot_summary.restype = ctypes.c_void_p
    library.dact_hazards.argtypes = [ctypes.c_char_p]
    library.dact_hazards.restype = ctypes.c_void_p
    library.dact_raster_polygons.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_double, ctypes.c_double, ctypes.c_char_p]
    library.dact_raster_polygons.restype = ctypes.c_void_p
    library.dact_raster_areas.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_double, ctypes.c_double, ctypes.c_double, ctypes.c_char_p]
    library.dact_raster_areas.restype = ctypes.c_void_p
    return library


def _call(operation, *args):
    result = operation(*args)
    try:
        response = json.loads(ctypes.string_at(result))
    finally:
        _library().dact_free(result)
    if "error" in response:
        raise RuntimeError(response["error"])
    return response["value"]


def read_quest_log(path, offset):
    return _call(_library().dact_read_quest_log, str(path).encode("utf-8"), offset)


@lru_cache(maxsize=1)
def warmup_ocr():
    _call(_library().dact_ocr_init, str(_assets()).encode("utf-8"))


def _buffer(pixels):
    if isinstance(pixels, bytes):
        return ctypes.c_char_p(pixels)
    return (ctypes.c_ubyte * len(pixels)).from_buffer(pixels)


def read_screen(image, scale=1.5, filter_background=False):
    image = as_frame(image)
    if not image.size:
        return []
    warmup_ocr()
    layout = {1: 1, 3: 2, 4: 3}[image.channels]
    regions = _call(_library().dact_ocr_read, _buffer(image.pixels), image.size, image.width, image.height, layout, scale, filter_background and image.channels != 1)
    return [(region["bounds"], region["text"], region["confidence"]) for region in regions]


def exfil_banner(path):
    return _call(_library().dact_exfil_image, str(path).encode("utf-8"), 0)


def read_exfil(path):
    warmup_ocr()
    regions = _call(_library().dact_exfil_image, str(path).encode("utf-8"), 1)
    return [(region["bounds"], region["text"], region["confidence"]) for region in regions]


def text_rule(text, operation):
    return _call(_library().dact_ocr_text_rule, (text or "").encode("utf-8"), operation)


def capture_bgra(x, y, width, height):
    if not 0 < width <= 32768 or not 0 < height <= 32768 or width * height > 64_000_000:
        raise ValueError("invalid screen capture dimensions")
    image = Frame(width, height, 4, bytearray(width * height * 4))
    _call(_library().dact_capture, _buffer(image.pixels), image.size, x, y, width, height)
    return image


def displays():
    return _call(_library().dact_displays)


def cursor():
    return _call(_library().dact_cursor)


def detect_tooltip(image, operation, screen_height=0, cursor=(0, 0)):
    image = as_frame(image)
    return _call(_library().dact_tooltip, _buffer(image.pixels), image.size, image.width, image.height, image.channels, operation, screen_height, *cursor)


def parse_shot_name(name):
    return _call(_library().dact_shot_pose, name.encode("utf-8"))


def latest_shot(directory):
    return _call(_library().dact_latest_shot, str(directory).encode("utf-8"))


def shot_summary(directory):
    return tuple(_call(_library().dact_shot_summary, str(directory).encode("utf-8")))


def apply_hazards(operation, hazards, **options):
    payload = json.dumps({"op": operation, "hazards": hazards, **options}, ensure_ascii=False).encode("utf-8")
    return _call(_library().dact_hazards, payload)


def raster_polygons(polygons, x, z, width, height):
    if not 0 < width or not 0 < height or width * height > 16_000_000:
        raise ValueError("invalid map raster dimensions")
    image = Frame(width, height, 1, bytearray(width * height))
    payload = json.dumps(polygons, ensure_ascii=False).encode("utf-8")
    _call(_library().dact_raster_polygons, _buffer(image.pixels), image.size, width, height, x, z, payload)
    return image


def raster_areas(mask, x, z, min_area, hazards=None):
    image = as_frame(mask)
    if image.channels != 1:
        raise ValueError("hazard masks must be grayscale")
    payload = None if hazards is None else json.dumps(hazards, ensure_ascii=False).encode("utf-8")
    return _call(_library().dact_raster_areas, _buffer(image.pixels), image.size, image.width, image.height, x, z, min_area, payload)


def stitch_tiles(path, size, crop, tiles):
    encoded = bytearray()
    manifest = []
    for x, y, tile in tiles:
        if len(encoded) + len(tile) > 128 * 1024 * 1024:
            raise ValueError("map tile data exceeds the buffer limit")
        start = len(encoded)
        encoded.extend(tile)
        manifest.append({"x": x, "y": y, "start": start, "end": len(encoded)})
    plan = json.dumps({"size": size, "crop": crop, "tiles": manifest}).encode("utf-8")
    return _call(_library().dact_stitch_tiles, plan, str(path).encode("utf-8"), _buffer(encoded), len(encoded))
