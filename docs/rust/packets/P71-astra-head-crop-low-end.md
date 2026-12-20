# P71 (ASTRA): check how much the head crop removes from the low end, and optionally extend it (issue #338)

Repository: `E:\Impulcifer` (branch `claude/head-crop-338`, already checked out). Read `E:\Impulcifer\CLAUDE.md` first, especially the 3.x Rust workspace section (extension fields, features.toml gate, brir-3x integrity, no `unsafe`).

## Background

`Hrir::crop_heads` (`crates/impulcifer-dsp/src/hrir.rs`, `crop_heads_with_delays`) cuts every speaker's ear pair at `min(peak_left, peak_right) - (speaker_delay + head)` and fades the first `head` samples in with a rising Hann half (`head = head_ms * fs / 1000`, default `head_ms = 1.0`). When the measured system delivers low-frequency energy before the broadband peak (mixed-phase room correction, subwoofer time alignment), that energy is cut. Issue #338 measured 150–250 Hz losing 3.0–3.5 dB at the default; 30 ms keeps the loss under 0.2 dB. I reproduced it exactly with the 3.x CLI (`--c 1` gives max 3.51 dB, `--c 30` gives 0.20 dB, `--c 50` gives 0.07 dB over 40 Hz–1 kHz).

## What to build

### 1. DSP: `crates/impulcifer-dsp/src/stages/low_end.rs` (new, register in `stages/mod.rs`)

```rust
pub const LOOKBACK_MS: f64 = 50.0;      // also the cap for extension
pub const TAIL_MS: f64 = 500.0;         // analysis window after the peak
pub const THRESHOLD_DB: f64 = 0.5;
pub const CANDIDATES_MS: [f64; 11] = [2.0, 3.0, 5.0, 7.5, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0];

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct EarLoss { pub db: f64, pub hz: f64 }          // signed change of the worst band (crop minus reference)
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct SpeakerLoss { pub speaker: String, pub left: EarLoss, pub right: EarLoss }
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct LowEndReport {
    pub mode: String,                  // "warn" | "extend"
    pub requested_head_ms: f64,
    pub effective_head_ms: f64,        // == requested in warn mode
    pub threshold_db: f64,
    pub speakers: Vec<SpeakerLoss>,    // losses at the REQUESTED head, every speaker in hrir order
    pub worst_db: f64,                 // max |db| over speakers and ears at the requested head
    pub exceeded: bool,                // worst_db > threshold_db
    pub suggested_head_ms: Option<f64>,// smallest candidate (> requested) whose worst |db| <= threshold; None if not exceeded or none fits
    pub residual_db: f64,              // max |db| at the effective head
}
pub fn ear_loss(ir: &[f64], fs: u32, peak: usize, speaker_delay: usize, head: usize) -> EarLoss;
pub fn assess(hrir: &Hrir, requested_head_ms: f64, mode: HeadMode) -> Result<LowEndReport, DspError>;
```

`ear_loss` must simulate the real crop exactly, on the IR as it is right before `crop_heads`:

- `peak` is the same index `crop_heads_with_delays` uses: `left.peak_index(0, None, 0.12589).min(right.peak_index(0, None, 0.12589))`. `speaker_delay` is the same `SPEAKER_DELAYS` lookup (factor the lookup out of `crop_heads_with_delays` into a shared private helper so both use one code path; `crop_heads` output must stay byte-identical).
- Reference segment: `r0 = peak.saturating_sub(speaker_delay + lookback)` with `lookback = round(LOOKBACK_MS * fs / 1000)`, `r1 = min(ir.len(), peak + round(TAIL_MS * fs / 1000))`, `reference = ir[r0..r1]`.
- Cropped copy of the same segment: start `s = peak.saturating_sub(speaker_delay + head)`; samples before `s` are zero; the `head` samples from `s` are multiplied by the same `windows::hann(head * 2, true)` first half that `crop_heads` uses (skip the window when the segment is shorter, as crop_heads does).
- Bands: third-octave centres `fc = 1000 * 2^(k/3)` for integer `k` with `40 <= fc <= 1000` (rounding tolerance 1e-9; that is 40..1000 Hz, 15 bands), band edges `fc * 2^(±1/6)`, half-open `[lo, hi)`. Power = mean of `|X(f)|^2` over rFFT bins whose frequency falls in the band; FFT length = next power of two at least `max(segment length, 65536)` (zero padded). Use the crate's existing FFT helper (look in `crates/impulcifer-dsp/src/fft.rs` or wherever `magnitude_response` lives) rather than adding a dependency.
- `db = 10*log10(P_crop / P_ref)` per band; return the band with the largest `|db|` (first one on ties), `hz = fc`. A band with `P_ref == 0` is skipped; if all are skipped return `{db: 0.0, hz: 0.0}`.

`assess`:

- Computes `speakers` and `worst_db` at the requested head.
- `warn`: `effective = requested`; if exceeded, `suggested_head_ms` = smallest candidate > requested whose worst |db| over all speakers/ears is at most the threshold (recompute with that head); `residual_db = worst_db`.
- `extend`: if not exceeded, `effective = requested`. Otherwise `effective` = that smallest candidate, or `LOOKBACK_MS` (50) if none fits; `residual_db` = worst |db| at `effective`. One value for the whole run (never per speaker).
- If `requested_head_ms >= LOOKBACK_MS`: no extension; still report the losses.
- `HeadMode` enum (`Warn`, `Extend`) with `parse(&str)`, next to the other mode enums.
- Speakers missing an ear: skip them (crop_heads would already error).

### 2. Pipeline (`crates/impulcifer-dsp/src/pipeline.rs`)

- In `StageKey::CropAndAlign`, before `hrir.crop_heads`, call `low_end::assess(&hrir, config.head_ms, mode)` and then use `report.effective_head_ms` for EVERY consumer of the head in this run: `crop_heads`, `place_onsets(&mut lfe, …)`, `VirtualBassOptions.head_ms` and `VirtualBassV2Options.head_ms`. Grep the dsp and service crates for any other `config.head_ms` use in the BRIR path and route it too. Keep the value in one local set once. A value only crop_heads sees would misplace the LFE and bass onsets.
- New observer hook `fn on_low_end(&mut self, report: &LowEndReport) -> Result<(), DspError> { Ok(()) }` (default no-op) called right after `assess`. Put the report in the pipeline outputs next to `alignment` (field `low_end: Option<LowEndReport>`).
- With `head_mode = "warn"` (default) the BRIR output must be byte-identical to master for every input.

### 3. Config and CLI

- `crates/impulcifer-types/src/config.rs`: field `head_mode: String`, default `"warn"`, also `"warn"` in `oracle_defaults()`; add `"head_mode"` to `EXTENSION_FIELD_NAMES` (NOT `FIELD_NAMES`); validate `warn | extend` with the same error style as `vbass_mode`.
- `crates/impulcifer-cli/src/options.rs`: `--head_mode` in `EXTENSION_OPTIONS`, choices `warn`, `extend`, default `warn`, help: "What to do when the head crop removes low-frequency energy that arrives before the peak: warn (default) reports it, extend lengthens the pre-response (--c) for every speaker until the loss is at most 0.5 dB, up to 50 ms."
- Service request validation (`crates/impulcifer-service/src/brir/validation.rs` and wherever the allowed key list lives): accept `head_mode`.

### 4. Service (`crates/impulcifer-service`)

- Implement `on_low_end` in `brir/run.rs`. Log only when `exceeded`:
  - warn mode: `warning`, key `cli_low_end_cut_warning`, values `speaker`, `ear` (`left`/`right`), `hz` (integer), `db` (one decimal, signed, e.g. `-3.5`), `suggested_ms` (`{:.1}` or `"50+"` when `None`), `added_latency_ms` (suggested minus requested, one decimal).
  - extend mode: `info`, key `cli_low_end_head_extended`, values `from_ms`, `to_ms`, `added_latency_ms`, `residual_db` (one decimal).
- Job result (`crates/impulcifer-service/src/lib.rs` near `"alignment":run.alignment`): add `"low_end": <LowEndReport as JSON>` (always present for BRIR jobs; `null` only if the stage did not run).
- README (`brir/outputs.rs`, next to `alignment_readme`): when `exceeded`, a short section: title key `cli_readme_low_end_title`, one row per speaker (`cli_readme_low_end_row`: speaker, left db/hz, right db/hz), and a summary line (`cli_readme_low_end_warn` with suggested_ms / added_latency_ms, or `cli_readme_low_end_extended` with from/to/added/residual).
- Strings go in the nine overlay catalogs `crates/impulcifer-service/locales/*.json` (same keys and placeholders in all nine): write natural English in `en.json` and every non-Korean file, and Korean in `ko.json` (polite 합니다 form, no translationese; e.g. `"피크보다 먼저 도착한 저역이 잘려 {speaker} {ear} 귀의 {hz} Hz 부근이 {db} dB 바뀌었습니다. 프리 응답을 {suggested_ms} ms로 늘리면 0.5 dB 안으로 줄어들고, 재생 지연은 {added_latency_ms} ms 늘어납니다."`). Do not translate the other seven; they will be translated later. The ear placeholder value is the raw `left`/`right`; check how existing log strings localise ear names and follow that if there is a pattern.

### 5. Registration and tests

- `features.toml`: new `[[feature]]` `id = "brir.head_low_end_check"`, `status = "implemented"`, `tests = [...]` naming real test functions.
- Unit tests in `low_end.rs` (or `crates/impulcifer-dsp/tests/low_end.rs`) on a synthetic mixed-phase fixture built in the test (do not commit any measured IR): e.g. a broadband impulse at sample P plus a 200 Hz Hann-windowed tone burst (about 4 cycles) whose energy centre sits 3 ms before P, plus an exponentially decaying noise tail. Assert: the loss at 1 ms exceeds 1 dB near 160–250 Hz; at 30 ms it is under 0.5 dB; a pure minimum-phase fixture (impulse + decaying tail, nothing before the peak) stays under 0.1 dB at 1 ms; `assess(..., Extend)` returns a single effective head from `CANDIDATES_MS`; `assess(..., Warn)` leaves effective == requested and fills `suggested_head_ms`.
- A test that the head-crop helper refactor keeps `crop_heads` byte-identical (the existing golden `p08_demo_crop_heads` must still pass).
- A pipeline or service test that with `head_mode = "extend"` the LFE onset and the virtual bass use the effective head (for example expose the effective head through the report and assert the LFE peak offset matches it).
- CLI test that `--head_mode extend` reaches kwargs and that an invalid value is rejected.
- Run `data/demo` through the release CLI in both modes and report the `low_end` worst_db per speaker you get. If demo exceeds the threshold, say so (that would change the default warn log, not bytes).
- brir-3x: add a scenario in `.github/scripts/brir_3x_integrity.py` that runs `data/demo` with `--head_mode extend` (first version `3.25.0`); follow the file's conventions.

## Constraints

- No `unsafe`, no new dependencies, no change to any output in warn mode. Do not bump versions, do not edit CHANGELOG/README/ADRs (Claude does those). Do not touch anything under `apps/impulcifer-app/` (the screen and `ipc.d.ts` are Claude's).
- Run commands in the foreground and finish your report only after they complete:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- --no-deps -D warnings`
  - `cargo test -p impulcifer-dsp -p impulcifer-types -p impulcifer-cli -p impulcifer-service -p impulcifer-policy` (prefix with `env -u HTTPS_PROXY` if service updater tests fail on proxy CONNECT errors)
  - `cargo test -p impulcifer-service --lib settings --test ui_catalog`
- Issue repro you can run yourself after `cargo build --release -p impulcifer-cli`:
  `python C:/Users/32170336/AppData/Local/Temp/claude/b7093525e1d0c75f/ecc44eea-4f75-5c1e-b5be-a0f0bb371b68/scratchpad/repro338/run3x.py C:/Users/32170336/AppData/Local/Temp/claude/b7093525e1d0c75f/ecc44eea-4f75-5c1e-b5be-a0f0bb371b68/scratchpad/repro338/dl/x/impulcifer_head_crop_repro E:/Impulcifer E:/Impulcifer/target/release/impulcifer.exe 1`
  (set `EXTRA="--head_mode extend"` and `SHOWLOG=1` to see the extension and its log). Expected: warn mode logs a loss near 200 Hz of about −3 dB and suggests 20–30 ms; extend mode lands on 20–30 ms and the script's max error drops below 0.5 dB.

## Report

Files changed; the public signatures as built; test names added; command outputs (pass counts); the demo `worst_db` numbers in both modes; the repro numbers in both modes; anything in this packet you found wrong or had to change, with the reason.
