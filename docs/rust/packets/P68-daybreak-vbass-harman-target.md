# P68 (Daybreak): `vbass_target`, Harman bass for virtual bass v2

ADR 0021 (`docs/adr/0021-virtual-bass-harman-target.md`, read it first) adds a
3.x extension field `vbass_target` = `standard` (default) | `harman`. `standard`
is today's virtual bass and its output must stay **byte-identical**. `harman`
puts the Harman in-room loudspeaker bass shelf on the final response below
300 Hz and swaps out the room target's own bass shape so the two never stack.

Work in `/home/user/Impulcifer-pip313` only (branch `claude/elegant-euler-ovxbck`,
do not commit, do not switch branches). Two other workers edit this tree at the
same time, so stay inside your file list.

**You may edit:** `crates/**` except `crates/impulcifer-service/locales/*.json`,
plus `features.toml` and `.github/scripts/brir_3x_integrity.py`.
**Do not edit:** `apps/`, `docs/`, `i18n/`, any `locales/*.json`, `Cargo.toml`
versions, `CHANGELOG.md`, `README.md`, `CLAUDE.md`.

Rules of this repository that apply: every crate root has
`#![forbid(unsafe_code)]` (keep it; no unsafe). DSP sums run sequentially in the
existing order (speakers in order, left ear then right ear). Do not change
`apply_virtual_bass` (legacy) at all.

## 1. Types: the field

`crates/impulcifer-types/src/config.rs`

- Add `pub vbass_target: String` to `ProcessingConfig` (place it right after
  `vbass_mode`), default `"standard"`.
- Append `"vbass_target"` to `EXTENSION_FIELD_NAMES` (45 → 46). Do **not** add it
  to `FIELD_NAMES` (that list is compared with the 2.x dataclass).
- Update the two existing length asserts (`crates/impulcifer-types/tests/single_recording.rs`,
  `crates/impulcifer-types/tests/itd_config.rs`) to 46.
- `validate_room_options`, right after the `vbass_mode` check:
  - not `standard`/`harman` → `invalid("vbass_target", "must be standard or harman")`
  - `vbass_target == "harman" && vbass_mode == "legacy"` →
    `invalid("vbass_target", "harman requires vbass_mode auto or manual")`
- `oracle_defaults()` keeps `standard` (it already uses `..Self::default()`).

## 2. CLI

`crates/impulcifer-cli/src/options.rs`: add a `CliOption` right after
`--vbass_mode` in the same extension table: flag `--vbass_target`, dest
`vbass_target`, `CliType::Str`, choices `["standard", "harman"]`,
`CliDefault::Suppressed`, help:
`Virtual bass bass target. "standard" (default) keeps the synthesized bass at the level of the response above the crossover and, with room correction, follows the room target; "harman" follows the Harman in-room loudspeaker target below 300 Hz instead (not with --vbass_mode legacy).`
Look at how `--vbass_mode` reaches the kwargs and validation and do the same.

## 3. DSP

### 3.1 The shelf table

New module `crates/impulcifer-dsp/src/harman.rs` (declare `pub mod harman;` in
`crates/impulcifer-dsp/src/lib.rs`):

```rust
//! Harman in-room loudspeaker bass shelf (ADR 0021).

/// Upper end of the Harman bass shelf; above it the shelf is 0 dB.
pub const HARMAN_BASS_TOP: f64 = 300.0;

/// `data/harman-in-room-loudspeaker-target.csv` minus
/// `data/harman-in-room-loudspeaker-target-wo-bass.csv`, every CSV frequency
/// up to and including 300 Hz, (Hz, dB).
pub const HARMAN_BASS_SHELF: [(f64, f64); K] = [ /* generated */ ];

/// Shelf at `frequency`: log-frequency linear interpolation of the table,
/// clamped to the first value below 10 Hz and to the 300 Hz value above 300 Hz.
pub fn harman_bass_shelf_db(frequency: f64) -> f64;
```

Generate the table from the two CSVs (same frequency grid; both have two
decimals; write each difference with two decimals, e.g. `(10.0, 6.63)`). Do the
interpolation the same way as `interp_log_clamped` in `virtual_bass.rs` (you may
move that helper into a shared place or reimplement it; keep `virtual_bass.rs`
behaviour identical).

Unit test in `harman.rs`, named `harman_bass_shelf_matches_the_bundled_targets`:
read both CSVs at runtime from
`concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/…")`, assert the table holds
exactly the CSV frequencies ≤ 300 in order, each value within 1e-9 of
`full − wo_bass`, that `|full − wo_bass| ≤ 0.01 + 1e-9` for every CSV frequency
above 300, and that `harman_bass_shelf_db(300.0)` is within 1e-9 of 0.

### 3.2 Virtual bass v2

`crates/impulcifer-dsp/src/virtual_bass.rs`

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VirtualBassTarget { Standard, Harman }
impl VirtualBassTarget {
    pub fn parse(s: &str) -> Option<Self>;   // "standard" | "harman"
    pub fn as_str(self) -> &'static str;
}
```

- `VirtualBassPlan` gets `pub room_correction_target: Option<FrequencyResponse>`
  (initialised `None` in `resolve`). Doc comment: the prepared room target
  whenever room correction runs, in any range or mode; Harman replaces its bass
  shape. `room_target` keeps its current meaning (ADR 0006 item 5 only).
- `VirtualBassV2Options` gets
  `pub target: VirtualBassTarget` and
  `pub room_correction_target: Option<&'a FrequencyResponse>`.
- `VirtualBassReport` gets `pub harman: bool` (Harman filter applied) and
  `pub harman_replaced_room: bool` (see below).

In `apply_virtual_bass_v2`, after the final loop that writes `left.data` /
`right.data` (high-passed measurement + delayed synthetic) and only when
`options.target == Harman`:

1. `nf = 2 * n`. For every rfft bin `k` in `0..=nf/2`, `f_k = k * fs / nf`,
   `fc_k = f_k.min(HARMAN_BASS_TOP)`:
   - `s = harman_bass_shelf_db(f_k)`
   - `r = 0` without `room_correction_target`; with target `T`:
     `r = interp_log_clamped(T.frequency, T.raw, fc_k) − interp_log_clamped(T.frequency, T.raw, HARMAN_BASS_TOP)`
   - `x_db = s − r`, magnitude `10^(x_db/20)`.
2. `shape = room_tuning::minimum_phase(&magnitude, nf)` (as the room-target
   shaping above already does).
3. For every speaker that the function processed (the ones in `branches`, in
   speaker order), left ear then right ear: zero-pad the ear's data to `nf`,
   `rfft`, multiply bin-wise by `shape`, `irfft(…, nf)`, keep the first `n`
   samples. Speakers without both ears stay untouched, as today.
4. `harman = true`. `harman_replaced_room = true` when `room_correction_target`
   is given and `max |r|` over the CSV grid frequencies 20–300 Hz (evaluate `r`
   at `HARMAN_BASS_SHELF` frequencies in [20, 300]) is ≥ 0.5 dB.

With `Standard` nothing above runs and the bytes are exactly today's. Keep the
level band, the room-target shaping of the synthetic bass and the alignment
exactly as they are (they run before the Harman filter).

### 3.3 Pipeline

`crates/impulcifer-dsp/src/pipeline.rs`, `StageKey::VirtualBass`, non-legacy
branch: pass `target: VirtualBassTarget::parse(&config.vbass_target)` (map
`None` to `DspError::InvalidArgument("invalid vbass_target".into())`) and
`room_correction_target: plan.room_correction_target.as_ref()`. When the
pipeline resolves its own plan (no service plan) `room_correction_target` stays
`None`.

Also fix every other constructor of `VirtualBassV2Options`/`VirtualBassPlan`/
`VirtualBassReport` in the workspace (tests, benches, examples) so
`cargo build --workspace --all-targets` compiles.

## 4. Service

- `crates/impulcifer-service/src/brir/inputs.rs`, in the
  `if config.do_room_correction` block where `plan.room_target` is set today:
  set `plan.room_correction_target = Some(target.clone())` whenever there is a
  plan (every range and mode), and keep the existing `room_target` condition
  unchanged.
- `crates/impulcifer-service/src/brir/run.rs`, `on_virtual_bass`: after the
  existing `cli_vbass_room_target` log, if `report.harman` log
  `("info", "cli_vbass_harman", json!({}))`, and if `report.harman_replaced_room`
  log `("info", "cli_vbass_harman_room", json!({}))`.
- Request validation: `vbass_target` must reach `ProcessingConfig` and be
  validated like `vbass_mode` (check how `vbass_mode` gets an `INVALID_REQUEST`
  with `details.field`, and make sure `bootstrap`'s `brir_defaults` now
  contains `vbass_target: "standard"`; add the key wherever the extension
  defaults are listed or asserted).
- The catalog strings for `cli_vbass_harman` and `cli_vbass_harman_room` are
  being added by another worker in parallel. If a catalog-completeness test fails
  only because these two keys are missing, say so in your report; do not edit
  any locale file.

## 5. Tests (all must exist and pass)

DSP, in `crates/impulcifer-dsp/tests/virtual_bass_v2.rs` (reuse its helpers;
measure responses the way `response_at` does, or with
`magnitude_to_frequency_response` + 1/6-octave `smooth`):

- `vbass_v2_standard_target_leaves_the_output_unchanged`: the same input run
  with `VirtualBassTarget::Standard` and a `room_correction_target` given versus
  the same call without it: bit-identical data for every ear.
- `vbass_v2_harman_adds_the_shelf_without_a_room_target`: a flat measurement
  (impulse through an order-2 40 Hz high-pass, two speakers FL/FR), manual
  crossover 109 Hz. Harman output minus Standard output, smoothed 1/6 octave, at
  30, 60, 100, 150, 200 Hz equals `harman_bass_shelf_db(f)` within 0.5 dB, and
  is within 0.1 dB of 0 at 500, 1000, 4000 Hz. `report.harman == true`,
  `harman_replaced_room == false`.
- `vbass_v2_harman_replaces_the_room_target_bass`: with `room_target` and
  `room_correction_target` both the Harman full target (build a
  `FrequencyResponse` from the full CSV, prepared like the service does with
  `stages::room::prepare_room_target`), Harman versus Standard differ by less
  than 0.1 dB at 30–1000 Hz and `harman_replaced_room == true`; with the
  wo-bass CSV as both targets the difference at 30–200 Hz equals the shelf
  within 0.5 dB and `harman_replaced_room == false`.
- `harman_bass_shelf_matches_the_bundled_targets` (3.1).

Types/CLI/service:
- `crates/impulcifer-types/tests/vbass_target_config.rs`, test
  `vbass_target_defaults_and_validation`: default `standard`; field listed in
  `EXTENSION_FIELD_NAMES`, not in `FIELD_NAMES`; `harman` with `auto`/`manual`
  validates; `harman` with `legacy`, and `"flat"`, are rejected with field
  `vbass_target`; `from_kwargs` with `{"vbass_target":"harman"}` sets it.
- CLI test `cli_vbass_target_option_parses_and_validates` (put it next to
  `cli_room_v2_options_parse_and_validate`): `--vbass_target harman` reaches the
  config; omitting it leaves the kwargs without the key (suppressed default);
  an invalid choice exits 2.
- Service test `start_brir_with_harman_vbass_logs_the_target` (beside
  `room_v2_with_vbass_logs_handoff`, same style): a demo BRIR job with
  `vbass: true, vbass_target: "harman"` and room correction on logs
  `cli_vbass_harman` and `cli_vbass_harman_room` (the demo's room target is the
  Harman target); a request with `vbass_target: "flat"` returns
  `INVALID_REQUEST` with `details.field == "vbass_target"`. If a full demo job is
  too slow compared with the neighbouring tests, follow whatever the neighbour
  does.

## 6. Registration

`features.toml`:

```toml
[[feature]]
id = "config.vbass_target"
kind = "config"
status = "implemented"
tests = ["impulcifer-types::vbass_target_defaults_and_validation", "impulcifer-cli::cli_vbass_target_option_parses_and_validates"]

[[feature]]
id = "vbass.harman_target"
kind = "stage"
status = "implemented"
tests = ["impulcifer-dsp::vbass_v2_harman_adds_the_shelf_without_a_room_target", "impulcifer-dsp::vbass_v2_harman_replaces_the_room_target_bass", "impulcifer-dsp::vbass_v2_standard_target_leaves_the_output_unchanged", "impulcifer-dsp::harman_bass_shelf_matches_the_bundled_targets", "impulcifer-service::start_brir_with_harman_vbass_logs_the_target"]
```

Place them next to `config.vbass_mode` and `vbass.room_target`, matching the
file's format. `.github/scripts/brir_3x_integrity.py`, after
`virtual_bass_tuning2`:

```python
    ("virtual_bass_harman", ("--vbass", "--vbass_target=harman"), "3.24.0"),
    ("virtual_bass_harman_no_room", ("--vbass", "--vbass_target=harman", "--no_room_correction"), "3.24.0"),
```

If that script or a test counts the scenarios (CLAUDE.md says 48), update the
count where the script itself asserts it.

## 7. Verification (run in the foreground, in this order)

```bash
cd /home/user/Impulcifer-pip313
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- --no-deps -D warnings
cargo test -p impulcifer-policy
cargo test -p impulcifer-types
cargo test -p impulcifer-cli
cargo test -p impulcifer-dsp
cargo test -p impulcifer-service
cargo test -p impulcifer-python
```

Then the byte-identity check of the default on the demo, with the release CLI
built from this tree and from `HEAD` (use `git worktree add /tmp/p68-base HEAD`,
build there, remove it afterwards with `git worktree remove --force /tmp/p68-base`):
run `--dir_path=<copy of data/demo> --vbass` with both binaries into separate
copies of the demo folder and compare `sha256sum` of every `*.wav`. They must
be equal. Read `.github/scripts/brir_3x_integrity.py` for how it invokes the
CLI and copies the demo folder, and do the same.

Finally, with this tree's CLI, run the demo with `--vbass --vbass_target=harman
--no_room_correction` and with `--vbass --no_room_correction`, and report the
difference of the FL left-ear magnitude (from `responses.wav` or `hrir.wav`,
whichever exists; say which) at 20, 40, 60, 80, 100, 150, 200, 300, 500 Hz,
smoothed 1/6 octave, next to `harman_bass_shelf_db` at those frequencies. Do
the same for the default room correction (`--vbass --vbass_target=harman` vs
`--vbass`).

Do not end your turn before every command above has finished and you have
written the report.

## Report

1. Files changed, one line each.
2. The command list above with pass/fail; paste the failing output if any.
3. The default byte-identity result (hash lists).
4. The two difference tables.
5. Anything you could not do, and why.
