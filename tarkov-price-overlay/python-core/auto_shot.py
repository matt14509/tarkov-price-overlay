import json
import os
import sys
import threading
import time
from pathlib import Path
from typing import Callable, Optional

VK_SHIFT = 0x10
VK_CONTROL = 0x11
VK_MENU = 0x12
VK_PAUSE = 0x13
VK_SNAPSHOT = 0x2C
RAID_REFRESH_SEC = 0.5
_MODIFIER_KEYS = (VK_SHIFT, VK_CONTROL, VK_MENU, 0x5B, 0x5C)

_EXTENDED_VK = {VK_SNAPSHOT, 0x21, 0x22, 0x23, 0x24, 0x2D, 0x2E}

_UNITY_KEYS: dict[str, int] = {
    "Pause": VK_PAUSE,
    "Print": VK_SNAPSHOT,
    "SysReq": VK_SNAPSHOT,
    "Insert": 0x2D,
    "Delete": 0x2E,
    "Home": 0x24,
    "End": 0x23,
    "PageUp": 0x21,
    "PageDown": 0x22,
    "Space": 0x20,
    "ScrollLock": 0x91,
    **{f"F{i}": 0x6F + i for i in range(1, 13)},
    **{c: ord(c) for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ"},
    **{f"Alpha{d}": ord(d) for d in "0123456789"},
}

_HOTKEYS = {
    "PrintScreen": VK_SNAPSHOT,
    **{
        key: vk for key, vk in _UNITY_KEYS.items()
        if key not in {"Print", "SysReq"} and not key.startswith("Alpha")
    },
    **{digit: ord(digit) for digit in "0123456789"},
}
_HOTKEY_NAMES = {vk: key for key, vk in _HOTKEYS.items()}


def parse_eft_screenshot_vk(raw: str) -> int:
    try:
        doc = json.loads(raw)
    except Exception:
        return VK_SNAPSHOT
    if not isinstance(doc, dict):
        return VK_SNAPSHOT
    rows = doc.get("keyBindings")
    if not isinstance(rows, list):
        rows = doc.get("allKeyBindings")
    for row in rows if isinstance(rows, list) else []:
        if not isinstance(row, dict) or row.get("keyName") != "MakeScreenshot":
            continue
        variants = row.get("variants")
        for var in variants if isinstance(variants, list) else []:
            if not isinstance(var, dict):
                continue
            codes = var.get("keyCode") or []
            if isinstance(codes, list) and len(codes) == 1 and isinstance(codes[0], str):
                vk = _UNITY_KEYS.get(codes[0])
                if vk:
                    return vk
    return VK_SNAPSHOT


def _control_ini_path() -> Optional[Path]:
    appdata = os.environ.get("APPDATA")
    if not appdata:
        return None
    p = Path(appdata) / "Battlestate Games" / "Escape from Tarkov" / "Settings" / "Control.ini"
    return p if p.is_file() else None


class _EftShotKey:
    def __init__(self) -> None:
        self._at = 0.0
        self._vk = VK_SNAPSHOT

    def __call__(self) -> int:
        now = time.monotonic()
        if now - self._at < 5.0:
            return self._vk
        self._at = now
        p = _control_ini_path()
        if p is not None:
            try:
                self._vk = parse_eft_screenshot_vk(p.read_text(encoding="utf-8-sig", errors="replace"))
            except OSError:
                pass
        return self._vk


if sys.platform == "win32":
    import ctypes
    import ctypes.wintypes as _wt

    _USER32 = ctypes.windll.user32
    _KERNEL32 = ctypes.windll.kernel32

    class _MOUSEINPUT(ctypes.Structure):
        _fields_ = [
            ("dx", _wt.LONG),
            ("dy", _wt.LONG),
            ("mouseData", _wt.DWORD),
            ("dwFlags", _wt.DWORD),
            ("time", _wt.DWORD),
            ("dwExtraInfo", ctypes.c_size_t),
        ]

    class _KEYBDINPUT(ctypes.Structure):
        _fields_ = [
            ("wVk", _wt.WORD),
            ("wScan", _wt.WORD),
            ("dwFlags", _wt.DWORD),
            ("time", _wt.DWORD),
            ("dwExtraInfo", ctypes.c_size_t),
        ]

    class _HARDWAREINPUT(ctypes.Structure):
        _fields_ = [("uMsg", _wt.DWORD), ("wParamL", _wt.WORD), ("wParamH", _wt.WORD)]

    class _INPUT_U(ctypes.Union):
        _fields_ = [("mi", _MOUSEINPUT), ("ki", _KEYBDINPUT), ("hi", _HARDWAREINPUT)]

    class _INPUT(ctypes.Structure):
        _fields_ = [("type", _wt.DWORD), ("u", _INPUT_U)]

    def _win_key_state(vk: int) -> int:
        return int(_USER32.GetAsyncKeyState(vk) & 0xFFFF)

    def _win_is_game_fg() -> bool:
        hwnd = _USER32.GetForegroundWindow()
        if not hwnd:
            return False
        pid = _wt.DWORD(0)
        _USER32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        if pid.value:
            hproc = _KERNEL32.OpenProcess(0x1000, False, pid.value)
            if hproc:
                try:
                    buf = ctypes.create_unicode_buffer(520)
                    sz = _wt.DWORD(520)
                    if _KERNEL32.QueryFullProcessImageNameW(hproc, 0, buf, ctypes.byref(sz)):
                        name = os.path.basename(buf.value).lower()
                        if name.startswith("escapefromtarkov"):
                            return True
                finally:
                    _KERNEL32.CloseHandle(hproc)
        tbuf = ctypes.create_unicode_buffer(128)
        if _USER32.GetWindowTextW(hwnd, tbuf, 128):
            if tbuf.value.strip().lower() == "escapefromtarkov":
                return True
        return False

    def _win_send_vk(vk: int) -> bool:
        scan = 0x37 if vk == VK_SNAPSHOT else int(_USER32.MapVirtualKeyW(vk, 0))
        ext = 0x0001 if vk in _EXTENDED_VK else 0
        dn = _INPUT(type=1, u=_INPUT_U(ki=_KEYBDINPUT(wVk=vk, wScan=scan, dwFlags=ext, time=0, dwExtraInfo=0)))
        up = _INPUT(type=1, u=_INPUT_U(ki=_KEYBDINPUT(wVk=vk, wScan=scan, dwFlags=ext | 0x0002, time=0, dwExtraInfo=0)))
        if _USER32.SendInput(1, ctypes.byref(dn), ctypes.sizeof(_INPUT)) != 1:
            return False
        time.sleep(0.03)
        return _USER32.SendInput(1, ctypes.byref(up), ctypes.sizeof(_INPUT)) == 1

else:
    def _win_key_state(_vk: int) -> int:
        return 0

    def _win_is_game_fg() -> bool:
        return False

    def _win_send_vk(_vk: int) -> bool:
        return False


class AutoShotController:
    def __init__(
        self,
        *,
        toggle_vk: int = VK_PAUSE,
        interval_sec: float = 3.0,
        poll_sec: float = 0.04,
        now_fn: Callable[[], float] = time.monotonic,
        key_state_fn: Callable[[int], int] = _win_key_state,
        is_game_fn: Callable[[], bool] = _win_is_game_fg,
        is_raid_fn: Callable[[], bool],
        send_vk_fn: Callable[[int], bool] = _win_send_vk,
        shot_vk_fn: Optional[Callable[[], int]] = None,
        settings_path: Optional[Path] = None,
    ) -> None:
        self._toggle_vk = toggle_vk
        self._manual_vk: Optional[int] = None
        self._settings_path = settings_path
        self._interval = interval_sec
        self._poll_sec = poll_sec
        self._now = now_fn
        self._key_state = key_state_fn
        self._is_game = is_game_fn
        self._is_raid = is_raid_fn
        self._send_vk = send_vk_fn
        self._shot_vk = shot_vk_fn or _EftShotKey()
        self._lock = threading.Lock()
        self._enabled = False
        self._in_game = False
        self._in_raid = False
        self._next_raid_check = 0.0
        self._prev_down = False
        self._manual_down = False
        self._next_shot = 0.0
        self._count = 0
        self._error: Optional[str] = None
        self._suppress_until = 0.0
        self._stop_ev = threading.Event()
        self._thread: Optional[threading.Thread] = None
        if settings_path is not None:
            try:
                saved = json.loads(settings_path.read_text(encoding="utf-8"))
                self._toggle_vk, self._manual_vk = self._parse_keys(saved["key"], saved["manual_key"])
            except (OSError, ValueError, KeyError, TypeError):
                pass

    def status(self) -> dict:
        with self._lock:
            return self._status()

    def _status(self) -> dict:
        return {
            "enabled": self._enabled,
            "in_game": self._in_game,
            "in_raid": self._in_raid,
            "interval_ms": round(self._interval * 1000),
            "count": self._count,
            "error": self._error,
            "key": _HOTKEY_NAMES[self._toggle_vk],
            "manual_key": _HOTKEY_NAMES.get(self._manual_vk),
            "game_key": _HOTKEY_NAMES.get(self._shot_vk(), "PrintScreen"),
        }

    @staticmethod
    def _parse_keys(key: str, manual_key: Optional[str]) -> tuple[int, Optional[int]]:
        toggle_vk = _HOTKEYS.get(key)
        manual_vk = _HOTKEYS.get(manual_key)
        if toggle_vk is None or (manual_key is not None and manual_vk is None):
            raise ValueError("unsupported_screenshot_key")
        if toggle_vk == manual_vk:
            raise ValueError("duplicate_screenshot_key")
        return toggle_vk, manual_vk

    def set_keys(self, key: str, manual_key: Optional[str]) -> dict:
        toggle_vk, manual_vk = self._parse_keys(key, manual_key)
        with self._lock:
            if manual_vk is None and toggle_vk == self._shot_vk():
                raise ValueError("duplicate_screenshot_key")
            if self._settings_path is not None:
                temporary = self._settings_path.with_suffix(".tmp")
                temporary.write_text(json.dumps({"key": key, "manual_key": manual_key}), encoding="utf-8")
                temporary.replace(self._settings_path)
            if toggle_vk != self._toggle_vk:
                self._prev_down = bool(self._key_state(toggle_vk) & 0x8000)
                self._suppress_until = 0.0
            if manual_vk != self._manual_vk:
                self._manual_down = manual_vk is not None and bool(self._key_state(manual_vk) & 0x8000)
            self._toggle_vk, self._manual_vk = toggle_vk, manual_vk
            return self._status()

    def set_enabled(self, enabled: Optional[bool] = None) -> dict:
        with self._lock:
            new_val = (not self._enabled) if enabled is None else bool(enabled)
            if new_val != self._enabled:
                self._enabled = new_val
                if new_val:
                    self._next_shot = 0.0
                    self._next_raid_check = 0.0
                    self._error = None
                else:
                    self._in_game = False
                    self._in_raid = False
                    self._error = None
                    self._suppress_until = 0.0
            return self._status()

    def step(self) -> None:
        with self._lock:
            toggle_state = self._key_state(self._toggle_vk)
            manual_state = self._key_state(self._manual_vk) if self._manual_vk is not None else 0
            toggle_pressed = not self._prev_down and bool(toggle_state & 0x8001)
            manual_pressed = not self._manual_down and bool(manual_state & 0x8001)
            self._prev_down = bool(toggle_state & 0x8000)
            self._manual_down = bool(manual_state & 0x8000)
            if (toggle_pressed or manual_pressed) and any(self._key_state(vk) & 0x8000 for vk in _MODIFIER_KEYS):
                toggle_pressed = manual_pressed = False

            now = self._now()
            # If Tarkov is rebound while running, its native manual key wins.
            if (
                toggle_pressed and now >= self._suppress_until
                and (self._manual_vk is not None or self._toggle_vk != self._shot_vk())
            ):
                self._enabled = not self._enabled
                self._error = None
                if self._enabled:
                    self._next_shot = 0.0
                    self._next_raid_check = 0.0
            game_focused = (self._enabled or manual_pressed) and self._is_game()
            self._in_game = self._enabled and game_focused
            due = self._in_game and now >= self._next_shot
            if not self._enabled:
                self._in_raid = False
            elif now >= self._next_raid_check or (due and self._in_raid):
                self._next_raid_check = now + RAID_REFRESH_SEC
                try:
                    self._in_raid = self._is_raid()
                except OSError:
                    self._in_raid = False
                if not self._in_raid:
                    self._next_shot = 0.0
            if not game_focused:
                return

            timed = self._in_raid and now >= self._next_shot
            if not (timed or manual_pressed):
                return
            shot_vk = self._shot_vk()
            if self._in_raid:
                self._next_shot = now + self._interval
            # A manual press of Tarkov's own key already reaches the game.
            if manual_pressed and self._manual_vk == shot_vk:
                return

            ok = self._send_vk(shot_vk)
            if shot_vk == self._toggle_vk:
                self._prev_down = bool(self._key_state(shot_vk) & 0x8000)
                self._suppress_until = self._now() + 0.2
            if shot_vk == self._manual_vk:
                self._manual_down = bool(self._key_state(shot_vk) & 0x8000)
            if self._enabled:
                if ok:
                    self._count += int(timed)
                    self._error = None
                else:
                    self._error = "uipi"

    def start(self) -> None:
        if self._thread and self._thread.is_alive():
            return
        self._stop_ev.clear()
        self._prev_down = bool(self._key_state(self._toggle_vk) & 0x8000)
        if self._manual_vk is not None:
            self._manual_down = bool(self._key_state(self._manual_vk) & 0x8000)
        self._thread = threading.Thread(target=self._run, name="auto-shot", daemon=True)
        self._thread.start()

    def stop(self) -> None:
        self._stop_ev.set()

    def _run(self) -> None:
        while not self._stop_ev.wait(self._poll_sec):
            try:
                self.step()
            except Exception as ex:
                print(f"[auto_shot] {ex!r}")


_CTL: Optional[AutoShotController] = None


def get_controller() -> AutoShotController:
    global _CTL
    if _CTL is None:
        from quest_tracker import _list_log_folders, _state_dir, get_tracker
        from radar import _LogMaps

        logs = _LogMaps()

        def in_raid() -> bool:
            path = get_tracker()._effective_install_path()
            return bool(path and logs.in_active_raid(_list_log_folders(path)))

        _CTL = AutoShotController(is_raid_fn=in_raid, settings_path=_state_dir() / "screenshot-keys.json")
    return _CTL
