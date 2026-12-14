"""Headless tests for B05 sample validation and reporting."""

import unittest
from unittest.mock import MagicMock, patch

if __package__:
    from . import cm_b05_bench as bench
else:
    import cm_b05_bench as bench


def capture(timestamps=True):
    period = "timestamp_period_ns=1\n" if timestamps else ""
    return (
        "scene=checker\nchecksum=ed74fd3a1f2e0140\n"
        "generator=B05-V1\nseed=0xb05c2026\nquery_bytes=491520\nsnapshot_bytes=22103384\n"
        "features=SHADER_INT64\nlimits=8192\n"
        "device_ms=12.3\ngeneration_ms=56\nchecked_pack_ms=23.4\n"
        "pipeline_setup_ms=1.1\nsnapshot_upload_ms=22\nbatch_upload_first_trace_ms=1.4\n"
        "adapter=Test CPU\ndriver=Mesa=1\nbackend=Vulkan\ndevice_type=Cpu\n"
        f"int64=true\ntimestamps={str(timestamps).lower()}\n"
        "warmup=2\nsamples=8\npackets=5120\nprofile=debug\n"
        f"{period}"
        "frame,t_wall_s,cpu_encode_ms,cpu_submit_ms,cpu_wait_ms,frame_wall_ms,gpu_trace_ms\n"
        + "".join(f"{i},{i * 0.01},1,2,7,10,{5 if timestamps else ''}\n" for i in range(8))
    )


class ReportTests(unittest.TestCase):
    def test_clock_and_missing_clock(self):
        for enabled in (True, False):
            metadata, rows = bench.parse(capture(enabled), "checker", None, smoke=True)
            self.assertEqual(metadata["driver"], "Mesa=1")
            self.assertEqual(len(rows), 8)
            summary = bench.summarize(rows)
            if enabled:
                self.assertEqual(summary["gpu_trace_ms"]["mean"], 5)
            else:
                self.assertIsNone(summary["gpu_trace_ms"])
            self.assertEqual(summary["low_1pct_batches_per_s"], 100)

    def test_windows_lines_preserve_driver_spaces_and_zero_cpu_intervals(self):
        output = capture().replace("Mesa=1", " Mesa=1 ").replace("\n", "\r\n")
        output = output.replace("device_ms=12.3", "device_ms=0").replace(",1,2,7,", ",1,0,9,")
        meta, rows = bench.parse(output, "checker", None, smoke=True)
        self.assertEqual(meta["driver"], " Mesa=1 ")
        self.assertEqual(bench.summarize(rows)["cpu_submit_ms"]["mean"], 0)

    def test_truncated_invalid_or_inconsistent_samples(self):
        for old, new in (
            ("7,0.07,1,2,7,10,5\n", ""),
            ("2,0.02", "3,0.02"),
            ("0.03", "0.01"),
            (",7,10,5", ",7,9,5"),
            (",7,10,5", ",7,11,5"),
            (",1,2,7", ",nan,2,7"),
            (",7,10,5", ",7,10,-3"),
            (",7,10,5", ",7,10,0"),
            (",7,10,5", ",7,10,"),
            (",7,10,5", ",7,10,5,2"),
            ("true\nwarmup", "false\nwarmup"),
            ("ed74fd3a1f2e0140", "bca1ae4e6f0754f6"),
            ("driver=", "driver=1\ndriver="),
            ("snapshot_bytes=22103384", "snapshot_bytes=0"),
            ("device_ms=12.3", "device_ms=inf"),
            ("timestamp_period_ns=1", "timestamp_period_ns=0"),
            ("seed=0xb05c2026", "seed=0"),
            ("samples=8", "samples=9"),
        ):
            with self.subTest(old=old, new=new), self.assertRaises(ValueError):
                bench.parse(capture().replace(old, new), "checker", None, smoke=True)

    def test_software_smoke_cannot_count_as_hardware_or_full_run(self):
        with self.assertRaises(ValueError):
            bench.parse(capture(), "checker", "Test CPU", smoke=True)
        with self.assertRaises(ValueError):
            bench.parse(capture(), "checker", None, smoke=False)

    def test_tail_rate_uses_average_duration_of_slowest_one_percent(self):
        _, rows = bench.parse(capture(), "checker", None, smoke=True)
        data = [dict(rows[0], frame_wall_ms=i) for i in range(1, 201)]
        summary = bench.summarize(data[::-1])
        self.assertEqual(summary["frame_wall_ms"], {
            "mean": 100.5, "median": 100, "p95": 190, "p99": 198, "max": 200,
        })
        self.assertAlmostEqual(summary["low_1pct_batches_per_s"], 1000 / 199.5)

    def test_paired_schedule(self):
        order = bench.schedule(45, smoke=False)
        self.assertEqual(order, bench.schedule(45, smoke=False))
        self.assertEqual(len(order), 10)
        for i in range(0, 10, 2):
            self.assertCountEqual(order[i:i+2], ["checker", "random"])
        self.assertEqual(bench.schedule(45, smoke=True), order[:2])

    def test_mixed_adapters_cannot_publish_summary(self):
        args = MagicMock(hardware=None, smoke=True, order_seed=45)
        order = bench.schedule(45, smoke=True)
        captures = []
        for i, scene in enumerate(order):
            output = capture().replace("checker", scene).replace(
                bench.CHECKSUMS["checker"], bench.CHECKSUMS[scene])
            output = output.replace("22103384", str(bench.SNAPSHOT_BYTES[scene]))
            captures.append(output.replace("Test CPU", f"CPU {i}"))
        with patch.object(bench, "build", return_value="cm_b05"), \
                patch.object(bench, "host_info"), patch.object(bench, "save") as save, \
                patch.object(bench, "command", side_effect=["abc", "", "rustc", *captures]):
            with self.assertRaisesRegex(ValueError, "device, features or profile"):
                bench.run(args)
        save.assert_called_once()
        self.assertEqual(save.call_args.args[0], args.out / "manifest.json")


if __name__ == "__main__":
    unittest.main()
