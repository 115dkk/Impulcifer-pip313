#!/usr/bin/env python3
"""3.x demo BRIR integrity: a PR must produce the same bytes as its base.

``brir-3x.yml`` builds the release CLI twice on one runner, from the PR's
base commit and from the PR, and runs this script with both binaries. Every
scenario processes a fresh copy of ``data/demo`` with
``data/sweep-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav``, each binary with the
files of its own revision (``--base-root``), and hashes every WAV and SOFA file in the
directory afterwards (SHA-256 of the file bytes; the CLI overwrites tracked
files such as ``room-responses.wav``). A scenario passes when

* the PR's WAVs hash the same as the base's (the 3.x-to-3.x baseline), and
* the PR's WAVs hash the same again with ``RAYON_NUM_THREADS=1`` (the output
  must not depend on scheduling).

Both runs happen on the same machine because the bytes depend on the platform
math library; there is no stored hash. A PR whose output is meant to change
carries the ``brir-change`` label, which the workflow passes as
``--allow-change``: a baseline difference is then reported as a warning. The
thread check is never waived.

A base run that fails is a failure too, label or not, unless the base CLI
predates the scenario: every scenario names the first 3.x version whose CLI
runs it, and only a base older than that (``--version``, SemVer order
including pre-releases) has no baseline. A PR that adds a scenario, or gives
one an option the base lacks, sets that version to the one shipping the
option.

Local use, after building both binaries::

    python .github/scripts/brir_3x_integrity.py --base /tmp/impulcifer-base \\
        --head target/release/impulcifer
"""
from __future__ import annotations

import argparse
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parents[2]
DEMO = Path("data") / "demo"
TEST_SIGNAL = Path("data") / "sweep-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav"
VOLUME = 95
SOURCE_DATE_EPOCH = "1763078400"

# (name, CLI arguments, first 3.x version whose CLI runs it). The demo has
# speaker-ear room recordings, so every scenario without --no_room_correction
# runs a room correction mode.
SCENARIOS: tuple[tuple[str, tuple[str, ...], str], ...] = (
    ("default", (), "3.0.0"),
    ("head_extend", ("--head_mode=extend",), "3.25.0"),
    (
        "room_measurement_file_rew",
        (f"--room_measurement_file={PROJECT_ROOT / 'crates/impulcifer-io/tests/fixtures/rew_two_irs_and_fr.mdat'}",),
        "3.8.0",
    ),
    (
        "room_lfe_from_room_measurement",
        (
            f"--room_measurement_file={PROJECT_ROOT / 'crates/impulcifer-io/tests/fixtures/rew_two_irs_and_fr.mdat'}",
            "--room_measurement_map=FL=1,FR=2,FC=1,LFE=2",
            "--layout_files=9.1.4",
        ),
        "3.19.0",
    ),
    (
        # ADR 0018: 9.1.4 has one LFE channel and sums the two subwoofers; 22.2 keeps them apart.
        "room_lfe_two_subwoofers_summed",
        (
            f"--room_measurement_file={PROJECT_ROOT / 'crates/impulcifer-io/tests/fixtures/rew_two_irs_and_fr.mdat'}",
            "--room_measurement_map=FL=1,FR=2,FC=1,LFE=2,LFE2=1",
            "--layout_files=9.1.4,22.2",
        ),
        "3.20.0",
    ),
    (
        "room_lfe_corrects_measured_lfe",
        (
            f"--brir_recording_file={PROJECT_ROOT / DEMO / 'FL,FR.wav'}",
            "--brir_recording_speakers=FL,LFE",
            f"--room_measurement_file={PROJECT_ROOT / 'crates/impulcifer-io/tests/fixtures/rew_two_irs_and_fr.mdat'}",
            "--room_measurement_map=FL=1,LFE=2",
            "--layout_files=9.1.4",
        ),
        "3.19.0",
    ),
    (
        "brir_measurement_file_rew",
        (f"--brir_measurement_file={PROJECT_ROOT / 'crates/impulcifer-io/tests/fixtures/rew_two_irs_and_fr.mdat'}",),
        "3.9.0",
    ),
    (
        "headphone_measurement_file_rew",
        (
            f"--headphone_measurement_file={PROJECT_ROOT / 'crates/impulcifer-io/tests/fixtures/rew_two_irs_and_fr.mdat'}",
            "--headphone_measurement_map=left=1,right=2",
        ),
        "3.9.0",
    ),
    ("room_modes", ("--room_range=modes",), "3.2.0"),
    ("room_extreme", ("--room_range=extreme",), "3.2.0"),
    ("room_legacy", ("--room_range=legacy",), "3.2.0"),
    ("room_tuning", ("--room_mode=tuning",), "3.2.0"),
    ("room_tuning_auto_delay", ("--room_mode=tuning", "--room_tuning_delay=auto"), "3.2.0"),
    (
        "room_tuning_schroeder",
        ("--room_mode=tuning", "--room_tuning_phase_limit=schroeder"),
        "3.2.0",
    ),
    (
        "room_tuning_magnitude_only",
        ("--room_mode=tuning", "--room_tuning_phase_limit=off", "--room_tuning_level_match=false"),
        "3.2.0",
    ),
    ("room_tuning2", ("--room_mode=tuning2",), "3.5.0"),
    (
        "room_tuning2_dip_limit",
        ("--room_mode=tuning2", "--room_tuning2_dip_limit=true"),
        "3.13.0",
    ),
    (
        "room_tuning2_low_protect",
        ("--room_mode=tuning2", "--room_tuning2_low_protect=true"),
        "3.13.0",
    ),
    (
        "room_tuning2_bands",
        ("--room_mode=tuning2", "--room_tuning2_bands=1000-3000"),
        "3.13.0",
    ),
    (
        "room_tuning2_lf_align",
        ("--room_mode=tuning2", "--room_tuning2_mode=linear", "--room_tuning2_lf_align=true"),
        "3.14.0",
    ),
    (
        "room_tuning2_mode_decay",
        ("--room_mode=tuning2", "--room_tuning2_mode_decay=true"),
        "3.14.0",
    ),
    (
        "room_tuning2_hf_phase",
        ("--room_mode=tuning2", "--room_tuning2_hf_phase=true"),
        "3.14.0",
    ),
    (
        "room_tuning2_volume",
        ("--room_mode=tuning2", f"--room_volume={VOLUME}"),
        "3.5.0",
    ),
    (
        "room_tuning2_high_lenient",
        (
            "--room_mode=tuning2",
            f"--room_volume={VOLUME}",
            "--room_tuning2_high_basis=lenient",
            "--room_tuning2_high_transition=2",
        ),
        "3.15.0",
    ),
    (
        "room_tuning2_input_hp",
        ("--room_mode=tuning2", "--room_tuning2_input_hp=25"),
        "3.15.0",
    ),
    (
        "room_tuning2_input_hp_mimo",
        (
            "--room_mode=tuning2",
            "--room_tuning2_mimo=true",
            "--room_tuning2_fsiso=120",
            "--room_tuning2_input_hp=25",
        ),
        "3.15.0",
    ),
    ("room_tuning2_zero", ("--room_mode=tuning2", "--room_tuning2_mode=zero"), "3.5.0"),
    ("room_tuning2_linear", ("--room_mode=tuning2", "--room_tuning2_mode=linear"), "3.5.0"),
    (
        "room_tuning2_mimo",
        ("--room_mode=tuning2", "--room_tuning2_mimo=true", "--room_tuning2_fsiso=120"),
        "3.5.0",
    ),
    (
        "room_tuning2_mimo_early",
        (
            "--room_mode=tuning2",
            "--room_tuning2_mimo=true",
            "--room_tuning2_fsiso=120",
            "--room_tuning2_mimo_early=20",
        ),
        "3.16.0",
    ),
    (
        "room_tuning2_mimo_ear_guard",
        (
            "--room_mode=tuning2",
            "--room_tuning2_mimo=true",
            "--room_tuning2_fsiso=120",
            "--room_tuning2_mimo_ear_guard=true",
        ),
        "3.16.0",
    ),
    ("no_room_correction", ("--no_room_correction",), "3.0.0"),
    ("virtual_bass", ("--vbass", "--vbass_freq=250"), "3.0.0"),
    ("virtual_bass_auto", ("--vbass",), "3.0.0"),
    ("virtual_bass_legacy", ("--vbass", "--vbass_mode=legacy"), "3.3.0"),
    ("virtual_bass_tuning", ("--vbass", "--room_mode=tuning"), "3.2.0"),
    ("virtual_bass_tuning2", ("--vbass", "--room_mode=tuning2"), "3.5.0"),
    ("virtual_bass_harman", ("--vbass", "--vbass_target=harman"), "3.24.0"),
    ("virtual_bass_harman_no_room", ("--vbass", "--vbass_target=harman", "--no_room_correction"), "3.24.0"),
    ("dsp_shaping", ("--decay=100", "--channel_balance=trend", "--bass_boost=4"), "3.0.0"),
    (
        "resample_and_extra_outputs",
        ("--fs=44100", "--output_truehd_layouts", "--jamesdsp", "--hangloose"),
        "3.0.0",
    ),
    ("headphone_average", ("--headphone_files=headphones.wav", "--headphone_files=headphones_n.wav"), "3.26.0"),
    ("no_headphone_compensation", ("--no_headphone_compensation",), "3.0.0"),
    # ADR 0007: the demo's seven speakers write every channel-order file with
    # the missing speakers silent.
    ("layout_files_listed", ("--layout_files=13.1,22.2,24.1.10,30.2",), "3.4.0"),
    # ADR 0009: the demo writes the three 9.1 family files with missing speakers silent.
    ("layout_files_atmos_9", ("--layout_files=9.1,9.1.4,9.1.6",), "3.7.0"),
    # ADR 0019: brir.sofa, and the split pair (BRIR without headphone compensation
    # plus headphone-eq.wav); the demo uses its headphones.wav.
    ("sofa_split", ("--sofa", "--sofa_split_headphone_eq"), "3.21.0"),
    # ADR 0013: the demo's seven speakers fill the missing ear-level channels of
    # these files from their neighbours (heights stay silent) and the LFE tracks
    # from FC, or from the bass of every speaker.
    (
        "output_fill_neighbor_lfe_center",
        ("--layout_files=9.1,9.1.4,13.1,22.2", "--missing_speakers=neighbor", "--lfe_mode=center"),
        "3.10.0",
    ),
    (
        "output_fill_lfe_all",
        ("--layout_files=9.1,22.2,30.2", "--missing_speakers=neighbor", "--lfe_mode=all"),
        "3.10.0",
    ),
    # ADR 0014: the interaural time differences of the demo's mirror pairs are
    # made symmetric with a fractional delay of one ear, or set to the
    # spherical head model with a given radius. Both change the output; the
    # default (off) is covered by every other scenario.
    ("itd_symmetric", ("--itd_mode=symmetric",), "3.12.0"),
    ("itd_model", ("--itd_mode=model", "--head_radius=8.75"), "3.12.0"),
    # ADR 0016: one recording file instead of the folder's speaker recordings.
    # Without a sweep it is read as the folder recording it is; with the sweep
    # given, the sweeps are located by correlation and divided out.
    (
        "brir_recording_file",
        (
            f"--brir_recording_file={PROJECT_ROOT / DEMO / 'FL,FR.wav'}",
            "--brir_recording_speakers=FL,FR",
        ),
        "3.18.0",
    ),
    (
        "brir_recording_file_sweep",
        (
            f"--brir_recording_file={PROJECT_ROOT / DEMO / 'FL,FR.wav'}",
            "--brir_recording_speakers=FL,FR",
            f"--brir_recording_sweep={PROJECT_ROOT / TEST_SIGNAL}",
        ),
        "3.18.0",
    ),
)


@dataclass
class Run:
    ok: bool
    seconds: float
    hashes: dict[str, str]
    log: str


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def combined(hashes: dict[str, str]) -> str:
    digest = hashlib.sha256()
    for name in sorted(hashes):
        digest.update(f"{name}\0{hashes[name]}\n".encode())
    return digest.hexdigest()


def run(binary: Path, root: Path, work: Path, args: tuple[str, ...], env: dict[str, str]) -> Run:
    shutil.copytree(root / DEMO, work)
    if "--headphone_files=headphones_n.wav" in args:
        shutil.copyfile(work / "headphones.wav", work / "headphones_n.wav")
    start = time.perf_counter()
    result = subprocess.run(
        [str(binary), f"--dir_path={work}", f"--test_signal={root / TEST_SIGNAL}", *args],
        # SOFA files carry a date (ADR 0019); a fixed SOURCE_DATE_EPOCH makes them reproducible.
        env={**os.environ, "SOURCE_DATE_EPOCH": SOURCE_DATE_EPOCH, **env},
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=900,
        check=False,
    )
    seconds = time.perf_counter() - start
    hashes = {
        str(p.relative_to(work)): sha256(p)
        for p in sorted([*work.rglob("*.wav"), *work.rglob("*.sofa")])
    }
    log = (result.stdout + result.stderr)[-4000:]
    # A scenario writes about 100 MB; keep only the hashes.
    shutil.rmtree(work)
    return Run(result.returncode == 0 and bool(hashes), seconds, hashes, log)


def version_key(text: str) -> tuple | None:
    """A SemVer sort key for the first X.Y.Z[-pre] in text: a pre-release sorts
    before its release, its dot-separated identifiers compare in order, and
    numeric identifiers compare as numbers and before alphanumeric ones."""
    match = re.search(r"(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?", text)
    if not match:
        return None
    pre = (1,) if match[4] is None else (0, *(
        (0, int(part), "") if part.isdigit() else (1, 0, part) for part in match[4].split(".")))
    return int(match[1]), int(match[2]), int(match[3]), pre


def cli_version(binary: Path) -> str:
    result = subprocess.run([str(binary), "--version"], capture_output=True, text=True,
                            encoding="utf-8", errors="replace", timeout=60, check=False)
    return result.stdout.strip() if result.returncode == 0 else ""


def differing(a: dict[str, str], b: dict[str, str]) -> list[str]:
    return sorted(name for name in a.keys() | b.keys() if a.get(name) != b.get(name))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--base", type=Path, required=True, help="CLI built from the base commit")
    parser.add_argument("--head", type=Path, required=True, help="CLI built from the PR")
    parser.add_argument("--base-root", type=Path, default=PROJECT_ROOT,
                        help="checkout of the base commit; its data/ feeds the base CLI")
    parser.add_argument("--allow-change", action="store_true",
                        help="report a baseline difference as a warning (PR label brir-change)")
    parser.add_argument("--scenario", action="append", default=[],
                        help="run only these scenarios (repeatable)")
    options = parser.parse_args()

    scenarios = [s for s in SCENARIOS if not options.scenario or s[0] in options.scenario]
    if not scenarios:
        parser.error(f"no scenario matches {options.scenario}")

    base_text = cli_version(options.base)
    base_version = version_key(base_text)
    print(f"base CLI: {base_text or 'version unknown'}")
    rows = []
    failures = []
    warnings = []
    with tempfile.TemporaryDirectory(prefix="brir-3x-") as tmp:
        root = Path(tmp)
        for name, args, since in scenarios:
            base = run(options.base, options.base_root, root / "base" / name, args, {})
            head = run(options.head, PROJECT_ROOT, root / "head" / name, args, {})
            single = run(options.head, PROJECT_ROOT, root / "single" / name, args,
                         {"RAYON_NUM_THREADS": "1"})
            if not head.ok or not single.ok:
                verdict = "PR run failed"
                failures.append(f"{name}: the PR CLI failed\n{head.log if not head.ok else single.log}")
            elif differing(head.hashes, single.hashes):
                verdict = "depends on threads"
                failures.append(
                    f"{name}: one-thread output differs in {', '.join(differing(head.hashes, single.hashes))}"
                )
            elif not base.ok and base_version is not None and base_version < version_key(since):
                verdict = "no baseline"
                warnings.append(f"{name}: the base CLI predates this scenario ({since})\n{base.log}")
            elif not base.ok:
                verdict = "BASE FAILED"
                failures.append(f"{name}: the base CLI failed on a scenario it supports since {since}"
                                f"\n{base.log}")
            elif differing(base.hashes, head.hashes):
                files = ", ".join(differing(base.hashes, head.hashes))
                if options.allow_change:
                    verdict = "changed (allowed)"
                    warnings.append(f"{name}: output changed in {files} (brir-change label)")
                else:
                    verdict = "CHANGED"
                    failures.append(f"{name}: output differs from the base in {files}")
            else:
                verdict = "identical"
            rows.append((name, len(head.hashes), combined(base.hashes)[:16] if base.ok else "-",
                         combined(head.hashes)[:16], verdict, base.seconds, head.seconds))
            print(f"{name}: {verdict} (base {base.seconds:.2f}s, PR {head.seconds:.2f}s)", flush=True)
            if verdict != "identical":
                for file in differing(base.hashes, head.hashes) + differing(head.hashes, single.hashes):
                    print(f"  {file}\n    base     {base.hashes.get(file, '-')}"
                          f"\n    PR       {head.hashes.get(file, '-')}"
                          f"\n    1 thread {single.hashes.get(file, '-')}")

    lines = [
        "## 3.x demo BRIR SHA-256 (base vs PR)",
        "",
        "| Scenario | WAVs | Base | PR | Result | Base s | PR s |",
        "|:--|--:|:--|:--|:--|--:|--:|",
        *(f"| {n} | {c} | `{b}` | `{h}` | {v} | {bs:.2f} | {hs:.2f} |" for n, c, b, h, v, bs, hs in rows),
    ]
    summary = "\n".join(lines) + "\n"
    print("\n" + summary)
    if path := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(path, "a", encoding="utf-8") as file:
            file.write(summary)
    for message in warnings:
        print(f"::warning::{message.splitlines()[0]}")
        print(message)
    for message in failures:
        print(f"::error::{message.splitlines()[0]}")
        print(message)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
