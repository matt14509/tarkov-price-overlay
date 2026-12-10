from pathlib import Path
from tempfile import TemporaryDirectory
import time
import unittest

from radar import _LogMaps

try:
    import auto_shot as a
except ImportError:
    a = None


class FakeClock:
    def __init__(self, t: float = 100.0) -> None:
        self.t = t

    def __call__(self) -> float:
        return self.t


class TestAutoShot(unittest.TestCase):
    def test_parse_eft_screenshot_vk(self) -> None:
        self.assertIsNotNone(a)
        sample = '{"allKeyBindings":[{"keyName":"MakeScreenshot","variants":[{"keyCode":["Print"]},{"keyCode":[]}]}]}'
        self.assertEqual(a.parse_eft_screenshot_vk(sample), a.VK_SNAPSHOT)
        f11 = '{"allKeyBindings":[{"keyName":"MakeScreenshot","variants":[{"keyCode":["F11"]}]}]}'
        self.assertEqual(a.parse_eft_screenshot_vk(f11), 0x7A)
        empty = '{"allKeyBindings":[{"keyName":"MakeScreenshot","variants":[{"keyCode":[]}]}]}'
        self.assertEqual(a.parse_eft_screenshot_vk(empty), a.VK_SNAPSHOT)
        self.assertEqual(a.parse_eft_screenshot_vk("not-json"), a.VK_SNAPSHOT)

    def test_print_screen_toggles_auto_and_pause_reaches_tarkov(self) -> None:
        control_ini = '{"keyBindings":[{"keyName":"MakeScreenshot","variants":[{"keyCode":["Pause"]}]}]}'
        game_vk = a.parse_eft_screenshot_vk(control_ini)
        self.assertEqual(game_vk, a.VK_PAUSE)
        clock = FakeClock()
        key_states: dict[int, int] = {}
        sent: list[int] = []
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "screenshot-keys.json"
            opts = dict(
                settings_path=path,
                now_fn=clock,
                key_state_fn=lambda vk: key_states.get(vk, 0),
                is_game_fn=lambda: True,
                is_raid_fn=lambda: True,
                send_vk_fn=lambda vk: sent.append(vk) or True,
                shot_vk_fn=lambda: game_vk,
            )
            ctl = a.AutoShotController(**opts)
            self.assertEqual(ctl.set_keys("PrintScreen", None)["game_key"], "Pause")
            ctl.set_keys("PrintScreen", "Pause")
            ctl = a.AutoShotController(**opts)
            self.assertEqual((ctl.status()["key"], ctl.status()["manual_key"]), ("PrintScreen", "Pause"))

            key_states[a.VK_PAUSE] = 0x8000
            ctl.step()
            self.assertFalse(ctl.status()["enabled"])
            self.assertEqual(sent, [])
            key_states[a.VK_PAUSE] = 0

            key_states[a.VK_SNAPSHOT] = 0x8000
            ctl.step()
            key_states[a.VK_SNAPSHOT] = 0
            ctl.step()
            self.assertTrue(ctl.status()["enabled"])
            self.assertEqual(sent, [a.VK_PAUSE])
            clock.t += 3
            ctl.step()
            self.assertEqual(sent, [a.VK_PAUSE, a.VK_PAUSE])

            key_states[a.VK_SNAPSHOT] = 0x8000
            ctl.step()
            self.assertFalse(ctl.status()["enabled"])

    def test_pause_default_and_ctrl_guard(self) -> None:
        clk = FakeClock()
        key_states = {a.VK_PAUSE: 0, a.VK_CONTROL: 0}
        sent: list[int] = []
        fg = [False]
        ctl = a.AutoShotController(
            now_fn=clk,
            key_state_fn=lambda vk: key_states.get(vk, 0),
            is_game_fn=lambda: fg[0],
            is_raid_fn=lambda: True,
            send_vk_fn=lambda vk: sent.append(vk) or True,
            shot_vk_fn=lambda: a.VK_SNAPSHOT,
        )
        self.assertEqual(ctl.status()["key"], "Pause")
        self.assertIsNone(ctl.status()["manual_key"])
        self.assertFalse(ctl.status()["enabled"])

        key_states[a.VK_CONTROL] = 0x8000
        key_states[a.VK_PAUSE] = 0x0001
        ctl.step()
        self.assertFalse(ctl.status()["enabled"])

        key_states[a.VK_CONTROL] = 0
        key_states[a.VK_PAUSE] = 0x0001
        ctl.step()
        self.assertTrue(ctl.status()["enabled"])
        self.assertEqual(sent, [])

        key_states[a.VK_PAUSE] = 0x0001
        ctl.step()
        self.assertFalse(ctl.status()["enabled"])

        key_states[a.VK_PAUSE] = 0x8000
        ctl.step()
        self.assertTrue(ctl.status()["enabled"])
        ctl.step()
        self.assertTrue(ctl.status()["enabled"])

        key_states[a.VK_PAUSE] = 0
        ctl.step()
        self.assertTrue(ctl.status()["enabled"])

        key_states[a.VK_PAUSE] = 0x8000
        ctl.step()
        self.assertFalse(ctl.status()["enabled"])

    def test_three_second_interval_and_self_trigger_guard(self) -> None:
        clk = FakeClock(10.0)
        key_states = {a.VK_SNAPSHOT: 0, a.VK_CONTROL: 0}
        sent: list[int] = []
        fg = [True]

        def fake_send(vk: int) -> bool:
            sent.append(vk)
            key_states[vk] = 0x0001
            return True

        def fake_key_state(vk: int) -> int:
            val = key_states.get(vk, 0)
            if val & 0x0001:
                key_states[vk] = val & ~0x0001
            return val

        ctl = a.AutoShotController(
            now_fn=clk,
            key_state_fn=fake_key_state,
            is_game_fn=lambda: fg[0],
            is_raid_fn=lambda: True,
            send_vk_fn=fake_send,
            shot_vk_fn=lambda: a.VK_SNAPSHOT,
        )
        ctl.set_keys("PrintScreen", "F10")
        self.assertEqual(ctl.status()["interval_ms"], 3000)
        key_states[a.VK_SNAPSHOT] = 0x8000
        ctl.step()
        self.assertEqual(len(sent), 1)
        self.assertTrue(ctl.status()["in_game"])
        key_states[a.VK_SNAPSHOT] = 0

        clk.t = 10.04
        ctl.step()
        self.assertTrue(ctl.status()["enabled"])

        clk.t = 11.0
        ctl.step()
        clk.t = 12.95
        ctl.step()
        self.assertEqual(len(sent), 1)

        clk.t = 13.0
        ctl.step()
        self.assertEqual(len(sent), 2)
        self.assertTrue(ctl.status()["enabled"])

        fg[0] = False
        clk.t = 16.0
        ctl.step()
        self.assertEqual(len(sent), 2)
        self.assertFalse(ctl.status()["in_game"])

        fg[0] = True
        clk.t = 20.0
        ctl.step()
        self.assertEqual(len(sent), 3)
        clk.t = 22.9
        ctl.step()
        self.assertEqual(len(sent), 3)
        clk.t = 23.0
        ctl.step()
        self.assertEqual(len(sent), 4)

        clk.t = 23.5
        key_states[a.VK_SNAPSHOT] = 0x8000
        ctl.step()
        self.assertFalse(ctl.status()["enabled"])

    def test_saved_keys_apply_independently_and_do_not_repeat_while_held(self) -> None:
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "screenshot-keys.json"
            ctl = a.AutoShotController(is_raid_fn=lambda: True, settings_path=path)
            self.assertEqual(ctl.set_keys("F9", "F10")["manual_key"], "F10")
            with self.assertRaisesRegex(ValueError, "duplicate_screenshot_key"):
                ctl.set_keys("F9", "F9")
            with self.assertRaisesRegex(ValueError, "unsupported_screenshot_key"):
                ctl.set_keys("Invalid", None)

            f9, f10 = 0x78, 0x79
            key_states = {}
            fg = [False]
            sent: list[int] = []
            ctl = a.AutoShotController(
                settings_path=path,
                key_state_fn=lambda vk: key_states.get(vk, 0),
                is_game_fn=lambda: fg[0],
                is_raid_fn=lambda: True,
                send_vk_fn=lambda vk: sent.append(vk) or True,
                shot_vk_fn=lambda: a.VK_SNAPSHOT,
            )
            self.assertEqual((ctl.status()["key"], ctl.status()["manual_key"]), ("F9", "F10"))

            key_states[f10] = 0x8000
            ctl.step()
            fg[0] = True
            ctl.step()
            self.assertEqual(sent, [])
            key_states[f10] = 0
            ctl.step()
            key_states[f10] = 0x8000
            ctl.step()
            ctl.step()
            self.assertEqual(sent, [a.VK_SNAPSHOT])
            self.assertFalse(ctl.status()["enabled"])

            key_states[f9] = 0x8000
            ctl.step()
            self.assertTrue(ctl.status()["enabled"])
            self.assertEqual(sent, [a.VK_SNAPSHOT] * 2)
            ctl.set_keys("F9", None)
            self.assertIsNone(a.AutoShotController(is_raid_fn=lambda: True, settings_path=path).status()["manual_key"])

    def test_manual_key_matching_game_binding_passes_through(self) -> None:
        key_states = {}
        ctl = a.AutoShotController(
            key_state_fn=lambda vk: key_states.get(vk, 0),
            is_game_fn=lambda: True,
            is_raid_fn=lambda: True,
            send_vk_fn=lambda _vk: self.fail("Tarkov already receives this key"),
            shot_vk_fn=lambda: a.VK_SNAPSHOT,
        )
        with self.assertRaisesRegex(ValueError, "duplicate_screenshot_key"):
            ctl.set_keys("PrintScreen", None)
        ctl.set_keys("Pause", "PrintScreen")
        key_states[a.VK_SNAPSHOT] = 0x8000
        ctl.step()
        self.assertFalse(ctl.status()["enabled"])

    def test_raid_logs_detect_start_loading_and_both_end_signals(self) -> None:
        with TemporaryDirectory() as tmp:
            folder = Path(tmp)
            application = folder / "application.log"
            backend = folder / "backend.log"
            logs = _LogMaps()
            start = time.time() - 60

            def add_mark(file, seconds, event):
                stamp = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(start + seconds))
                with file.open("a", encoding="utf-8") as stream:
                    stream.write(f"{stamp}.000|{event}\n")

            self.assertFalse(logs.in_active_raid([]))
            add_mark(application, 0, "scene preset path:maps/woods_preset.bundle")
            self.assertFalse(logs.in_active_raid([folder]))
            add_mark(application, 5, "GameStarted")
            self.assertTrue(logs.in_active_raid([folder]))
            add_mark(backend, 15, "/client/match/local/end")
            self.assertFalse(logs.in_active_raid([folder]))
            add_mark(application, 20, "PrepareSelectedProfileLocally")
            add_mark(application, 22, "scene preset path:maps/customs_preset.bundle")
            self.assertFalse(logs.in_active_raid([folder]))
            add_mark(application, 26, "GameStarted")
            self.assertTrue(logs.in_active_raid([folder]))
            add_mark(application, 34, "PrepareSelectedProfileLocally")
            self.assertFalse(logs.in_active_raid([folder]))

    def test_waits_outside_raid_and_resumes_without_toggling(self) -> None:
        clock = FakeClock()
        sent = []
        keys = {}
        in_raid = False
        focused = True
        ctl = a.AutoShotController(
            now_fn=clock,
            key_state_fn=lambda vk: keys.get(vk, 0),
            is_game_fn=lambda: focused,
            is_raid_fn=lambda: in_raid,
            send_vk_fn=lambda vk: sent.append(vk) or True,
            shot_vk_fn=lambda: a.VK_PAUSE,
        )
        ctl.set_keys("PrintScreen", "F10")
        ctl.set_enabled(True)
        ctl.step()
        self.assertFalse(ctl.status()["in_raid"])
        self.assertTrue(ctl.status()["in_game"])
        self.assertEqual(sent, [])

        keys[a._HOTKEYS["F10"]] = 0x8001
        ctl.step()
        keys.clear()
        self.assertEqual(sent, [a.VK_PAUSE])
        self.assertEqual(ctl.status()["count"], 0)

        in_raid = True
        clock.t += a.RAID_REFRESH_SEC
        ctl.step()
        self.assertTrue(ctl.status()["in_raid"])
        self.assertEqual(ctl.status()["count"], 1)

        in_raid = False
        clock.t += 3
        ctl.step()
        self.assertTrue(ctl.status()["enabled"])
        self.assertFalse(ctl.status()["in_raid"])
        self.assertEqual(ctl.status()["count"], 1)
        self.assertEqual(sent, [a.VK_PAUSE] * 2)

        focused = False
        in_raid = True
        clock.t += a.RAID_REFRESH_SEC
        ctl.step()
        self.assertTrue(ctl.status()["in_raid"])
        self.assertEqual(ctl.status()["count"], 1)
        focused = True
        ctl.step()
        self.assertEqual(ctl.status()["count"], 2)

    def test_uipi_error_reporting_and_api_toggle(self) -> None:
        clk = FakeClock(50.0)
        ok_flag = [False]
        ctl = a.AutoShotController(
            now_fn=clk,
            key_state_fn=lambda _vk: 0,
            is_game_fn=lambda: True,
            is_raid_fn=lambda: True,
            send_vk_fn=lambda _vk: ok_flag[0],
            shot_vk_fn=lambda: a.VK_SNAPSHOT,
        )
        st = ctl.set_enabled(True)
        self.assertTrue(st["enabled"])
        ctl.step()
        self.assertEqual(ctl.status()["error"], "uipi")
        self.assertEqual(ctl.status()["count"], 0)

        ok_flag[0] = True
        clk.t = 53.0
        ctl.step()
        self.assertIsNone(ctl.status()["error"])
        self.assertEqual(ctl.status()["count"], 1)


if __name__ == "__main__":
    unittest.main()
