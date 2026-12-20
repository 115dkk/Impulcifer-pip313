# P72 (ASTRA): average several headphone recordings into one compensation (issue #339)

Repository worktree: `E:\Impulcifer-339` (branch `claude/headphone-average-339`, already checked out). Another worker is busy in `E:\Impulcifer`; never touch that tree. Build with `CARGO_TARGET_DIR=E:\Impulcifer-339\target` so the two trees do not run each other's binaries. Read `E:\Impulcifer-339\CLAUDE.md` first, especially the 3.x Rust workspace section (extension fields, features.toml gate, brir-3x integrity, ADR 0011 for REW/Dirac headphone files, no `unsafe`).

## Background

A headphone's high-frequency response changes every time it is put on. Inverting a single recording also corrects that wearing's accidental dips. The app already saves repeated headphone recordings as `headphones_n.wav`, `headphones_nn.wav` and so on, but processing reads one file. The user picks several files in the screen; processing averages them.

Decided behaviour (maintainer):

- A new list of headphone recording paths. Empty list: exactly today's behaviour (`headphone_compensation_file` or the folder's `headphones.wav`). One path: exactly today's single-file behaviour with that path (byte-identical output to passing it as `headphone_compensation_file`). Two or more: average.
- Paths are files, relative to the measurement folder or absolute (another folder is allowed). No folder scanning, no automatic discovery of `headphones_n.wav`.
- A path that does not exist, cannot be read, or whose sweep does not match the test signal fails the job and names the file (the user picked it explicitly; never skip silently). The existing `BrirError::HeadphoneTestSignal` already carries the path; reuse that style.
- The same file listed twice (compare after `std::path::absolute` and, if both exist, `std::fs::canonicalize`) is counted once and logged as a warning.
- Not combinable with `headphone_measurement_file` (REW/Dirac, ADR 0011) or with a non-empty `headphone_compensation_file`: request validation rejects those combinations with a clear message.

## What to build

### 1. Config and CLI

- `crates/impulcifer-types/src/config.rs`: field `headphone_files: Vec<String>`, default empty (also empty in `oracle_defaults()`), name `"headphone_files"` in `EXTENSION_FIELD_NAMES` only. Validation as above. Make sure `from_kwargs` and the JSON request path accept a JSON array of strings (look at how other list/dict fields such as `decay` are parsed).
- `crates/impulcifer-cli/src/options.rs` + `lib.rs`: a repeatable option `--headphone_files PATH` in `EXTENSION_OPTIONS` (add an append-style `CliType` if none exists; each occurrence appends one path, kwargs gets a JSON array). Help: "Headphone recording to average into the headphone compensation. Repeat for each file; with two or more files the compensation uses their average. Paths are relative to dir_path or absolute."
- Service request validation (`crates/impulcifer-service/src/brir/validation.rs` and the allowed-key list): accept `headphone_files`.

### 2. DSP: `crates/impulcifer-dsp/src/stages/headphone.rs`

Do NOT change `headphone_compensation` or `resolve_headphone_file` (2.x goldens p10 lock them). Add:

```rust
pub struct HeadphoneSpreadBand { pub lo_hz: f64, pub hi_hz: f64, pub left_db: f64, pub right_db: f64 }
pub struct HeadphoneAverage {
    pub compensation: HeadphoneCompensation,   // same type the single path returns
    pub recordings: Vec<(FrequencyResponse, FrequencyResponse)>, // each recording's centred left/right, before compensate (for the plot)
    pub spread: Vec<HeadphoneSpreadBand>,
}
pub fn headphone_compensation_average(hps: &[Hrir]) -> Result<HeadphoneAverage, DspError>;
```

Algorithm (requires `hps.len() >= 2`, all the same fs, else `InvalidArgument`):

1. For each recording, exactly as `headphone_compensation` does: `left = magnitude_to_frequency_response(FL left)`, `right = …(FR right)`, `gain = left.center(CenterAt::Band(100.0, 10000.0))`, add `gain` to every `right.raw`. This removes the volume difference between takes and keeps the left/right difference.
2. Recording lengths can differ, so the frequency grids can differ. Interpolate every recording's left and right onto the FIRST recording's left frequency grid (use the existing `FrequencyResponse` interpolation helper; read `crates/impulcifer-dsp/src/fr/` to find it and its log-frequency behaviour). If the grids are already equal, use the values as they are.
3. Power average per frequency: `avg_db = 10*log10(mean_i(10^(db_i/10)))` where `db_i` are the centred `raw` values (they are 20·log10 magnitudes, so this is the mean of |H|²). Verify that `raw` is in dB by reading `magnitude_to_frequency_response`; if it is not, adapt and say so in the report.
4. Build `left`/`right` FrequencyResponses from the averages and run the same `compensate(&zero, &CompensateOptions::default())` as the single path. `responses_tracks` = the first recording's `stack_tracks(&HEXADECAGONAL_TRACK_ORDER, false)`.
5. Spread: smooth a copy of each centred curve to 1/24 octave (use the existing fractional-octave smoothing; pick parameters that give 1/24 octave and say which), then per band `[100, 3000), [3000, 5000), [5000, 8000), [8000, 12500), [12500, 20000)` take the maximum over frequencies of `max_i - min_i`, per ear. Clip the last band to Nyquist; drop bands with no points.

### 3. Service (`crates/impulcifer-service/src/brir/inputs.rs` and friends)

- In the headphone branch of the inputs step: when `config.headphone_files.len() >= 2`, resolve each path (relative to `dir.dir`, else absolute), dedupe as above, and if two or more remain, `open_headphones` each (same function as today, same error on mismatch, naming the file), then `headphone_compensation_average`. If deduping leaves one file, use the single path with that file. When `len() == 1`, behave exactly as if `headphone_compensation_file` were that path (simplest: map it before discovery). Also make `discover` (`brir/discovery.rs`) not log the default `headphones.wav` messages in the averaging case; log instead:
  - `info` `cli_headphone_average` `{count}` then one `info` `cli_headphone_average_file` `{index, file}` per file (index from 1, file as the user gave it), and per band one `info` `cli_headphone_spread_row` `{lo, hi, left_db, right_db}` (Hz as integers, dB one decimal);
  - `warning` `cli_headphone_duplicate` `{file}` for each dropped duplicate.
- `headphone-responses.wav`: first recording, as today.
- `plots/headphones.png`: extend `brir/plots.rs::headphones` with an optional list of per-recording `(left, right)` curves drawn as thin, semi-transparent lines in the same ear colours under the average (left solid, right dashed, as today). Single-file plots must stay as they are.
- Job result (`crates/impulcifer-service/src/lib.rs` near `"alignment":run.alignment`): add `"headphones": {"files": [..as given..], "spread": [{"lo_hz","hi_hz","left_db","right_db"}]}` when two or more files were averaged, else `null`. Carry it through `run` the same way `alignment` travels.
- README (`brir/outputs.rs`): when averaged, a section with title key `cli_readme_headphone_average_title`, the numbered file list (`cli_readme_headphone_average_file`), and the spread table rows (`cli_readme_headphone_spread_row`), and a note `cli_readme_headphone_spread_note` that bands of 6 dB or more change a lot between wearings and more recordings make the average steadier.
- Pre-flight sweep check: `test_signal_check` in `brir/sweep_grid.rs` and its IPC method (find it through `check_test_signal` / `TestSignalCheck`) take an optional `headphone_files: string[]`; each listed file gets its own mismatch entry (with its file name) exactly as the single headphone file does today. Keep the current single `headphone_file` behaviour.
- Strings: the nine overlay catalogs `crates/impulcifer-service/locales/*.json`, same keys and placeholders in all nine. Natural English in `en.json` and the seven non-Korean files, Korean in `ko.json` (polite 합니다 form; say '평균으로 보정했습니다', never '평균했습니다' for files; e.g. `cli_headphone_average`: "헤드폰 녹음 {count}개의 평균으로 보정합니다."). The seven others are translated later.

### 4. Registration and tests

- `features.toml`: `[[feature]] id = "brir.headphone_average"`, `status = "implemented"`, `tests = [...]` naming real tests.
- DSP tests on synthetic headphone Hrirs built in the test (no measured data committed): two recordings that differ only by a broadband gain give the same compensation as either alone within 1e-9 dB (volume is removed); two recordings with a narrow dip in one give an average whose dip depth equals the power-average formula at that bin; recordings of different lengths are interpolated (no panic, grid = first); spread values match a hand computation for a simple case; `len < 2` is rejected.
- Service/integration tests: one file in `headphone_files` produces byte-identical BRIR to `headphone_compensation_file` with the same file (use `data/demo` and a temp copy of the folder); two copies of the same file under different names give a valid run and the result JSON has two files and spread ≈ 0; a duplicate path is deduped with the warning; a missing file fails naming it; `headphone_files` together with `headphone_measurement_file` is rejected; the pre-flight check reports a mismatching listed file.
- CLI test: repeated `--headphone_files` reaches kwargs as an array in order.
- brir-3x: if `.github/scripts/brir_3x_integrity.py` can prepare a second headphone recording (for example by copying `headphones.wav` into the run's working folder under another name, or by using the test's temp folder), add a scenario averaging two files, first version `3.26.0`. If the script cannot do that without new infrastructure, skip it and say why.

## Constraints

- No `unsafe`, no new dependencies, no change to any output when `headphone_files` is empty or has one entry. Do not bump versions, do not edit CHANGELOG/README/ADRs, do not touch anything under `apps/impulcifer-app/` (screen and `ipc.d.ts` are Claude's).
- Run in the foreground and finish the report only after they complete (all with `CARGO_TARGET_DIR=E:\Impulcifer-339\target`):
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- --no-deps -D warnings`
  - `cargo test -p impulcifer-dsp -p impulcifer-types -p impulcifer-cli -p impulcifer-service -p impulcifer-policy` (prefix `env -u HTTPS_PROXY` if updater tests fail on proxy CONNECT)
  - `cargo test -p impulcifer-service --lib settings --test ui_catalog`

## Report

Files changed; public signatures as built; tests added; command outputs (pass counts); the interpolation and smoothing helpers you used and their parameters; the result JSON shape and the IPC change for the pre-flight check, exactly, so the screen can be wired; anything in this packet you found wrong or changed, with the reason.
