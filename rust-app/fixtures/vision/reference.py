"""Regenerate the synthetic PNGs and measure the original Python detector."""

import argparse
import json
import statistics
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from time import perf_counter
from unittest.mock import patch

import cv2
import numpy as np

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FACTORY = ROOT / "assets" / "templates" / "accept_btn.png"
sys.path.insert(0, str(ROOT / "src"))


def build_frame(case):
    width, height = case["frame_size"]
    if case.get("blank"):
        return np.full((height, width, 3), 32, dtype=np.uint8)
    y, x = np.ogrid[:height, :width]
    base = (19 + (x // 48 + y // 32) % 13 + 3 * (x // 190 % 2)).astype(np.uint8)
    frame = np.stack([base + 6, base + 2, base], axis=2)
    if "scale" in case:
        template = cv2.imread(str(FACTORY))
        h, w = template.shape[:2]
        scale = case["scale"]
        w, h = int(w * scale), int(h * scale)
        x, y = case["origin"]
        frame[y:y + h, x:x + w] = cv2.resize(template, (w, h), interpolation=cv2.INTER_AREA)
    if "cyan" in case:
        x, y, w, h = case["cyan"]
        cyan = (211, 211, 0)
        patch_pixels = frame[y:y + h, x:x + w]
        shape = case.get("shape")
        if shape in ("elbow", "open", "detached"):
            patch_pixels[0] = cyan
            patch_pixels[:, 0] = cyan
            if shape != "elbow":
                patch_pixels[:, -1] = cyan
            if shape == "detached":
                frame[y + h + 28, x + 8:x + w - 8] = (120, 90, 0)
        elif case.get("filled"):
            patch_pixels[:] = cyan
        else:
            patch_pixels[:3] = patch_pixels[-3:] = cyan
            patch_pixels[:, :3] = patch_pixels[:, -3:] = cyan
    return frame


def python_score(frame, templates):
    if not templates:
        return "-"
    gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
    scores = [
        cv2.minMaxLoc(cv2.matchTemplate(gray, tpl, cv2.TM_CCOEFF_NORMED))[1]
        for _, tpl in templates
        if tpl.shape[0] <= gray.shape[0] and tpl.shape[1] <= gray.shape[1]
    ]
    return f"{max(scores):.6f}" if scores else "-"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--regenerate", action="store_true")
    args = parser.parse_args()
    cases = json.loads((HERE / "cases.json").read_text(encoding="utf-8"))
    cv2.setNumThreads(1)
    cv2.ocl.setUseOpenCL(False)
    with TemporaryDirectory() as profile:
        # Importing bot normally probes and migrates the live profile.
        with patch("paths.user_data_dir", return_value=profile), patch("paths.migrate_user_file"):
            from bot import LoLAutoAccept

            bot = LoLAutoAccept(log_callback=lambda *_: None)
            for case in cases:
                path = HERE / f"{case.get('frame', case['name'])}.png"
                if args.regenerate and "frame" not in case and not cv2.imwrite(str(path), build_frame(case)):
                    raise OSError(f"Could not write {path}")
                frame = cv2.imread(str(path))
                template_path = {
                    "factory": FACTORY,
                    "missing": HERE / "missing.png",
                    "corrupt": HERE / "corrupt.png",
                }[case["template"]]
                with patch("bot._resolve_template_path", return_value=str(template_path)):
                    templates = bot._load_template()
                samples = []
                for _ in range(6):
                    start = perf_counter()
                    found, center = (
                        bot._match_template(frame, templates)
                        if templates is not None else bot._detect_by_color(frame)
                    )
                    samples.append((perf_counter() - start) * 1000)
                print(f"{case['name']}: {center if found else '-'}; "
                      f"score={python_score(frame, templates)}; "
                      f"median={statistics.median(samples[1:]):.2f} ms")


if __name__ == "__main__":
    main()
