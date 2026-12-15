#!/usr/bin/env python3
"""Check the sequential viewer's exported clock, PCM and image evidence.

Uses only Python's standard library. It does not call Rust or reproduce the
sound/lighting implementation. The raw RGBA stream remains an explicit input
so frame addresses and hashes are checked against actual exported pixels.
"""

import argparse
import array
import csv
import hashlib
import json
import math
import struct
from pathlib import Path
import wave


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def pcm24(path):
    with wave.open(str(path), "rb") as wav:
        require(wav.getnchannels() == 2, "capture must be stereo")
        require(wav.getsampwidth() == 3, "capture must be PCM24")
        require(wav.getframerate() == 48_000, "capture must use the declared rate")
        frames = wav.getnframes()
        raw = wav.readframes(frames)
    samples = array.array("i")
    for offset in range(0, len(raw), 3):
        value = raw[offset] | (raw[offset + 1] << 8) | (raw[offset + 2] << 16)
        samples.append(value - (1 << 24) if value & (1 << 23) else value)
    return frames, samples


def check(directory):
    report = json.loads((directory / "report.json").read_text())
    with (directory / "timeline.csv").open(newline="") as stream:
        rows = list(csv.DictReader(stream))
    width, height = report["size"]
    rate, fps = report["sample_rate_hz"], report["fps"]
    require((width, height, rate, fps) == (320, 240, 48_000, 60), "unexpected fixture format")
    require(report["shared_runtime_owner"] and report["real_kira_mixer"], "wrong runtime path")
    require(not report["hardware_audio_device"] and not report["measured_DAC_latency"], "capture cannot claim physical audio timing")
    require(report["source_revision"] == "thunder-synth-55f6059-bounded-v1-pcm16", "source identity changed")
    require(report["video_frames"] == len(rows) == 840, "incomplete sequential video")
    block = rate // fps
    event = report["event"]
    model = report["model"]
    require(model in ("lithium-storm-viewer-r07", "lithium-storm-viewer-r08"), "unknown capture contract")
    r08 = model.endswith("r08")
    require(event["mode"] in (("grounded", "intracloud") if r08 else ("r07",)), "capture mode does not match its model")
    grounded = event["mode"] == "grounded"
    wav_name = "Lithium_Storm_Viewer_R08.wav" if r08 else "Lithium_Storm_Viewer_R07.wav"
    starts = {start["id"]: start for start in event["starts"]}
    require(list(starts) == [1, 2], "expected two ordered event identities")
    require([start["serial"] for start in starts.values()] == [0, 1], "persistent schedule serials are not distinct")
    require(len({start["lineage"] for start in starts.values()}) == 1, "storm lineage changed")
    require([start["intent_time_us"] for start in starts.values()] == [0, 7_000_000], "weather intent timing changed")
    require(event["runtime_used_decoded_record"] and event["schedule_restored_before_replay"], "saved event/schedule path was bypassed")
    accepted = (directory / event["record_file"]).read_bytes()
    require(len(accepted) == event["accepted_record_bytes"] and accepted[:10] == b"LSTORM\0\0\1\0", "invalid accepted record header")
    require(struct.unpack_from("<QQ", accepted, 12) == (starts[1]["lineage"], 0), "accepted template identity changed")
    nodes, pulses = struct.unpack_from("<II", accepted, 92)
    require(nodes == event["physical_edges"] + 1 and pulses == 2, "stored topology/pulse count differs")
    require(len(accepted) == 100 + 44 * nodes + 88 * pulses, "accepted record length differs")
    with (directory / "channel.csv").open(newline="") as stream:
        stored_graph = list(csv.DictReader(stream))
    require(len(stored_graph) == nodes, "record and channel export differ")
    for index, node in enumerate(stored_graph):
        serial, parent, x, y, z, birth = struct.unpack_from("<IIdddQ", accepted, 100 + 44 * index)
        expected_parent = int(node["parent"]) if node["parent"] else 0xFFFFFFFF
        require(serial == int(node["node"]) == index and parent == expected_parent, "stored graph topology changed")
        require([x, y, z] == [float(node[a]) for a in ("x_m", "y_m", "z_m")] and birth == int(node["birth_us"]), "stored graph geometry/time changed")
    snapshot = (directory / "schedule-resume.storm-schedule").read_bytes()
    require(len(snapshot) == 80 and snapshot[:10] == b"LSCHED\0\0\1\0", "invalid schedule snapshot")
    require(struct.unpack_from("<QQ", snapshot, 56) == (1, 7_000_000), "saved continuation differs")
    require(starts[2]["device_frame"] - starts[1]["device_frame"] == 7 * rate, "replay must receive its own future origin")
    for start in starts.values():
        expected = (start["simulation_us"] * rate + 999_999) // 1_000_000
        require(start["device_frame"] == expected, "visual/audio start rounding differs")
        require(start["sample_rate_hz"] == rate, "strike rate differs from PCM")
    require(event["skipped_device_frames"] == 0, "deterministic capture skipped an exposure")
    require(event["exposure_bin_us"] == 100 and event["exposure_bank_bytes"] <= 8 << 20, "exposure admission differs")
    first_onset, last_onset = event["pulse_onsets_us"]
    flash_frames = []
    for index, row in enumerate(rows):
        start = starts[int(row["strike_id"])]
        begin, end = int(row["audio_begin"]), int(row["audio_end"])
        require(int(row["frame"]) == index and begin == index * block and end == (index + 1) * block, "audio cursor is discontinuous")
        require(int(row["exposure_end_frame"]) == end, "image sampled a different audio cursor")
        require(int(row["start_device_frame"]) == start["device_frame"], "image lost its common event origin")
        energy = float(row["energy_sum"])
        require(math.isfinite(energy) and energy >= 0, "invalid exposure")
        if row["exposure_kind"] not in ("prestart", "reused"):
            a, b = int(row["exposure_start_us"]), int(row["exposure_end_us"])
            expected_a = max(0, begin - start["device_frame"]) * 1_000_000 // rate
            expected_b = max(0, end - start["device_frame"]) * 1_000_000 // rate
            require((a, b) == (expected_a, expected_b), f"frame {index} has an independent visual clock")
        if energy > 1e-10:
            flash_frames.append(index)
            require(int(row["exposure_end_us"]) > first_onset and int(row["exposure_start_us"]) < last_onset + 20_000, "light outside finite pulse support")
        if row["missing"] == "true":
            require(int(row["target_muted_paths"]) > 0 and int(row["target_known_paths"]) == 0, "unknown geometry became an acoustic air path")
    primary_frames = [(starts[1]["device_frame"] * 1_000_000 // rate + onset) * fps // 1_000_000 for onset in event["pulse_onsets_us"]]
    expected_flashes = primary_frames + [frame + 420 for frame in primary_frames]
    require(set(expected_flashes).issubset(flash_frames), "primary or restrike exposure was dropped")
    if not r08:
        require(expected_flashes == [36, 39, 456, 459], "R07 onset fixture changed")
    require(all(float(rows[i]["energy_sum"]) == 0 for i in ([0, 59, 300, 500, 839] if r08 else [0, 35, 59, 300, 455, 500, 839])), "quiet intervals retain stale light")
    require(all(rows[i]["rgba_fnv1a64"] == rows[300]["rgba_fnv1a64"] for i in range(301, 450)), "unchanged camera/scene did not restore the same image")

    frame_bytes = width * height * 4
    raw_path = directory / "frames.rgba"
    require(raw_path.stat().st_size == len(rows) * frame_bytes, "raw frame stream length differs")
    # Check each exported frame independently with a C-backed digest; the capture's
    # own FNV values provide additional stable addressing in the timeline.
    frame_digests = []
    with raw_path.open("rb") as stream:
        for index in range(len(rows)):
            raw = stream.read(frame_bytes)
            frame_digests.append(hashlib.sha256(raw).hexdigest())
            if index in [0, 36, 39, 100, 150, 180, 210, 300, 456, 459, 839] + expected_flashes:
                fnv = 0xCBF29CE484222325
                for value in raw:
                    fnv = ((fnv ^ value) * 0x100000001B3) & ((1 << 64) - 1)
                require(f"{fnv:016x}" == rows[index]["rgba_fnv1a64"], "captured frame checksum differs")
    require(frame_digests[0] == frame_digests[300] == frame_digests[839], "exact baseline recovery failed")
    require(all(frame_digests[f] == frame_digests[f+420] for f in primary_frames), "same physical event replays a different image")

    frames, samples = pcm24(directory / wav_name)
    require(frames == report["audio_frames"] == len(rows) * block, "PCM and video durations differ")
    peak = max(abs(value) for value in samples)
    require(0.81999 < peak / 8_388_607 < 0.82001, "PCM shared export scale differs")
    require(peak < 8_388_607, "PCM clips")
    onset = next(index // 2 for index, value in enumerate(samples) if value)
    earliest_flash = starts[1]["device_frame"] + first_onset * rate // 1_000_000
    require(onset >= report["first_raw_nonzero_frame"] >= earliest_flash, "thunder precedes the physical current pulse")
    first_start, second_start = (starts[i]["device_frame"] for i in [1, 2])
    length = rate // 2
    require(any(samples[first_start * 2:(first_start + length) * 2]), "replay comparison contains only silence")
    require(samples[first_start * 2:(first_start + length) * 2] == samples[second_start * 2:(second_start + length) * 2], "replay with the same camera does not reproduce PCM")
    require(not any(samples[int(3.2 * rate) * 2:int(3.4 * rate) * 2]), "unavailable-path ramp did not settle to silence")
    require(not any(samples[-rate // 5 * 2:]), "PCM tail is truncated")
    audio = report["audio"]
    require(audio["starts"] == audio["completions"] == 2, "events did not complete")
    require(audio["last_completion"] == "Finished", "last event did not finish naturally")
    require(audio["reserved_events"] == 0 and audio["voice_bytes"] == audio["voice_baseline_bytes"], "event owners were not reclaimed")
    require(audio["manual_frames"] == frames and audio["unavailable_queries"] > 0, "manual or unknown-path exercise incomplete")
    require(report["work"]["checked_cpu_gpu_ray_point_pairs"] == 6 * width * height, "CPU geometry comparison incomplete")
    require(report["work"]["rejections"] == 0, "scripted camera was rejected")
    points = {point["frame"]: point for point in report["checkpoints"]}
    require(all(point["composite_equals_presented"] for point in points.values()), "presenter lost emission")
    require(points[180]["pending_pixels"] == width * height, "unavailable pixels were hidden")
    require(all(points[index]["changed_pixels"] > 0 for index in expected_flashes), "flash did not alter a presented image")
    require(audio["worker_requested"] >= audio["worker_completed"] > 0, "acoustic worker was bypassed")
    require(audio["worker_submitted"] == audio["worker_completed"], "acoustic work remains outstanding")
    require(audio["worker_payload_bytes"] > 0, "worker storage accounting missing")
    if r08:
        require(event["physical_validation"]["final_converged"], "physical event was not converged")
        provenance = struct.unpack_from("<QQQQ", accepted, 36)
        require(provenance == (8, 0x7474747474747474, event["physical_validation"]["snapshot_revision"], 1 if grounded else 2), "accepted record lost the physical scene provenance")
        require(report["transport"]["voxel_occluded_surface_flash"], "shadowed transport was not enabled")
    if grounded:
        attachment = event["attachment"]
        require(attachment["final_converged"], "return pulse used an unconverged field")
        require(attachment["graph_node"] == attachment["return_pulse_root"], "return pulse is not rooted at contact")
        require(attachment["entry_faces"][1] == 1, "fixture did not reach the floor's upper face")
        require(attachment["position_m"][1] == 0.12 and attachment["voxel_cm"][1] == 11, "floor contact lost exact geometry")
        require(attachment["field_cell"][1] == 0, "attachment field target is not the grounded boundary")
        with (directory / "channel.csv").open(newline="") as stream:
            graph = list(csv.DictReader(stream))
        contact = graph[attachment["graph_node"]]
        require([float(contact[a]) for a in ("x_m", "y_m", "z_m")] == attachment["position_m"], "graph endpoint differs from voxel receipt")
        require(report["transport"]["voxel_occluded_surface_flash"], "shadowed transport was not enabled")
        require(report["transport"]["emitters"] <= 32 and report["transport"]["retained_gpu_bytes"] <= 64 << 20, "transport admission exceeded")
    return {
        "passed": True, "model": model, "voxel_attachment_verified": grounded, "accepted_record_verified": True, "schedule_resume_verified": True, "sequential_frames": len(rows), "pcm_frames": frames,
        "first_pcm_nonzero_frame": onset, "flash_frames": flash_frames,
        "replay_pcm_prefix_identical_frames": length,
        "geometry_pairs": report["work"]["checked_cpu_gpu_ray_point_pairs"],
        "unknown_interval_silent": True, "retired_events": audio["completions"],
        "raw_rgba_sha256": digest(raw_path), "wav_sha256": digest(directory / wav_name),
        "timeline_sha256": digest(directory / "timeline.csv"), "graph_sha256": digest(directory / "channel.csv"), "accepted_record_sha256": digest(directory / event["record_file"]),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    arguments = parser.parse_args()
    result = check(arguments.directory)
    text = json.dumps(result, indent=2) + "\n"
    (arguments.directory / "verification.json").write_text(text)
    print(text, end="")
