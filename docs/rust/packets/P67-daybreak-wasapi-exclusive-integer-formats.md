# P67 (Daybreak): WASAPI exclusive mode opens integer PCM, not only float32

Issue #328. In exclusive mode `impulcifer-sys-win` asks for float32 (32/32,
`SampleType::Float`) and nothing else: `requested_format`, `search_exclusive_format`
(which only varies the WAVEFORMATEX shape and the channel mask) and
`carries_spec_as_float32`. Windows does no conversion in exclusive mode, and many
devices take only integer PCM there:

| device (48 kHz, exclusive) | IsFormatSupported float32 | Initialize float32 | integer |
|---|---|---|---|
| Thin Audio Gateway (virtual output, 8 and 12 ch) | S_OK | **0x88890008** | 32-bit int opens and plays |
| VB-Audio CABLE Output (capture, 2 ch) | refused | | 16 and 24-bit int only |

The first row also shows that IsFormatSupported is not authoritative: Initialize can
still refuse the format it accepted.

Work in `E:\wt\wasapi-exclusive-int` only. Allowed files:

- `crates/impulcifer-sys-win/src/lib.rs`
- `crates/impulcifer-sys-win/src/sample_format.rs` (new)
- `crates/impulcifer-sys-win/examples/hardware_probe.rs`
- `crates/impulcifer-sys-win/tests/hardware.rs`
- `crates/impulcifer-types/src/audio.rs`
- `crates/impulcifer-audio-io/src/policy.rs`, `crates/impulcifer-audio-io/src/cached_backend.rs`,
  `crates/impulcifer-audio-io/tests/session_fake.rs`
- `features.toml`

Do not touch docs, CHANGELOG, versions, the UI or locales. No `unsafe` (every crate root
has `#![forbid(unsafe_code)]`); do not use `WaveFormat::parse` or `Device::from_raw`.
Shared mode stays exactly as it is (float32 + AUTOCONVERTPCM).

## 1. `SampleFormat` (new `src/sample_format.rs`, platform-independent)

```rust
/// Sample layout a WASAPI stream moves. Shared mode is always `Float32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SampleFormat { Float32, Int32, Int24In32, Int24, Int16 }

impl SampleFormat {
    /// Exclusive-mode search order.
    pub const EXCLUSIVE_ORDER: [SampleFormat; 5] =
        [Self::Float32, Self::Int32, Self::Int24In32, Self::Int24, Self::Int16];
    pub fn container_bits(self) -> u16;   // 32, 32, 32, 24, 16
    pub fn valid_bits(self) -> u16;       // 32, 32, 24, 24, 16
    pub fn bytes(self) -> usize;          // 4, 4, 4, 3, 2
    pub fn is_float(self) -> bool;
    pub fn name(self) -> &'static str;    // "float32", "int32", "int24 in 32-bit container", "packed int24", "int16"
    /// Appends `samples` as little-endian transport bytes.
    pub fn encode_into(self, samples: &[f32], out: &mut Vec<u8>);
    /// Appends one f32 per sample of `bytes` (len must be a multiple of `bytes()`).
    pub fn decode_into(self, bytes: &[u8], out: &mut VecDeque<f32>);
}
```

Declare it `pub mod sample_format;` and re-export `pub use sample_format::SampleFormat;`
from the crate root.

Conversion rules (these are the contract; pin each in a unit test):

- `Float32`: a bit copy both ways, `f32::to_le_bytes` / `f32::from_le_bytes`. No clamp,
  no scaling, NaN payloads preserved. The bytes must equal what `write_frames` and
  `append_packet` produce today.
- Integer encode with `n = valid_bits()`: `q = (f64::from(x) * 2^(n-1)).round()`,
  clamped to `[-2^(n-1), 2^(n-1) - 1]`, NaN becomes 0 (a float-to-int `as` cast gives 0
  for NaN, so clamp in f64 and cast). So 1.0 encodes as the maximum, -1.0 as the minimum.
- `Int24In32` puts the 24 valid bits in the most significant bits of the 32-bit container
  (`q << 8`, low byte zero), as WAVEFORMATEXTENSIBLE defines valid bits.
  `Int24` writes the low three bytes of `q` little-endian.
- Integer decode divides by `2^(container_bits-1)` in f64 and rounds to f32: `Int32` and
  `Int24In32` read an `i32` and divide by 2^31 (so a container with garbage in its low
  byte still decodes), `Int24` sign-extends three bytes (`i32::from_le_bytes([0, b0, b1, b2]) >> 8`)
  and divides by 2^23, `Int16` divides an `i16` by 2^15.
- Round trip: every integer code of `Int24In32`, `Int24` and `Int16` survives
  decode then encode exactly (f32 holds 24 bits); test the extremes and a few interior
  codes for each.

No dither: the stream carries test sweeps, and a deterministic quantiser keeps
recordings reproducible. Say so in one comment.

## 2. Capture and render paths

Every place that assumes four bytes per sample takes the stream's `SampleFormat`:

- `append_packet(source, scratch, pending, channels, format, diagnose_zeros)`:
  byte count = frames x channels x `format.bytes()`; decode through
  `format.decode_into`; the zero-run diagnostic tests the decoded samples
  (`to_bits() & 0x7fff_ffff == 0`, which is what it tests today for float32).
  `CaptureQueue::push_packet` passes the format on.
- `WasapiSink::write_frames`: `self.scratch.clear(); format.encode_into(samples, self.scratch)`.
  The trace checksum stays over the scratch bytes.
- Both scratch allocations in `open_output_session` / `open_input_session` use
  `format.bytes()`.
- `read_into`'s backlog bound (`self.queue.pending.len() > self.scratch.len() / size_of::<f32>()`)
  means "more than one endpoint buffer of samples queued". Keep that meaning with the
  new byte width (for example store `buffer_samples = buffer_frames * channels` in the
  session and compare against it).
- The `negotiated_buffer` trace detail names `format.name()` instead of `format=float32`.
- Tests: `FakePacket` gets a format (frames = bytes / (format.bytes() x channels)); the
  existing f32 tests keep their exact assertions. Add packet tests for `Int16` and
  `Int24` (a packet of known codes appends the expected f32 values, raw zero runs counted).
- `WasapiOutputSession` and `WasapiInputSession` get `pub fn sample_format(&self) -> SampleFormat`.

`bytes_to_f32` / `f32_to_bytes` (test helpers) may stay or be replaced by the new helpers.

## 3. Exclusive search with Initialize inside it

Carry the chosen `SampleFormat` from the search into the session as the enum; do not
re-derive it from `WaveFormat` getters.

`requested_format(spec, format)` builds
`WaveFormat::new(container_bits, valid_bits, Float|Int, rate, channels, None)`.

Candidates for one `SampleFormat`, in this order (what `search_exclusive_format` does
today for float32):

1. the requested WAVEFORMATEXTENSIBLE verbatim;
2. for 1 and 2 channels, `requested.to_waveformatex()` when it returns `Ok` (wasapi 0.25
   refuses the ambiguous 24-bit layouts; skip those as today);
3. `WaveFormat::new(.., Some(mask))` for each `wasapi::make_channelmasks(channels)` mask
   that differs from the requested mask.

The open walks `SampleFormat::EXCLUSIVE_ORDER` x candidates. For each candidate:

- `IsFormatSupported(Exclusive)` on one query client (reused for all queries).
- If it accepts: a **fresh** `device.get_iaudioclient()`, `stream_mode` computed for
  this candidate (the aligned period depends on its block align), then
  `initialize_client`. Never re-initialize a client whose Initialize failed.
- The first candidate that initializes wins; return `(client, format, sample_format)`.

Classify every HRESULT the search meets, from the query or from Initialize:

| class | HRESULTs | action |
|---|---|---|
| format refusal | `AUDCLNT_E_UNSUPPORTED_FORMAT` (0x88890008), `WasapiError::UnsupportedFormat` | next candidate |
| exclusive unavailable | `AUDCLNT_E_DEVICE_IN_USE` (0x8889000A), `AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED` (0x8889000E) | stop; `AudioError::ExclusiveUnavailable` (section 4) |
| device gone | `AUDCLNT_E_DEVICE_INVALIDATED` (0x88890004), `AUDCLNT_E_SERVICE_NOT_RUNNING` (0x88890010) | stop; `AudioError::Backend` as today |
| anything else on a candidate | e.g. `E_INVALIDARG`, `AUDCLNT_E_BUFFER_SIZE_ERROR`, `AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED`, `AUDCLNT_E_ENDPOINT_CREATE_FAILED` | remember "<candidate>: <error>", next candidate |

Failures that are not about a candidate (creating the query client, `get_device_period`,
`calculate_aligned_period_near`, the fresh `get_iaudioclient`) stay `AudioError::Backend`
as today.

When no candidate initializes:

- if every failure was a format refusal: `AudioError::UnsupportedFormat` with
  `EXCLUSIVE_REFUSED_DETAIL` (rewrite it to name the sample formats, for example
  `exclusive format rejected: IsFormatSupported refused every candidate (float32, int32,
  int24 in 32-bit container, packed int24, int16; each verbatim, as a plain WAVEFORMATEX
  for mono and stereo, and with each channel mask)`), followed by
  `; Initialize refused <candidate>, <candidate>` when Initialize refused any;
- if any failure was in the last class: `AudioError::ExclusiveUnavailable` naming each
  such candidate and its error. A driver that answers oddly for one layout must not
  turn a device that used to fall back to shared into a hard failure.

`UnsupportedFormat` is remembered per endpoint and spec by `CachedBackend` for the life
of the process; `ExclusiveUnavailable` is not, because another app releasing the device
or the user re-enabling exclusive control changes the answer.

Candidate descriptions name the sample format and the layout:
`exclusive int24 format accepted verbatim`, `... accepted as a plain WAVEFORMATEX (cbSize 0)`,
`... accepted with channel mask 0x3f`. Rename `ExclusiveCandidate` as you see fit and
update `exclusive_probe_detail_names_the_accepted_candidate` (keep that test name; it
is in `features.toml`).

Replace `carries_spec_as_float32` with a check that the accepted format has the
spec's rate and channel count and the candidate's subformat and bit widths. Keep a
test that the plain WAVEFORMATEX copy of a 1 and 2 channel float32 and int16 format
still passes it (rename `waveformatex_fallback_still_carries_float32` only if you
also update `features.toml`).

The trace gets one `initialize_client` stage per attempt.

### Probe

`probe` in exclusive mode stays query-only: it must not Initialize (that would seize
every device in the matrix). It walks the same order and reports the first candidate
IsFormatSupported accepts (`supported: true`, its description). Format refusals and
last-class answers move on; device-gone answers are the probe's `Err` as today. With
nothing accepted it returns `supported: false` and the refusal detail (append the
last-class answers when there were any).

## 4. `AudioError::ExclusiveUnavailable`

`crates/impulcifer-types/src/audio.rs`:

```rust
#[error("exclusive mode unavailable: {0}")]
ExclusiveUnavailable(String),
```

`crates/impulcifer-audio-io/src/policy.rs`: `open_output_with_policy` and
`open_input_with_policy` fall back to shared auto-convert on `UnsupportedFormat` **or**
`ExclusiveUnavailable`; every other error stays an error. Update the module doc line.
Fixed preferences still never fall back. `CachedBackend` keeps remembering only
`UnsupportedFormat`.

Tests (next to the existing ones in `session_fake.rs` / `cached_backend.rs`):

- `auto_policy_falls_back_when_exclusive_is_unavailable` (output and input);
- `fixed_exclusive_reports_exclusive_unavailable_without_fallback`;
- `exclusive_unavailable_is_not_remembered` (a second exclusive open reaches the inner
  backend again).

grep the workspace for other matches on `AudioError` variants (service, CLI, Python
crate, benches) and keep them compiling and meaningful.

## 5. Hardware test and example

- `examples/hardware_probe.rs`: open through `open_output_session` / `open_input_session`
  and print `output format: <name>` / `input format: <name>` next to the modes.
- `tests/hardware.rs`: add
  `#[ignore = "requires Windows audio hardware"] exclusive_open_while_a_shared_stream_runs`:
  on the default output, open and start a shared session on a second thread that
  keeps playing silence, then open exclusive on the test thread. Accept `Ok`,
  `UnsupportedFormat` or `ExclusiveUnavailable`; fail on `Backend`. Join the thread.

## 6. features.toml

- `audio.output_exclusive` and `audio.input_exclusive`: add the new sample format and
  packet tests and `impulcifer-sys-win::exclusive_open_while_a_shared_stream_runs`.
- `recording.share_mode`: add the three policy tests from section 4.
- Every named test must exist (`cargo test -p impulcifer-policy` checks).

## 7. Gates (foreground, report the tail of each)

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- --no-deps -D warnings
cargo test -p impulcifer-sys-win
cargo test -p impulcifer-audio-io
cargo test -p impulcifer-types
cargo test -p impulcifer-policy
cargo test -p impulcifer-service --test recording
```

The shell sets `HTTPS_PROXY`; if an updater loopback test fails with CONNECT errors,
rerun with `env -u HTTPS_PROXY` and report both. Do not run the ignored hardware tests
or the example; Claude runs them on the devices. Do not commit.

## Report

Changed files; the public items added (`SampleFormat` and its methods, the session
accessors, the error variant); the classification as implemented (quote the match);
the new test names; gate output tails.

## Follow-up on hardware (Claude, after the packet)

The first exclusive loopback on VB-Cable (packed int24 both ways) exposed two render
problems that the old float32-only search never reached on this machine. Both are fixed
in `play_with_sink`'s exclusive path; the shared path is unchanged.

- The device kept the last period queued until another one was written, so the drain
  loop that waits for zero padding never returned. Exclusive playback now writes
  silence behind the data and stops once the padding is no larger than the silence
  written after the last data frame.
- The device dropped the buffer written before Start and played silence for it (the
  first 1920 frames of a tone never reached the capture). Exclusive playback now primes
  one buffer of silence before Start; the data follows one buffer later.

Test: `exclusive_render_primes_and_drains_with_silence`. The hardware test
`exclusive_open_while_a_shared_stream_runs` no longer unwraps the shared stream's
result: with Windows' default "give exclusive mode applications priority" the exclusive
open succeeds and the shared stream is invalidated. Measurements: `docs/rust/HARDWARE.md`,
2026-11-30.
