#!/usr/bin/env python3
"""Tests of demo-rooms.py's own arithmetic (no ffmpeg, no recording): python3 scripts/web/test-demo-rooms.py"""
import importlib.util
import os
import unittest

spec = importlib.util.spec_from_file_location("rooms", os.path.join(os.path.dirname(os.path.abspath(__file__)), "demo-rooms.py"))
rooms = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rooms)


class Strip(unittest.TestCase):
    def test_the_strip_crosses_the_picture_and_comes_back(self):
        # A 2048 wide half: the strip is 512 wide and its left edge goes 0 to 1536.
        self.assertEqual(rooms.strip_place(0, 48, 1536), 0)
        self.assertEqual(rooms.strip_place(24, 48, 1536), 1536)
        self.assertEqual(rooms.strip_place(48, 48, 1536), 0)
        self.assertIn(rooms.strip_place(12, 48, 1536), (767, 768))
        places = [rooms.strip_place(t / 30, 48, 1536) for t in range(48 * 30)]
        self.assertTrue(all(0 <= x <= 1536 for x in places))
        # Slow: never more than 4 pixels of a 2048 wide picture in a frame.
        self.assertLessEqual(max(abs(a - b) for a, b in zip(places, places[1:])), 4)

    def test_a_thin_stretch_is_in_the_parts_own_seconds_and_can_run_to_its_end(self):
        # Clip frames 1674 on, of a part cut from 0.7 s in: 55.1 s of the part to its end.
        (a, b), = rooms.thin_spans([(1674, None)], 0.7, 30)
        self.assertAlmostEqual(a, 55.1)
        self.assertGreater(b, 1e6)
        self.assertEqual(rooms.thin_spans([(0, 30)], 2.0, 30), [])
        self.assertEqual(rooms.thin_spans([(30, 90)], 2.0, 30), [(0.0, 1.0)])

    def test_the_filter_draws_a_quarter_wide_strip_and_an_eighth_wide_one_centred_in_it(self):
        f = rooms.strip_filter(2048, 7.0, 48, [(55.1, 9e9)])
        self.assertIn("crop=w=512:h=ih", f)
        self.assertIn("crop=w=256:h=ih", f)
        self.assertIn("floor(1536*(0.5-0.5*cos(2*PI*(t+7.000)/48)))+128", f)
        self.assertIn("enable='not(between(t,55.10,", f)
        # With no thin stretch the narrow strip is never shown.
        self.assertIn("enable='0'", rooms.strip_filter(2048, 0.0, 48, []))


if __name__ == "__main__":
    unittest.main()
