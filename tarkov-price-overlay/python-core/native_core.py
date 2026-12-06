"""Temporary bindings while the HTTP backend is migrated to Rust."""

import ctypes
from functools import lru_cache
import json
from pathlib import Path
import sys

import numpy as np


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
    library.dact_ocr_init.argtypes = [ctypes.c_char_p]
    library.dact_ocr_init.restype = ctypes.c_void_p
    library.dact_ocr_read.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_float, ctypes.c_uint32]
    library.dact_ocr_read.restype = ctypes.c_void_p
    library.dact_ocr_text_rule.argtypes = [ctypes.c_char_p, ctypes.c_uint32]
    library.dact_ocr_text_rule.restype = ctypes.c_void_p
    library.dact_capture.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int32, ctypes.c_int32, ctypes.c_uint32, ctypes.c_uint32]
    library.dact_capture.restype = ctypes.c_void_p
    library.dact_tooltip.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_int32, ctypes.c_int32, ctypes.c_int32]
    library.dact_tooltip.restype = ctypes.c_void_p
    library.dact_shot_pose.argtypes = [ctypes.c_char_p]
    library.dact_shot_pose.restype = ctypes.c_void_p
    library.dact_latest_shot.argtypes = [ctypes.c_char_p]
    library.dact_latest_shot.restype = ctypes.c_void_p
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


@lru_cache(maxsize=1)
def warmup_ocr():
    _call(_library().dact_ocr_init, str(_assets()).encode("utf-8"))


def read_rgb(image, scale=1.5, filter_background=False):
    if image.ndim != 3 or image.shape[2] != 3:
        raise ValueError("native OCR expects an RGB image")
    if not image.size:
        return []
    warmup_ocr()
    image = np.ascontiguousarray(image, dtype=np.uint8)
    height, width = image.shape[:2]
    regions = _call(_library().dact_ocr_read, image.ctypes.data, image.nbytes, width, height, scale, filter_background)
    return [(region["bounds"], region["text"], region["confidence"]) for region in regions]


def text_rule(text, operation):
    return _call(_library().dact_ocr_text_rule, (text or "").encode("utf-8"), operation)


def capture_bgra(x, y, width, height):
    if not 0 < width <= 32768 or not 0 < height <= 32768 or width * height > 64_000_000:
        raise ValueError("invalid screen capture dimensions")
    image = np.empty((height, width, 4), dtype=np.uint8)
    _call(_library().dact_capture, image.ctypes.data, image.nbytes, x, y, width, height)
    return image


def detect_tooltip(image, operation, screen_height=0, cursor=(0, 0)):
    image = np.ascontiguousarray(image, dtype=np.uint8)
    height, width = image.shape[:2]
    channels = 1 if image.ndim == 2 else image.shape[2]
    return _call(_library().dact_tooltip, image.ctypes.data, image.nbytes, width, height, channels, operation, screen_height, *cursor)


def parse_shot_name(name):
    return _call(_library().dact_shot_pose, name.encode("utf-8"))


def latest_shot(directory):
    return _call(_library().dact_latest_shot, str(directory).encode("utf-8"))
