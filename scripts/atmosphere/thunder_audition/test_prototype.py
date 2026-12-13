"""Standalone numerical/admission checks; not perceptual acceptance tests."""

import unittest

import numpy as np

from prototype import MAX_SEGMENTS, deposit_interval, preflight_acoustic_segments


class ArrivalMeasureTests(unittest.TestCase):
    def deposited(self, start, end, pressure, frames=4):
        endpoints = np.zeros(frames)
        diff = np.zeros(frames)
        deposit_interval(diff, endpoints, start, end, pressure)
        return endpoints + np.cumsum(diff)

    def test_interior_and_reversed_intervals_preserve_measure(self):
        np.testing.assert_allclose(self.deposited(.5, 2.5, 4), [1, 2, 1, 0])
        np.testing.assert_allclose(self.deposited(2.5, .5, 4), [1, 2, 1, 0])

    def test_partial_clipping_discards_original_outside_measure(self):
        np.testing.assert_allclose(self.deposited(-2, 2, 4), [1, 1, 0, 0])
        np.testing.assert_allclose(self.deposited(2, 6, 4), [0, 0, 1, 1])
        np.testing.assert_allclose(self.deposited(-1, 5, 6), [1, 1, 1, 1])

    def test_last_bin_and_full_window_retain_their_measure(self):
        np.testing.assert_allclose(self.deposited(3.5, 4, 2), [0, 0, 0, 2])
        np.testing.assert_allclose(self.deposited(0, 4, 4), [1, 1, 1, 1])

    def test_excluded_intervals_and_points_deposit_nothing(self):
        for a, b in [(-2, -1), (-2, 0), (4, 7), (-.2, -.2), (4, 4), (8, 8)]:
            np.testing.assert_array_equal(self.deposited(a, b, 4), np.zeros(4))

    def test_degenerate_points_use_fractional_delay_with_clipped_taps(self):
        np.testing.assert_allclose(self.deposited(1.25, 1.25, 4), [0, 3, 1, 0])
        np.testing.assert_allclose(self.deposited(0, 0, 4), [4, 0, 0, 0])
        np.testing.assert_allclose(self.deposited(3, 3, 4), [0, 0, 0, 4])
        np.testing.assert_allclose(self.deposited(3.5, 3.5, 4), [0, 0, 0, 2])

    def test_nonfinite_inputs_and_mismatched_buffers_are_rejected(self):
        with self.assertRaises(ValueError):
            deposit_interval(np.zeros(3), np.zeros(4), 0, 1, 1)
        for value in [float("nan"), float("inf")]:
            with self.assertRaises(ValueError):
                self.deposited(value, 1, 1)
            with self.assertRaises(ValueError):
                self.deposited(0, 1, value)


class AdmissionTests(unittest.TestCase):
    def test_exact_cap_is_admitted_and_larger_request_rejected(self):
        path = np.array([[0., 0., 0.], [float(MAX_SEGMENTS)*2, 0., 0.]])
        self.assertEqual(preflight_acoustic_segments([(path, 1.)], 2.), MAX_SEGMENTS)
        with self.assertRaises(ValueError):
            preflight_acoustic_segments([(path, 1.)], 1.)
        with self.assertRaises(ValueError):
            preflight_acoustic_segments([(path, 1.), (path[:2]*.001, 1.)], 2.)

    def test_invalid_spacing_is_rejected_before_generation(self):
        path = np.array([[0., 0., 0.], [1., 0., 0.]])
        for spacing in [0., -1., float("inf"), float("nan")]:
            with self.assertRaises(ValueError):
                preflight_acoustic_segments([(path, 1.)], spacing)

    def test_zero_length_geometry_is_rejected_before_generation(self):
        with self.assertRaises(ValueError):
            preflight_acoustic_segments([(np.zeros((2, 3)), 1.)], 2.)


if __name__ == "__main__":
    unittest.main()
