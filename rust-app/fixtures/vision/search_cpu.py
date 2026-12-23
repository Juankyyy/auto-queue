"""Measure Python's detector on synthetic frames without capture or input."""

import statistics
import time
from pathlib import Path

import cv2
import numpy as np

ROOT = Path(__file__).resolve().parents[3]
NEGATIVE = ROOT / "rust-app" / "fixtures" / "vision" / "negative.png"
FACTORY = ROOT / "assets" / "templates" / "accept_btn.png"
INTERVAL = 0.5
DURATION = 10.0


def main():
    cv2.setNumThreads(1)
    cv2.ocl.setUseOpenCL(False)
    negative = cv2.imread(str(NEGATIVE))
    frame = np.tile(negative, (2, 2, 1))[:720, :1280]
    template = cv2.cvtColor(cv2.imread(str(FACTORY)), cv2.COLOR_BGR2GRAY)
    templates = [
        cv2.resize(
            template,
            (max(8, int(template.shape[1] * scale)), max(8, int(template.shape[0] * scale))),
            interpolation=cv2.INTER_AREA,
        )
        for scale in (0.85, 1.0, 1.18)
    ]

    def detect():
        gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
        return max(
            cv2.minMaxLoc(cv2.matchTemplate(gray, item, cv2.TM_CCOEFF_NORMED))[1]
            for item in templates
        )

    assert detect() < 0.80
    cpu_samples = []
    for run in range(3):
        start = time.monotonic()
        cpu_start = time.process_time()
        count = 0
        while time.monotonic() - start < DURATION:
            assert detect() < 0.80
            count += 1
            time.sleep(INTERVAL)
        wall = time.monotonic() - start
        cpu = (time.process_time() - cpu_start) * 100 / wall
        cpu_samples.append(cpu)
        print(f"run {run + 1}: scans={count}; elapsed={wall:.3f}s; cpu={cpu:.3f}%")
    print(f"median CPU: {statistics.median(cpu_samples):.3f}% of one core")


if __name__ == "__main__":
    main()
