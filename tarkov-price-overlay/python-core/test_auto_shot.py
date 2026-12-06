import sys
import unittest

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

    def test_pause_edge_and_ctrl_guard(self) -> None:
        clk = FakeClock()
        key_states = {a.VK_PAUSE: 0, a.VK_CONTROL: 0}
        sent: list[int] = []
        fg = [False]
        ctl = a.AutoShotController(
            now_fn=clk,
            key_state_fn=lambda vk: key_states.get(vk, 0),
            is_game_fn=lambda: fg[0],
            send_vk_fn=lambda vk: sent.append(vk) or True,
            shot_vk_fn=lambda: a.VK_SNAPSHOT,
        )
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

    def test_three_second_interval_and_foreground_guard(self) -> None:
        clk = FakeClock(10.0)
        key_states = {a.VK_PAUSE: 0, a.VK_CONTROL: 0}
        sent: list[int] = []
        fg = [True]
        ctl = a.AutoShotController(
            now_fn=clk,
            key_state_fn=lambda vk: key_states.get(vk, 0),
            is_game_fn=lambda: fg[0],
            send_vk_fn=lambda vk: sent.append(vk) or True,
            shot_vk_fn=lambda: a.VK_SNAPSHOT,
        )
        self.assertEqual(ctl.status()["interval_ms"], 3000)
        key_states[a.VK_PAUSE] = 0x8000
        ctl.step()
        self.assertEqual(len(sent), 1)
        self.assertTrue(ctl.status()["in_game"])
        key_states[a.VK_PAUSE] = 0

        clk.t = 11.0
        ctl.step()
        clk.t = 12.95
        ctl.step()
        self.assertEqual(len(sent), 1)

        clk.t = 13.0
        ctl.step()
        self.assertEqual(len(sent), 2)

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

    def test_uipi_error_reporting_and_api_toggle(self) -> None:
        clk = FakeClock(50.0)
        ok_flag = [False]
        ctl = a.AutoShotController(
            now_fn=clk,
            key_state_fn=lambda _vk: 0,
            is_game_fn=lambda: True,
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
