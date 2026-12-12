"""Validate the existing orbit sample with FFmpeg; never opens a window."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import subprocess

import numpy as np


def run(*args):
    return subprocess.run(args, check=True, capture_output=True).stdout


def validate(directory, executable):
    video = directory / "orbit.mp4"
    metadata = json.loads(run(
        "ffprobe", "-v", "error", "-count_frames", "-show_streams",
        "-show_format", "-show_packets", "-of", "json", str(video)))
    stream = metadata["streams"][0]
    for key, expected in {
        "codec_name": "h264", "width": 1280, "height": 720,
        "pix_fmt": "yuv420p", "r_frame_rate": "60/1",
        "avg_frame_rate": "60/1", "nb_frames": "600",
        "nb_read_frames": "600", "color_range": "tv",
        "color_space": "smpte170m", "color_primaries": "bt709",
        "color_transfer": "iec61966-2-1",
    }.items():
        assert stream[key] == expected, (key, stream[key], expected)
    assert float(metadata["format"]["duration"]) == 10.0
    packets = metadata["packets"]
    assert len(packets) == 600
    for index, packet in enumerate(packets):
        assert packet["pts"] == packet["dts"] == index
        assert packet["duration"] == 1
    run("ffmpeg", "-v", "error", "-xerror", "-i", str(video), "-f", "null", "-")
    hashes = run("ffmpeg", "-v", "error", "-i", str(video),
                 "-f", "framemd5", "-").decode().splitlines()
    hashes = [line.rsplit(",", 1)[-1].strip() for line in hashes
              if line and not line.startswith("#")]
    assert len(hashes) == len(set(hashes)) == 600
    indices = [0, 150, 300, 450, 599]
    select = "+".join(f"eq(n,{index})" for index in indices)
    pixels = run("ffmpeg", "-v", "error", "-i", str(video), "-vf", f"select='{select}'",
                 "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-")
    images = np.frombuffer(pixels, np.uint8).reshape(len(indices), 720, 1280, 3)
    measurements = []
    for index, image in zip(indices, images):
        red = (image[:, :, 0] > 160) & (image[:, :, 1] < 110) & (image[:, :, 2] < 110)
        ys, xs = np.where(red)
        assert len(xs) > 40, (index, "missing red marker")
        actual = np.array([xs.mean(), ys.mean()])
        expected = np.array([640 + 72 * math.cos(index / 60), 360 - 72 * math.sin(index / 60)])
        assert np.linalg.norm(actual - expected) < 2, (index, actual, expected)
        cx, cy = actual.round().astype(int)
        center = image[cy-1:cy+2, cx-1:cx+2].mean(axis=(0, 1))
        assert np.max(np.abs(center - [210, 60, 50])) < 15, (index, center)
        assert image[:20, :20].min() >= 250
        measurements.append({"frame": index, "center_xy": actual.tolist(), "rgb": center.tolist()})
    digest = hashlib.sha256(video.read_bytes()).hexdigest()
    retry = subprocess.run([str(executable)], cwd=directory, capture_output=True)
    assert retry.returncode != 0, "existing file must be rejected"
    assert hashlib.sha256(video.read_bytes()).hexdigest() == digest
    result = {"status": "PASS", "frames": 600, "duration_seconds": 10,
              "distinct_decoded_frames": len(set(hashes)), "bytes": video.stat().st_size,
              "measurements": measurements, "existing_file_preserved": True}
    (directory / "validation.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    (directory / "probe.json").write_text(json.dumps(metadata, indent=2), encoding="utf-8")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--executable", type=Path, default=Path("output/build/video-nasm/release/examples/video.exe"))
    args = parser.parse_args()
    validate(args.directory.resolve(), args.executable.resolve())
