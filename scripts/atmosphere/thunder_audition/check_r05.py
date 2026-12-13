"""Verify generated-graph R05 captures, integer timing and current scaling.

This checks the recorded numerical contracts. It does not perform listening,
audio recognition, acoustic calibration or perceived-quality scoring.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import math
import xml.etree.ElementTree as ET
from pathlib import Path

import numpy as np

from check_r04 import read_pcm24


def validate_regions(report, capture, graph_edges):
    regions = capture["regions"]
    rate = report["sample_rate_hz"]
    propagation = report["propagation"]
    assert len(regions) == capture["source_count"] <= report["mapping"]["max_regions"]
    assert sum(region["edge_count"] for region in regions) == graph_edges
    heat = sum(region["heating_proxy_a2_s_m"] for region in regions)
    assert math.isclose(heat, capture["heating_proxy_a2_s_m"], rel_tol=1e-12)
    assert all(region["heating_proxy_a2_s_m"] > 0 for region in regions)
    cells = [(region["pulse_id"], *region["cell"]) for region in regions]
    assert cells == sorted(cells) and len(cells) == len(set(cells))
    for region in regions:
        position = region["position_m"]
        distance = math.dist(position, capture["listener_position_m"])
        assert math.isclose(distance, region["listener_distance_m"], rel_tol=1e-12)
        assert all(low <= value <= high for low, value, high in zip(
            region["bounds_min_m"], position, region["bounds_max_m"]
        ))
        assert region["max_edge_length_m"] <= report["mapping"]["max_edge_length_m"]
        assert region["emission_time_us"] >= report["mapping"]["pulse_onset_time_us"]
        expected_gain = report["mapping"]["pressure_scale"] * math.sqrt(
            region["heating_proxy_a2_s_m"] / report["mapping"]["reference_heating_a2_s_m"]
        )
        assert math.isclose(expected_gain, region["gain"], rel_tol=1e-6)
        seconds, microseconds = divmod(region["emission_time_us"], 1_000_000)
        expected_arrival = seconds * rate + math.ceil(
            microseconds * rate / 1_000_000
            + distance / propagation["sound_speed_m_per_s"] * rate
        )
        assert expected_arrival == region["event_relative_arrival_frame"]
        assert region["event_relative_end_frame"] > expected_arrival
    assert sum(region["gain"] for region in regions) <= report["mapping"]["max_total_pressure_gain"]
    assert capture["first_arrival_device_frame"] == capture["event_start_device_frame"] + min(
        region["event_relative_arrival_frame"] for region in regions
    )
    assert capture["event_end_device_frame"] == capture["event_start_device_frame"] + max(
        region["event_relative_end_frame"] for region in regions
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    report = json.loads((args.directory / "report.json").read_text())
    assert report["model"] == "lithium-thunder-graph-r05"
    assert report["sample_rate_hz"] == 48_000
    assert report["channels"] == 2 and report["pcm_bits"] == 24
    assert report["recorded_audio_used"] is False
    assert report["graph"]["channel_positions_field_grown"] is True
    assert report["graph"]["field_converged"] is True
    assert report["graph"]["field_residual_v"] <= 0.05
    assert report["graph"]["field_report_nodes"] == report["graph"]["nodes"]
    with (args.directory / "channel.csv").open(newline="") as stream:
        graph = list(csv.DictReader(stream))
    assert len(graph) == report["graph"]["nodes"]
    children = [0] * len(graph)
    for index, node in enumerate(graph):
        assert int(node["node"]) == index
        if node["parent"]:
            parent = int(node["parent"])
            assert 0 <= parent < index
            children[parent] += 1
    branches = sum(count > 1 for count in children)
    assert branches > 0 and branches == report["graph"]["branch_points"]
    assert sum(children) == report["graph"]["edges"]
    delta_us = report["event_simulation_time_us"] - report["simulation_epoch_us"]
    assert report["simulation_epoch_us"] > 2**53
    assert report["device_epoch_frame"] > 2**53
    expected_offset = -(-(delta_us * 48_000) // 1_000_000)
    assert report["event_start_device_frame"] == report["device_epoch_frame"] + expected_offset
    validation = report["validation"]
    assert validation["zero_current_is_empty"] is True
    assert validation["visual_detail_mapping_identical"] is True
    assert validation["visual_detail_segment_counts"][1] == 32 * validation["visual_detail_segment_counts"][0]
    assert math.isclose(validation["half_to_full_heating_ratio"], 0.25, rel_tol=1e-12)
    results = []
    pcm = {}
    definitions = {}
    for capture in report["captures"]:
        validate_regions(report, capture, report["graph"]["edges"])
        csv_name = "sources.csv" if capture["file"] == "strike.wav" else capture["file"].replace(".wav", "_sources.csv")
        with (args.directory / csv_name).open(newline="") as stream:
            rows = list(csv.DictReader(stream))
        assert len(rows) == capture["source_count"]
        for row, region in zip(rows, capture["regions"]):
            assert int(row["pulse_id"]) == region["pulse_id"]
            assert int(row["edge_count"]) == region["edge_count"]
            assert row["kind"] == region["source_kind"]
            assert int(row["seed"]) == region["source_seed"]
            assert int(row["event_relative_arrival_frame"]) == region["event_relative_arrival_frame"]
            assert int(row["event_relative_end_frame"]) == region["event_relative_end_frame"]
            assert int(row["device_arrival_frame"]) == capture["event_start_device_frame"] + region["event_relative_arrival_frame"]
            assert int(row["device_end_frame"]) == capture["event_start_device_frame"] + region["event_relative_end_frame"]
        path = args.directory / capture["file"]
        codes, samples = read_pcm24(path)
        assert len(samples) == capture["frames"]
        assert capture["rendered_frames_including_travel_silence"] <= 30 * 48_000
        assert len(samples) == capture["rendered_frames_including_travel_silence"] - capture["removed_leading_frames"]
        assert capture["callback_partitions_byte_identical"] is True
        assert capture["completed_retained_events_before_reclaim"] == 1
        assert capture["retained_events_after_reclaim"] == 0
        assert capture["timeline_bytes_after_reclaim"] == capture["timeline_empty_bytes"]
        assert capture["timeline_retained_bytes_before_reclaim"] > capture["timeline_empty_bytes"]
        assert np.all(np.isfinite(samples))
        clipped = int(np.count_nonzero((codes == 8_388_607) | (codes == -8_388_608)))
        assert clipped == 0
        peak = float(np.abs(samples).max())
        assert peak > 0
        assert abs(peak - capture["raw_peak"] * report["shared_export_gain"]) <= 2 / 8_388_608
        active = np.flatnonzero(np.any(codes != 0, axis=1))
        assert active.size > 0
        assert active[0] >= capture["audition_earliest_arrival_frame"] == 21_600
        assert active[-1] < capture["audition_event_end_frame"] <= len(samples)
        trailing = len(samples) - 1 - int(active[-1])
        assert trailing >= 12_000
        pcm[path.name] = samples
        definitions[path.name] = capture
        results.append({
            "file": path.name,
            "frames": len(samples),
            "duration_s": len(samples) / 48_000,
            "peak": peak,
            "first_nonzero_frame": int(active[0]),
            "last_nonzero_frame": int(active[-1]),
            "trailing_silent_frames": trailing,
            "clipped_codes": clipped,
            "complete_event_support": True,
            "integer_arrival_check_passed": True,
            "callback_partition_check_passed": True,
            "completed_owner_reclaimed_outside_render": True,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        })
    assert pcm["half_current.wav"].shape == pcm["strike.wav"].shape
    difference = pcm["half_current.wav"] - 0.5 * pcm["strike.wav"]
    maximum_error = float(np.abs(difference).max())
    assert maximum_error <= 1.5 / 8_388_608
    assert definitions["half_current.wav"]["removed_leading_frames"] == definitions["strike.wav"]["removed_leading_frames"]
    assert definitions["distant.wav"]["first_arrival_device_frame"] > definitions["strike.wav"]["first_arrival_device_frame"]
    for near, far in zip(definitions["strike.wav"]["regions"], definitions["distant.wav"]["regions"]):
        for key in ("cell", "position_m", "emission_time_us", "source_kind", "source_seed", "gain"):
            assert near[key] == far[key]
        assert far["listener_distance_m"] > near["listener_distance_m"]
    svg = ET.parse(args.directory / "sources.svg").getroot()
    namespace = {"svg": "http://www.w3.org/2000/svg"}
    assert len(svg.findall(".//svg:path", namespace)) == report["graph"]["edges"]
    circles = svg.findall(".//svg:circle", namespace)
    assert len(circles) == definitions["strike.wav"]["source_count"]
    for circle, region in zip(circles, definitions["strike.wav"]["regions"]):
        x, y, z = region["position_m"]
        cx, cy = float(circle.attrib["cx"]), float(circle.attrib["cy"])
        radius = float(circle.attrib["r"])
        assert abs(cx - (600 + 0.88 * (x + 0.3 * z))) <= 0.00001
        assert abs(cy - (745 - 0.78 * (y - 300) + 0.12 * z)) <= 0.00001
        assert abs(radius - (4 + 13 * math.sqrt(region["gain"]))) <= 0.00051
        assert radius <= cx <= 1200 - radius and radius <= cy <= 900 - radius
        assert circle.attrib["fill"] == ("#ffc66b" if region["source_kind"] == "Clap" else "#70e0b0")
    result = {
        "model": report["model"],
        "numerical_checks_passed": True,
        "graph_nodes": len(graph),
        "branch_points": branches,
        "independent_integer_clock_offset_frames": expected_offset,
        "half_current_pcm_max_error_relative_to_half_full_capture": maximum_error,
        "half_current_pcm_max_error_in_pcm24_steps": maximum_error * 8_388_608,
        "shared_export_gain_preserves_current_and_distance_levels": True,
        "csv_propagation_intervals_match_report": True,
        "svg_physical_edge_and_source_marker_check_passed": True,
        "files": results,
        "audio_listening_assessment_performed": False,
        "new_capture_perceptual_acceptance": "pending user listening",
    }
    (args.directory / "capture_checks.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
