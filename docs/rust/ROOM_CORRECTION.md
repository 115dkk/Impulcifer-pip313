# Room correction v2

The Rust room stage defaults to `schroeder`. The Python 2.x implementation is unchanged. `room_range=legacy` dispatches to the original room calculations, including their full-Hann limit mask, and produces `RoomTerm::LegacyError`. Oracle tests explicitly select legacy; they do not regenerate goldens or relax tolerances.

## Configuration

| Option | Default | Accepted values |
| --- | --- | --- |
| `room_range` | `schroeder` | `legacy`, `modes`, `schroeder`, `extreme` |
| `room_volume` | unset | cubic metres, greater than 0 and at most 10000 |
| `schroeder_freq` | unset | override in Hz, 50–1000 inclusive |
| `room_max_boost` | 12 | dB, 0–24 inclusive |

`room_mode` defaults to `eq` (`eq`, `tuning` or `tuning2`). Both tunings are independent of the range and accept `legacy`; see the processor specifications below (v1 under "Virtual room tuning", v2 under "Virtual room tuning v2").

These are extension fields, not additions to the frozen 33-field 2.x list. CLI defaults are suppressed: omitting the flags preserves the old kwargs object. The service bootstrap includes all eleven extension defaults (the eleventh, `vbass_mode`, is described under "Virtual bass v2"). Service validation returns `INVALID_REQUEST` with `details.field`; CLI validation exits 2. `specific_limit` and `generic_limit` apply only in legacy mode.

## Measurement preparation

Calculations use the existing logarithmic grid: 10 Hz to Nyquist, ratio 1.01. Microphone calibration is subtracted first. Specific responses reuse the first response's 100 Hz–10 kHz centring gain. Generic tracks are centred individually and use the existing average/conservative combination, with the correction limit set to zero. The unmasked error is measured minus target. Positive gain means boost.

Specific SNR is computed after head cropping but before tail cropping. Generic SNR uses the split IRs. With `L = min(length/4, fs)`, the first and last L samples give signal and noise spectra. Both use identical rectangular windows, the existing IR-to-response mapping, and constant 1/6-octave smoothing. Their dB difference is SNR. Rectangular windows avoid suppressing the direct impulse near the start. IRs shorter than one second have unavailable SNR, skip this cap and generate a warning. Exact silent segments use a finite −600 dB floor. Generic correction uses the minimum SNR of its tracks; if any track lacks SNR, the combined SNR cap is unavailable.

## Schroeder estimate

Use all specific IRs, or generic IRs if no specific measurements exist. For octave centres 125, 250 and 500 Hz, apply order-4 Butterworth high-pass at `centre/sqrt(2)` and low-pass at `centre*sqrt(2)`. Cutoffs passed to `butter` are divided by Nyquist. Skip a band whose upper edge reaches Nyquist.

The existing `decay_times` helper's `rt30` and `rt20` are elapsed times for 30 and 20 dB, not extrapolated T60. Multiply by 2 and 3 respectively, preferring rt30; retain T60 estimates in 0.05–3.0 seconds and take their median.

- Override: clamp to 50–1000 Hz; source `Override` (takes precedence).
- Known T60 and supplied volume V: `2000*sqrt(T60/V)`, clamped to 80–500 Hz; source `Volume`.
- Known T60 without V: assume 50 m³ and clamp to 120–300 Hz; source `AssumedVolume`.
- No usable T60 and no override: 200 Hz; source `Fallback`.

## Low-frequency rolloff

Smooth the calibrated, centred measured response by 1/6 octave. Scan candidate knees from 160 Hz down to 20 Hz in 1/12-octave steps. Fit dB versus log2 frequency in the lower octave `[fc/2,fc]`. A high-pass slope is positive.

Accept the highest candidate with slope at least +9 dB/octave whose lower-frequency samples are all at least 6 dB below its level. Only samples with SNR at least 10 dB participate when SNR is available. Require at least one participating sample; an empty set is not evidence of a rolloff. The candidate level uses the grid sample immediately below fc.

The plateau is the median over `[knee,2*knee]`. The rolloff is the highest grid frequency at or below the knee with response at most plateau−6 dB, or the knee if none exists. Enforce `knee >= rolloff*2^(1/4)`. This is source `Slope`.

If slope detection fails, smooth SNR by 1/3 octave. A contiguous sub-10-dB region starting at the lowest grid frequency yields a rolloff at its upper edge, capped at 160 Hz, and a knee at rolloff·sqrt(2), source `Snr`. Otherwise there is no rolloff. Generic measurement rolloff is the highest detected rolloff across its split IRs.

Reference checks cover order-2 50 Hz and order-4 45 Hz analog high-pass responses, with and without `8/(1+(f/100)^2)` dB boundary gain, and an isolated −12 dB, 1/6-octave dip at 35 Hz. The dip alone must not be classified as rolloff.

## Ranges and gain

Constant fractional-octave smoothing uses the existing quadratic Savitzky–Golay implementation.

- **Modes:** upper frequency `f_hi=f_S/sqrt(2)`. Preserve the bass balance and remove resonances. The narrow view is 1/24 octave; boosts use a further 1/6-octave smoothing of the resonance error.
- **Schroeder:** `f_hi=f_S`. Error is the full measured-minus-target curve. Cuts use 1/12 octave and boosts 1/6 octave.
- **Extreme:** `f_hi=10000 Hz`. Below f_S use Schroeder smoothing. Above it, interpolate log2 smoothing width versus log2 frequency through `(f_S,1/12)`, `(1000,1/3)`, `(4000,1)`, constant above 4 kHz. Precompute widths 1/12, 1/6, 1/3, 1/2 and 1 octave and interpolate adjacent curves in log2 width. If f_S is 1000 Hz, the 1 kHz upper-band anchor wins above the boundary.

### Modes specification conflict

A literal `S_(1/24)(e) - S_1(e)` with the existing quadratic smoother cuts the specified +8 dB Q=5 peak at 60 Hz on a +6 dB shelf by only 2.91 dB, conflicting with the required cut of at least 6 dB. To retain the stated purpose and numerical acceptance test, modes uses a robust median bass baseline over `[f/2,2*f]` instead of quadratic `S_1`. It subtracts this baseline from the 1/24-octave view. The test checks the Q=5 peak and a change at 30 Hz no larger than 1.5 dB. This is a deliberate deviation, not a claim of equivalence to the written smoothing equation.

Before caps, `G=-c` for positive cut view c; otherwise `G=max(-b,0)` for boost view b.

| Cap | Value |
| --- | --- |
| Cuts below f_S | 24 dB |
| Extreme cuts above f_S to 1 kHz | 12 dB |
| Extreme cuts above 1 kHz | 6 dB |
| Specific boosts up to f_S | max_boost |
| Specific boosts f_S to 1 kHz | min(6,max_boost) |
| Specific boosts above 1 kHz | min(3,max_boost) |
| Modes specific boosts | min(6,max_boost) everywhere |
| Generic average boosts | 0 (cut only) |
| Generic conservative boosts | min(3,max_boost) |
| Generic boosts above f_S/sqrt(2) | fade to 0 |

Every cap step is interpolated linearly in log2 frequency across `[f0*2^(-1/4), f0*2^(1/4)]`. The generic zero-boost boundary uses this same continuous transition; zero is reached at its upper transition edge, rather than an abrupt step at f0.

The rolloff multiplier affects only boosts: zero below rolloff, a rising half-Hann up to the knee, then one. SNR further limits boosts to `max(0,SNR−20)` dB. Cuts remain available below rolloff.

The upper fade is a falling half-Hann from `f_hi/sqrt(2)` to f_hi, except extreme uses 5–10 kHz. The log-frequency half-Hann is `0.5*(1+cos(pi*t))`, with t clamped to [0,1].

For extreme, blend final left/right gains per speaker toward their mean using a rising half-Hann from 500 to 700 Hz. Above 700 Hz they are identical. This happens after caps, upper fade and virtual-bass hand-off, not before smoothing. The blend must not undo a per-ear limit: each ear's final boost limit is its boost cap after the rolloff and SNR limits, times the upper fade and the hand-off mask, and the mean is first lowered to the smaller of the two ears' limits (`min(mean, limit_L, limit_R)`; cuts are unaffected because the cut caps are the same for both ears). Each blended gain is then a mix of two values within that ear's limit, so both ears stay within their own limits, and above 700 Hz both equal the limited mean. Without this step an ear whose SNR allows no boost received half of the other ear's boost.

## Virtual-bass hand-off

The room gain is multiplied by the magnitude response of the exact LR8 high-pass used by virtual bass: order-4 Butterworth high-pass duplicated twice. The shared SOS constructor leaves virtual-bass synthesis unchanged. Below crossover/sqrt(2) the mask is explicitly zero. At crossover times `2^(-1/4),1,2^(1/4),sqrt(2),2`, the mask is approximately 0.20, 0.50, 0.80, 0.94 and 0.996 (test tolerance 0.02). Invalid or Nyquist-exceeding cutoffs return the identity mask, matching virtual bass's existing early-return behaviour at Nyquist.

## Virtual bass v2

ADR 0006. `vbass_mode` is `auto` (default), `manual` or `legacy`. Legacy runs the unchanged 2.x function (`apply_virtual_bass`); oracle tests select it through `ProcessingConfig::oracle_defaults()`. Manual uses `vbass_freq`; `from_kwargs` selects manual when the kwargs carry `vbass_freq` without `vbass_mode`. Auto and manual share everything below except where the crossover comes from.

### Crossover

For every speaker with both ears, the cropped responses (as after `CropAndAlign`; `crop_heads` and `crop_tails` suffice) go through `magnitude_to_frequency_response` and are power-averaged per grid point, `10·log10((10^(L/10)+10^(R/10))/2)`. The average goes to `detect_rolloff` without SNR (the slope search of "Low-frequency rolloff" above). The automatic crossover is twice the highest rolloff (`freq`, the point 6 dB under the plateau), rounded to whole hertz and clamped to 30–500 Hz. With no rolloff at all, auto applies nothing and logs `cli_vbass_auto_none`. Manual warns (`cli_vbass_below_rolloff`) when its crossover is below the highest rolloff times √2.

The pair average is what makes the detection usable on in-ear responses: per ear, a room-mode dip can pass for a rolloff, and the other ear usually fills it. The demo resolves to 109 Hz (FL, 6 dB down at 54 Hz). One octave above a 2nd–4th order rolloff's −6 dB point the speaker is within 0.3–1.2 dB, so the high-passed measurement is intact at the crossover.

The service resolves the crossover before the room stage, because the hand-off mask needs it: when virtual bass is on and not legacy, it opens the measurements first, crops a copy and resolves the plan there. Progress steps keep their order.

### Synthesis

The unit synthetic bass, the interaural shelf, the ITD, the head delay and the LR8 high-pass of the measured response are the legacy ones. What changes:

| Step | Rule |
| --- | --- |
| Level band | B = [f_c, min(4 f_c, 0.45 fs)] |
| Level | For each speaker, the ear that receives the unshelved copy (left for left-side speakers, otherwise right): `magnitude_to_frequency_response`, plus the room EQ v2 gain of that ear when room EQ v2 runs (`RoomTerm::Gain`, hand-off mask included), smoothed at 1/6 octave, median over B. The gain is the median over speakers minus the same median of the unit bass before its low-pass. |
| Room target | Only with room correction on, in a v2 range or tuning, and a target that is not flat: a minimum-phase filter of `T(min(f, 2 f_c)) − T_B` on a 2n FFT, with T_B the target's median over B. |
| Alignment | One delay d ∈ [0, fs/f_c) samples for every speaker: the argmax of the cross-correlation between the high-passed measurement and the synthetic bass, summed over all ears, restricted to f_c/√2–f_c·√2. |
| Output | high-passed measurement + synthetic bass delayed by head + d (and ± ITD on the far ear). |

Sums run sequentially in speaker order, left then right ear.

Demo measurements with the release CLI (`--no_room_correction`, `responses.wav`; "legacy" is `--vbass_mode legacy`):

| Quantity | Legacy | v2 |
| --- | --- | --- |
| Level reference spread across ears at 250 Hz | 11 dB (one FFT bin) | median over two octaves |
| Synthetic level against the direct ears' median over B, median, f_c = 83 / 120 / 250 Hz | −1.1 / 0.0 / +1.0 dB | −0.4 / +0.4 / +0.1 dB |
| Shift of the synthetic bass from a +10 dB, Q 4 resonance at 280 Hz filtered into every recording (f_c = 250 Hz) | +5.4 dB | +1.2 dB; 0 dB when room EQ removes it (synthetic test) |
| Crossover cancellation against the branches' power sum, median (worst), f_c = 83 / 120 / 250 Hz | −1.2 (−4.3) / −6.5 (−10.0) / −10.8 (−13.3) dB | −0.3 (−0.7) / −2.0 (−5.9) / −0.3 (−1.6) dB |

With 14 ears the demo averages the single bin's spread away; a stereo measurement averages four.

A delay per speaker would line up each speaker better, but two speakers playing the same mono bass would then cancel each other's synthetic bass; one delay keeps them coherent as in 2.x.

### Harman bass target

ADR 0021. `vbass_target` is `standard` (default) or `harman`. Standard is everything above, byte for byte. Harman is refused with `vbass_mode = legacy` (`INVALID_REQUEST`, field `vbass_target`; CLI exit 2).

The shelf S(f) is `data/harman-in-room-loudspeaker-target.csv` minus `data/harman-in-room-loudspeaker-target-wo-bass.csv`. The two files share one grid; S is tabulated at every grid frequency up to 300 Hz in `impulcifer-dsp::harman` (`HARMAN_BASS_SHELF`) and checked against the files by `harman_bass_shelf_matches_the_bundled_targets`. Above 300 Hz the difference never exceeds 0.01 dB, so S is held at its 300 Hz value (0 dB) there; below 10 Hz it is held at the 10 Hz value. Between table points, interpolation is linear in log frequency.

| f (Hz) | 20 | 30 | 40 | 50 | 60 | 80 | 100 | 120 | 150 | 200 | 250 | 300 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| S (dB) | 6.77 | 6.81 | 6.77 | 6.64 | 6.35 | 5.27 | 3.75 | 2.40 | 1.12 | 0.31 | 0.06 | 0.00 |

With room correction on, in any range or mode, the prepared room target T (interpolated and centred at 1 kHz, as the room stage uses it) contributes its own bass shape R(f) = T(min(f, 300)) − T(300); with room correction off, R = 0. The filter is

X(f) = S(min(f, 300)) − R(f)

on a 2n FFT (n the response length after the stage's padding), made minimum phase with the room-target shaping's `minimum_phase`. It is applied after the output row of the table above, to every ear the stage processed (speakers with both ears, in speaker order, left then right): zero-pad to 2n, multiply, inverse transform, keep n samples. Level and alignment are computed before it as for standard; both branches get the same filter, so their alignment holds.

With Harman, the room-target shaping of the synthetic bass (item 5 above) uses the room correction target T whenever room correction is on, also in the legacy range of room EQ, where standard leaves the synthetic bass flat. Otherwise the synthetic branch would not carry the R that X takes out. In the v2 ranges and both tuning modes this is the same target standard already uses, so there Harman equals standard times X.

R does not check whether the room EQ reached T. The rule is that Harman swaps the bass shape standard aims for, so Harman minus standard is always S − R: with a Harman room target X stays within 0.01 dB of 0, with the no-bass Harman target or a flat target X = S.

Over the table frequencies in 20–300 Hz, with room correction on: `harman_matches_room` is set when max |S − R| is below 0.5 dB (the room target already has the Harman bass, so Harman changes almost nothing); `harman_replaced_room` is set when max |R| is at least 0.5 dB and `harman_matches_room` is not. With Harman, `cli_vbass_room_target` is not logged, because its bass shape is swapped out.

### Logs

| Level | Key | Arguments |
| --- | --- | --- |
| info | cli_vbass_auto | freq, speaker, rolloff (integer Hz) |
| warning | cli_vbass_auto_none | — |
| warning | cli_vbass_below_rolloff | freq, speaker, rolloff |
| info | cli_vbass_match | lo, hi (integer Hz), delay (ms, 1 decimal) |
| info | cli_vbass_room_target | — |
| info | cli_vbass_harman | — |
| info | cli_vbass_harman_room | — |
| info | cli_vbass_harman_same | — |

## Equalization, plots and self-check

V2 returns `RoomTerm::Gain`: each entry has centred measured raw response, target, equalization G, and error −G. Legacy retains its original error entries. In the equalize stage, v2 room gain bypasses heavy/light error smoothing and is subtracted from both `error` and `error_smoothed` immediately before `equalize`. The global 40 dB ceiling remains unchanged. Room plots continue to consume the error representation; no plotting crate was changed.

Residual is `x+G` (mode resonance error for modes, original error otherwise), smoothed by 1/6 octave. Compute RMS across logarithmic grid points from `max(20,knee,crossover*sqrt(2))` to `f_hi/sqrt(2)`. Omit absent terms from the lower bound and skip an empty interval. A result above 3 dB emits a warning. Extreme residuals use the final diotic gains.

## Logs

No new keys are emitted by legacy. Placeholder formatting is done by the service and translations remain catalog-owned.

| Level | Key | Arguments |
| --- | --- | --- |
| info | cli_room_range | range, f_hi (integer Hz) |
| info | cli_room_schroeder | freq (integer Hz), t60 (2 decimals), volume (1 decimal) |
| info | cli_room_schroeder_assumed | freq, t60 |
| info | cli_room_schroeder_override | freq |
| warning | cli_room_schroeder_fallback | freq |
| info | cli_room_rolloff | speaker, side, freq |
| info | cli_room_rolloff_snr | speaker, side, freq |
| warning | cli_room_snr_unavailable | speaker, side |
| warning | cli_room_selfcheck_warning | speaker, side, rms (1 decimal), lo, hi (integer Hz) |
| info | cli_room_vbass_handoff | freq |

Sides are `left`, `right` or `both`; generic diagnostics use speaker `room.wav` and side `both`.

## Virtual room tuning

### Model and placement

`room_mode=eq` is the unchanged per-ear room EQ v2. `room_mode=tuning` instead
reproduces a room-correction processor in each speaker feed during recording:
`F * BRIR`. One magnitude-and-phase FIR per speaker is applied identically to its
two ears. Before finite output cropping, this preserves the interaural transfer
ratio, hence the head/ear ILD and IPD. Headphone correction remains separate.
Tuning never executes v2's gain, range, boost, rolloff or LR8 handoff rules.
`room_range` and `room_max_boost` are inert, including `room_range=legacy`.
`room_volume` and `schroeder_freq` matter only for the Schroeder phase stop.

The room stage prepares `RoomCorrection.tuning` and returns an empty `RoomFrs`:
equalize receives no room term. Its 5 Hz FIR resolution would blur the processor's
1/24-octave LF work. The plan is applied at the end of `CropAndAlign`, after
`crop_heads`, `align_ipsilateral_all`, `align_onset_groups_peak_leftref` and
`crop_tails`, before `VirtualBass`. There is no stage row or progress increment.
Later analysis sees the processed BRIR; virtual bass replaces the processed LF
band without requiring another tuning gate. Keep each convolved response's old
length plus D samples and drop the remainder, fading the new last 5 ms with a
falling half-Hann. Unmeasured speakers receive only the common delay, not a trim.
No ear-position measurements means no tuning and no delay.

### Options

| Field / CLI option | Default | Values |
| --- | --- | --- |
| `room_tuning_delay` | `"10"` | `auto` or 2–20 ms |
| `room_tuning_phase_limit` | `"full"` | `off`, `schroeder`, `full`, or 300–20000 Hz |
| `room_tuning_max_boost` | 6 | 0–12 dB |
| `room_tuning_curtain` | 300 | 100–5000 Hz |
| `room_tuning_level_match` | true | true / false |

Delay and phase-limit JSON accept strings or numbers; numeric values are stored
as decimal strings. They parse into `TuningDelay::{Auto,Ms}` and
`PhaseLimit::{Off,Schroeder,Full,Hz}`. A numeric stop at or above 0.45 fs is full.
`off` retains magnitude and optional speaker-level correction, but has no phase
inverse, pre/post magnitude windows or added delay. CLI spelling uses `--` plus
the field name; level matching explicitly takes `true|false`. Validation names
the offending field; these are extension options, not 2.x parity fields.

### Measurements and common-clock provenance

Use speaker-specific omni ear-position measurements, split by the room stage,
`crop_head(1 ms)`, then the first N=fs samples (zero-pad shorter inputs). FFT
length is exactly N, so bin spacing is 1 Hz, not a power-of-two approximation.
Two positions are two points; one position runs the entire single-point chain
and logs `cli_room_tuning_single_point`. Subtract microphone calibration only
from magnitude. `room.wav` is never used: it is usually one point of one speaker;
log `cli_room_tuning_room_wav_ignored` once if present. With no specific data log
`cli_room_tuning_no_data` and leave every channel unchanged.

Retain uncropped split IRs and recording membership for auto-delay and the
omni-only geometry check. Different files have independent latencies: never
compare their absolute arrivals, and never compare omni arrivals with in-ear
BRIR arrivals (head diffraction legitimately changes the latter). For a symmetric
pair in `IPSILATERAL_PAIRS` except FC, recorded in the same omni file, arrival is
`argmax(abs(h))`. At the left position the left speaker must arrive first; at the
right position the right speaker must arrive first. A reversed ordering exceeding
0.05 ms warns `cli_room_tuning_mismatch` for both speakers. Non-symmetric pairs
(BL/SL and SR/BR on the demo) and single-speaker files are not checked. These
warnings do not disable processing. The demo FL/FR differences are +0.125 ms
at left and −0.250 ms at right: neither warns.

### Shared numerical primitives

Let f be FFT-bin frequency and k positive bin index, k=1…N/2. Fractional-octave
boxcar `S_b(X)` uses width
`w=f_k*(2^(1/(2b))-2^(-1/(2b)))`,
`m=max(1,floor(w/(2*delta_f)))`, and the mean over the half-open range
`[max(1,k-m),min(N/2+1,k+m+1))`, implemented with cumulative sums. DC is unchanged.
Negative frequencies are the conjugate mirror (real mirror for real data); even-N
Nyquist is real when transformed to real time. The same primitive smooths complex
phase vectors and real linear magnitudes.

Define `L(fc)=1/(1+(abs(f)/fc)^4)` and the five weights
`w0=L(100)`, `w1=(1-L(100))*L(150)`, `w2=(1-L(150))*L(200)`,
`w3=(1-L(200))*L(300)`, `w4=1-L(300)`.
They are used exactly as written, without renormalizing their sum.
`B(X)=sum(w_i*S_bi(X))`; Normal denominators are `(24,12,6,3,1)`,
Low denominators `(12,6,3,2,1)`. Both reside in one constant table.

Minimum phase of A: IFFT the real spectrum `ln(A+1e-12)`, apply the real-cepstrum
lifter `[1,2,…,2,1 at N/2,0,…,0]`, then `exp(FFT(cepstrum))`.
Quantiles use linear interpolation between sorted samples.

### Excess-phase inverse

Per point, p is the index of maximum absolute h, and
`E_j=H_j*exp(+j*2*pi*f*p_j/fs)/H_min,j`, with minimum phase from the raw magnitude.
The calibrated magnitude is used for weighting and level regularisation:
`r_j=clip((S_3(abs(H_j))/mean_(100<f<10000)(S_3(abs(H_j)))-0.177)/0.5,0,1)`.
For one point `X=conj(E_1)`, `G=r_1`. For two points,
`C=S_3(abs(H_1))*E_1+S_3(abs(H_2))*E_2`, `X=conj(C/abs(C))`,
`G=min(r_1,r_2)*agreement`. Agreement is 1 through 60 degrees of excess-phase
difference, linear to 0 at 120 degrees.

Full applies no phase-band gate. Schroeder sets `f_ph=min(f_S,300)`; a numeric
stop sets `f_ph=x`. Multiply G by 1 below `f_ph/sqrt(2)`, then a falling half-Hann
in frequency to zero at `f_ph`. There is no SNR floor: the attempted safety factor
bound on the demo and was removed, not retuned. For a single point at full phase,
G is exactly the processor's r. No rolloff, local-level, LR8, or residual
linear-phase-fit gate exists.

Blend `X=G*X+(1-G)`, smooth with complex Normal B, normalize `X/=abs(X)`, and take
real IFFT x. For chosen delay D in ms:
`pr_low=clip(D,2,25)`, `pr_mid=min(10,pr_low/2)`, `pr_high=min(5,pr_low/4)`.
Circular time is `t=((n+N/2) mod N)-N/2`. W(pre) equals 1 at t>=0, a half-Hann
`0.5*(1+cos(pi*t/P))` at -P<=t<0, and zero earlier (P in samples). Post-side is
open. Form
`H_ex=(w0+w1)*FFT(x*W(pr_low))+(w2+w3)*FFT(x*W(pr_mid))+w4*FFT(x*W(pr_high))`,
then normalize `H_ex/=abs(H_ex)`. Near-zero complex vectors become identity.

### Magnitude, tone and peaks

The one magnitude spectrum is the spatial power average
`abs(H)=sqrt((abs(H_1)^2+abs(H_2)^2)/2)`, or the single-point magnitude.

1. `M=B(abs(H))` using Normal. Below 15 Hz replace M by
   `min(M,max(M over 15–20 Hz))`.
2. `ref=percentile_35(raw abs(H),100<=f<10000)`. The lower endpoint is
   included, as in the black-box frequency grid (its integer bins carry a tiny
   positive epsilon). Input FFT magnitudes and their smoothing cumulative sums
   use float32; subsequent complex/tone arithmetic uses float64. This boundary
   matters for exact cutoff crossings, not just the last decimal of a spectrum.
3. `M_dB=20*log10(M)`. LF reference is its mean over 1–10 kHz. The first bin
   in 10–1000 Hz at least reference−6 dB is lc, clipped 10–300 Hz, with 300 Hz
   fallback. HF reference is `20*log10(percentile_95(M over 2–22.05 kHz))`.
   The last bin there at least reference−10 dB is hc, clipped 6–20 kHz, with
   16 kHz fallback. Report both.
4. Tracking `t=clip(t_low+t_high+t_noise,0,1)`, where
   `t_low=clip((1.15*lc-f)/(0.15*lc),0,1)`,
   `t_high=clip((f-0.8*hc)/(0.2*hc),0,1)`,
   `thr=mean(M over 200–1000 Hz)*10^(-30/20)` and
   `t_noise=clip((2*thr-M)/thr,0,1)` below 200 Hz, zero above.
5. `natural=M/ref`, `env=min(1,natural)`,
   `flat=(f^4/(f^4+1))*(20000^4/(f^4+20000^4))`,
   `target=env^t*flat^(1-t)`. Above 1 kHz cap target to flat. Multiply a configured
   room target in linear amplitude after subtracting its mean dB over 100 Hz–10 kHz.
   Existing bass boost and tilt remain in the downstream target stage.
6. `inv=clip(target/natural,0,10^(max_boost/20))`; copy bin 1 into DC.
7. Curtain c: `fade=clip((f-c)/(min(2c,fs/2-1)-c),0,1)`;
   `inv=inv*(1-fade)+fade`.
8. `m=IFFT(minimum_phase(inv))`. With phase enabled,
   `Hm=FFT(m*W2(pr_low,500 ms))*(1-fade)+FFT(m*W2(pr_low,10 ms))*fade`.
   W2 also half-Hann-windows the post side to zero at its stated duration.
   With off, `Hm=FFT(m)` without windows.
9. `D_s=round(D*fs/1000)`;
   `initial=H_ex*Hm*exp(-j*2*pi*f*D_s/fs)`. With off use `initial=Hm`, D=0.
10. `sim=abs(H)*abs(initial)`, `tonal=B_Low(sim)`,
    `macro=clip(ref*target/tonal,0.5,2)`.
    Where macro>1, replace by `1+(macro-1)*clip((20000-f)/10000,0,1)`.
    Then `macro=S_1(macro)`.
11. `res=sim*macro/(ref*target)`, `peaks=S_48(max(res,1))`,
    `crush=(1/peaks)^0.6`, `cw=clip((500-f)/200,0,1)`,
    `crush=(1-cw)+crush*cw`.
12. `post=macro*crush`, copy bin 1 into DC, then
    `F=real(IFFT(initial*minimum_phase(post)))`, length N, design zero at D_s.

### Level matching, auto delay and final FIR

For measured speakers use `trim_i=median(ref_j)/ref_i`, clipped to ±6 dB.
Compare its un-clipped dB ratio with the independently median-referenced in-ear
BRIR level (both ears' power summed in 100–500 Hz, after alignment). If they differ
by >2 dB, skip this speaker's trim and log `cli_room_tuning_level_inconsistent`
with the signed difference to one decimal place. Otherwise apply the scalar to
the shared F. Report trim and `omni` / `skipped` source. For levels 0,−3,−10 dB,
the median rule yields −3,0,+6 dB (the last trim is clipped).

A fixed delay applies to every speaker. Auto tries each integer 2…10 ms using
SECS's absolute-plus-shape target-error criterion. Every two-speaker room file
is eligible, symmetric or not, at both ear positions (six demo files). Keep file
order: A is its first speaker and B its second. From the uncropped split, start
both IRs `round(0.001*fs)` before the earlier maximum-absolute peak; take N=fs
samples and zero-pad as needed. This path never uses per-speaker head crops.

For each candidate D:
1. Build independent single-point full-length F_A and F_B, `phase_limit=full`,
   no level match, with configured boost, curtain, calibration and target.
2. Scale F_B by RMS_A/RMS_B, measured in each input's `[p-w,p+w)` clipped to
   available samples, `w=round(0.005*fs)`, p the maximum-absolute peak.
3. Shift the earlier speaker's filter right by `max(p_A,p_B)-p_X`, zero-fill,
   no wrapping. Find q, the largest absolute value over both shifted filters.
4. Crop both to `round(0.51*fs)` samples from `q-int((D/1000)*fs)`, zero-filling
   outside. Preserve this scoring-only float conversion/truncation: 9 ms at
   48 kHz gives 431 samples, whereas the production FIR origin remains the
   rounded 432. No pre-window or minimum-phase-window change is needed.
5. Form `Y=H_A*FFT_N(crop_A)+H_B*FFT_N(crop_B)` with uncropped common-start H.
6. `after_dB=20*log10(B(abs(Y))+1e-12)` (Normal),
   `target_dB=20*log10(ref_A*target_A)`.
7. Over `f_low=max(10,(lc_A+lc_B)/2) < f <= 300 Hz` use (lower edge open,
   reproducing the black-box cutoffs' positive sub-bin epsilon)
   `w=1+clip((300-f)/(300-f_low),0,1)` and `e=after_dB-(target_dB+6)`.
   `abs=sum(w*abs(e))/sum(w)`, `mean=sum(w*e)/sum(w)`,
   `shape=sum(w*abs(e-mean))/sum(w)`, metric=`abs+0.35*shape`.

Choose the smallest summed metric over all eligible files/positions. Candidates
are ascending with strict `<`, so ties keep the smaller D. No eligible file
means 10 ms. Pair-specific level/arrival matching and joint cropping exist only
inside scoring; the production filters retain their shared design origin.

Final FIR starts at index zero, length `round(0.51*fs)`, with the final 5 ms faded
by `(1-n/len)^2`. Its design origin stays at D_s, with pre-ringing in [0,D_s).
No per-speaker or per-ear shift is added. Impulcifer's existing alignment already
performs the processor's speaker distance compensation; matching the two ears
would destroy ITD. **A common design origin is not proof that the largest or
threshold-selected waveform peak moves exactly D_s:** frequency-dependent
filtering can change which local peak is selected. Tests assert the FIR design
origin exactly, demo peaks within D_s ± round(0.1 ms*fs), and unmeasured channels
at exactly D_s. Synthetic peaks retain the exact assertion where it holds.

### Diagnostics and reference acceptance

Log `cli_room_tuning` with integer phase ceiling (Nyquist for full, zero for off)
and chosen delay in ms. Off additionally logs `cli_room_tuning_off`. Single point,
ignored generic file and no-data logs are described above. Warn with
`cli_room_tuning_mismatch` for geometry checks. Pre-echo uses the direct sound
`first_peak_index(data,0,None,0.12589)`, not the largest reflection: maximum
absolute sample in `[0,direct-round(2 ms*fs)]`, relative to the direct sample.
The last 2 ms before the direct sound are excluded on purpose: a full-band
mixed-phase correction applied at the ear always leaves −20 to −45 dB there.
SECS's own single-point filters applied to the demo BRIRs measure −22 to −47 dB
0.5 ms before the direct sound and −33 to −54 dB 2 ms before it; Impulcifer's
two-point filters measure −22 to −35 dB and −33 to −39 dB. That part is heard as
a softer onset, not as an echo.
Measure before/after the tuning convolution separately for each ear, but refer
both ears of a speaker to the larger of the two direct levels (before and after
respectively): the pre-echo of a source is heard against its louder direct
sound, and the head-shadowed contralateral direct sound would otherwise inflate
the ratio (demo SL right ear: −29.3 dB against its own direct sound). Warn with
`cli_room_tuning_preecho` only if tuned > −30 dB **and** tuned >= untuned + 6 dB
for that same ear; never compare one ear with the other ear's baseline.

`cli_room_tuning_weak` now measures representativeness: for each available ear,
1/6-octave smooth the omni and in-ear dB magnitudes, level-match over
100–300 Hz, and compute RMS difference over 30–300 Hz. Warn only if the mean
over measured ears exceeds 4 dB. No old magnitude-only/no-phase/no-SNR keys
remain. EQ emits no tuning keys.

LF decay uses 1/3-octave bands centred at 40, 50, 63, 80, 100, 125 and 160 Hz.
Each is a fourth-order Butterworth prototype transformed to a band-pass and
applied zero-phase (squared digital magnitude, padded FFT to prevent wrapping).
From the direct peak, form the Schroeder backward energy integral; fit dB versus
time from 0 to −10 dB and extrapolate the slope to −60 dB (EDT, ×6). Average
left/right EDT in each band, then take the median of seven bands per speaker.
The second diagnostic is median absolute excess GD over 30–300 Hz, after
1/6-octave complex smoothing of the peak-aligned excess spectrum; average the
two ears' medians. Both EDT and median excess GD are **information only**:
SECS itself can increase them at its own measurement point, so neither judges
whether the room files represent the ears.
README output includes delay, phase limit, points, cutoffs, trim/source,
per-ear untuned/tuned pre-echo and warning status, representativeness RMS,
both before/after informational diagnostics and weak status. EQ per-ear room plots are not
drawn in tuning mode; a dedicated tuning plot is not implemented.

The clean-room reference is `tests/migration/goldens/room_tuning_secs_reference.json`.
For each of its 14 file/speaker entries use the demo estimator, head crop 1 ms,
48000 samples, full phase, 10 ms, max boost 6, curtain 300, no trim, target or mic
calibration. Compare the **uncropped** N-sample FIR. Magnitude is
`20*log10(max(abs(FFT(F)),1e-12))`. Excess spectrum is
`FFT(F)/F_min*exp(+j*2*pi*f*0.010)`; numerical gradient of its unwrapped phase over
positive bins 1…N/2−1 gives excess GD in ms. At all 250 grid points average bins
in `[g*2^(-1/24),g*2^(1/24)]`, interpolating linearly where none falls inside.
Subtract each magnitude curve's own 100 Hz–10 kHz mean. Magnitude bands are
20–100,100–300,300–600,600–10000,10000–16000 Hz; GD bands (only G>=0.9) are
20–40 (report only),40–100,100–300,300–1000,1000–5000 Hz. Report RMS, maximum,
and GD median/kept share. Cutoffs must agree within 1/12 octave.

The golden's four-decimal frequency labels must not be used as averaging
boundaries: reconstruct `15*2^(i/24)` and verify it rounds to each label. Otherwise
isolated LF bins are included/excluded incorrectly (the apparent ~0.5 dB / 2.9 ms
outliers were comparison-grid errors, not filter errors).
Current provisional bounds are magnitude `[0.01;5]` dB and GD `[0.01;5]` ms:
measured maximum × 1.5, rounded up to 0.01, with a 0.01 minimum. Maximum errors
are 0.000534 dB and 0.000149 ms; the first GD band remains report-only. Named
constants retain the provisional comment and require owner review.

`room_tuning_matches_secs_stages` checks three independent single-point entries
against `room_tuning_secs_stages.json`, using the production chain's optional
stage capture: peak/ref, cutoffs, r, smoothed M, t, target, inverse, windowed
minimum phase, macro, crush, final magnitude. Scalar tolerance is 1e-4 relative;
cutoffs match exact integer bins (ignoring serialized ~1e-12 Hz roundoff), spectra
0.01 dB, r/t 1e-3 absolute. All pass; largest spectral discrepancy is 0.000025 dB.
Single-point synthetic excess GD RMS improves 3.1624→0.9404 ms (70.3%).
Off/full differs by 0.2158 dB because only full applies the SECS post windows
to the minimum-phase inverse; the accepted synthetic bound is 0.35 dB.
The demo has no geometry mismatch; final peaks shift 478/481 samples for the
480-sample design origin, within the accepted ±5 samples.

The demo's per-ear representativeness RMS is 1.59–3.45 dB (speaker means
2.20–2.71 dB): no weak warnings. No ear warns about pre-echo either, and
`room_tuning_runs_on_the_demo` asserts both. The loudest tuned pre-echo is
SL-left: −31.49 dB at the default 10 ms and −33.43 dB with auto delay (4 ms),
below the −30 dB threshold; every other ear is at most −35.68 dB at 10 ms
(3.2.1 release CLI). An earlier draft of this section recorded an SL-left
warning at −26.66 dB from a previous version of the measurement; it no longer
applies, and neither the thresholds nor the filter were retuned for it.

On the demo the information-only diagnostics rise for every speaker: at 10 ms
the LF EDT goes from 452–493 ms to 531–602 ms and the median excess GD from
3.1–5.1 ms to 4.6–7.3 ms (FL: 461 → 580 ms, 3.85 → 6.34 ms). Tuning reproduces
the processor's correction at the room measurement points; it does not promise
a shorter bass decay or a smaller excess GD in the binaural result, and a
false `weak` says only that the room measurements represent the ears.

Auto-delay has a separate black-box golden:
`tests/migration/goldens/room_tuning_secs_auto_delay.json`. Its `ir.construction`
defines the common-start inputs, not the per-speaker crop used above. The
`room_tuning_auto_delay_matches_secs` test prints all nine per-file metrics and
the run-level sums, asserts every score within 0.002, and asserts all six chosen
Ds exactly. Maximum score discrepancy is 0.000008. FL/FR left/right, BL/SL right,
and SR/BR left/right choose 10 ms; BL/SL left chooses 7 ms. The former D-dependent
drift came from including the lower scoring-band endpoint; the remaining 9 ms
error came from scoring-crop sample truncation. Flat/no-calibration run-level
sum selects 10 ms. The demo's configured room target and calibration select
4 ms (sum 20.532675); checked separately by the service auto-delay test.

Deliberately not reproduced from SECS: auto-selection above 10 ms, per-pair time
shifts, stereo gain pre-scaling, and low-latency output (which leaves a near-empty
channel on three of the four demo pairs in the owner's black-box observation).

Virtual room tuning reproduces the correction method of SECS by 한플 (DCinside speaker minor gallery, 2026). Impulcifer's implementation is independent; SECS was used only as a black box to produce the reference numbers.

## Virtual room tuning v2

`room_mode=tuning2` reproduces the channel correction (RC) of SECS 2 and, as an
option, its MIMO low-frequency supports. It is a third member of the room
family, next to `eq` (ADR 0004) and `tuning` (v1, SECS 1.41, ADR 0005), and
shares no rule with either. The decisions are recorded in ADR 0008. This
section is the clean-room specification: the implementation was written from
it, and SECS 2 (GPL-3.0) was run only as a black box to produce the reference
numbers in `tests/migration/goldens/room_tuning_secs2_*.json`.

### Model and placement

SECS 2 designs, per loudspeaker, one correction filter in front of the
loudspeaker (minimum-phase PEQ plus an FIR that also undoes part of the room's
excess phase), and optionally adds to each input low-pass "support" copies of
that input sent to other loudspeakers, chosen to cancel the late
low-frequency energy at the measurement positions. A processor in the speaker
feed during recording commutes with every later linear path, so the tuned
BRIR of measured speaker i at ear e is

`BRIR'_i,e = g_i * F_i ⊛ BRIR_i,e + Σ_j Q_ij ⊛ BRIR_j,e`

with F_i the correction filter, g_i its level trim and Q_ij the support from
input i to speaker j (MIMO only). BRIR_j,e are the untuned responses. F_i is
designed from the speaker's omni ear-position measurements, exactly as v1
uses them; the supports are designed on the aligned in-ear BRIRs, because
only they share one time base across recordings and because the ears are the
exact reproduction points.

Placement is v1's: the plan is prepared by the room stage, which returns an
empty `RoomFrs` (equalize gets no room term), and applied at the end of
`CropAndAlign` after `crop_tails`, before `VirtualBass`. No stage row, no
progress increment. `room_range`, `room_max_boost` and every v1 option
(`room_tuning_delay`, `room_tuning_phase_limit`, `room_tuning_max_boost`,
`room_tuning_curtain`) are inert in this mode. `room_tuning_level_match`,
`room_volume` and `schroeder_freq` apply as described below.

### Options

| Field / CLI option | Default | Values |
| --- | --- | --- |
| `room_tuning2_mode` | `"mixed"` | `zero`, `mixed`, `linear`, `long`, or 30–200 (ms, SECS's ultra mode) |
| `room_tuning2_max_boost` | 10 | 0–10 dB |
| `room_tuning2_low` | 20 | 10–200 Hz |
| `room_tuning2_high` | `"auto"` | `auto` or 100–20000 Hz |
| `room_tuning2_mimo` | false | true / false |
| `room_tuning2_fsiso` | 150 | 50–150 Hz |
| `room_tuning2_mimo_low` | `"auto"` | `auto` or 15–150 Hz |
| `room_tuning2_dip_limit` | false | true / false (3.13.0) |
| `room_tuning2_low_protect` | false | true / false (3.13.0) |
| `room_tuning2_bands` | `""` | up to four extra bands `lo-hi,lo-hi` in Hz, `20 ≤ lo < hi ≤ 20000` (3.13.0) |
| `room_tuning2_lf_align` | false | true / false (3.14.0) |
| `room_tuning2_mode_decay` | false | true / false (3.14.0) |
| `room_tuning2_hf_phase` | false | true / false (3.14.0) |
| `room_tuning2_high_basis` | `"strict"` | `strict`, `lenient` (3.15.0) |
| `room_tuning2_high_transition` | 1 | 1, 2, 4 (3.15.0) |
| `room_tuning2_input_hp` | `"off"` | `off` or 10–50 Hz (3.15.0) |
| `room_tuning2_mimo_early` | 60 | 5–60 ms (3.16.0) |
| `room_tuning2_mimo_ear_guard` | false | true / false (3.16.0) |

`room_tuning2_mode`, `room_tuning2_high` and `room_tuning2_mimo_low` accept
strings or numbers in JSON and are stored as decimal strings, like v1's
delay. Values outside the ranges are rejected naming the field (SECS clamps;
Impulcifer validates). These are extension fields and CLI extension options.

`room_tuning2_bands` is a string of comma-separated `lo-hi` pairs in decimal
Hz; whitespace around a pair is ignored and the empty string means none.
Validation rejects, naming the field, a pair that is not two finite numbers,
`lo < 20`, `hi > 20000`, `lo ≥ hi`, and more than four pairs. The pairs are
sorted by `lo` and merged with the primary band ("Band set" below). The three
options of 3.13.0 reproduce improvements the maintainer made in SECS 2R
(ADR 0015); with their defaults every output is byte-identical to 3.12.0.

The three options of 3.14.0 come from the same source (ADR 0015, bundle 2):
the low-frequency arrival alignment (`room_tuning2_lf_align`), the cuts that
shorten long room modes (`room_tuning2_mode_decay`) and the unwinding of the
constant phase rotation the FIR leaves above the band (`room_tuning2_hf_phase`).
With their defaults every output is byte-identical to 3.13.0, except the
low-end protection in `linear` and x ms modes, whose phase-resolution choice
3.14.0 corrects ("Phase resolution" below). `room_tuning2_lf_align` and
`room_tuning2_hf_phase` act on the FIR only: in `zero` mode they are accepted
and do nothing, and the service logs `cli_room_tuning2_zero_inert` once.
`room_tuning2_mode_decay` works in every mode.

The three options of 3.15.0 complete the next part (ADR 0015, bundle 3): the
basis of the automatic upper limit and the multiplier that reaches into the
transition region above it ("Correction band"), and a high-pass common to every
input (`room_tuning2_input_hp`, "Input high-pass"). The bundle also adds a
report that is always on in this mode and changes no output: the corrected
low-frequency phase between speaker pairs ("Pair phase"). With the defaults
every output file is byte-identical to 3.14.0; the report adds log lines and
README text only. `room_tuning2_high_transition` is an integer and must be 1, 2
or 4. `room_tuning2_high_basis` rejects any other word, including SECS 2R's
`agreement` (not reproduced). `room_tuning2_input_hp` accepts `off` or a number
from 10 to 50 inclusive, as a string or a number in JSON, stored as a decimal
string like `room_tuning2_mimo_low`. With a numeric `room_tuning2_high` the two
upper-limit options do nothing. The input high-pass works in every mode.

The two options of 3.16.0 complete the MIMO part (ADR 0015, bundle 4): the early
window after the direct sound that the supports leave alone
(`room_tuning2_mimo_early`) and a guard that judges each ear on its own instead of
their sum (`room_tuning2_mimo_ear_guard`), both in "MIMO supports". Like
`room_tuning2_fsiso` they are read only with `room_tuning2_mimo` on and do nothing
otherwise. With the defaults every output is byte-identical to 3.15.0.
`room_tuning2_mimo_early` is a finite number of milliseconds from 5 to 60 inclusive
(a JSON number, not a string); `room_tuning2_mimo_ear_guard` is a boolean.

Modes (FIR taps at 48 kHz, PEQ bands, lift = design delay, phase resolution β):

| Mode | Taps | PEQ | Lift (ms) | β |
| --- | --- | --- | --- | --- |
| `zero` | none | 32 | 0 | — |
| `mixed` | 2048 | 16 | 8 | 6 |
| `linear` | 2048 | 16 | 28 | 24 or 6 (chosen, below) |
| `long` | 32768 | 16 | 200 | 6 |
| x ms (30–200) | 2048·2^k | 16 | x − 2 | 24 or 6 (chosen) |

For x ms, start at 2048 taps and double while taps < 16384 and
`0.7*taps/48 < x-2` (60 ms → 4096, 200 ms → 16384). In every mode the lift is
capped at `0.7*taps/fs*1000` ms; the listed modes never reach the cap at
48 kHz.

Other sample rates keep times and frequencies: the analysis length is
`N = 2^17*fs/48000` rounded to the nearest even integer and the tap count is
`round(taps*fs/48000)`. Every millisecond quantity becomes a sample count by
truncation, `int(ms*fs/1000)`, as SECS does. Only 48 kHz is checked against
SECS. Sample rates below 44.1 kHz are rejected.

### Measurements and spectra

For each speaker the positions are its ear-position omni measurements in the
order left, right (one or two). Use the room stage's uncropped split IR
(`open_recording_samples(…, 2.0)`); there is no head crop and no length cut.
`room.wav` is never used (log `cli_room_tuning_room_wav_ignored` once if
present). No ear-position measurement for any speaker: log
`cli_room_tuning_no_data` and leave the BRIR unchanged. One position: log
`cli_room_tuning_single_point` and run the single-position chain.

The grid is `f_k = k*fs/N`, k = 0…N/2, computed as `numpy.fft.rfftfreq(N, 1/fs)`;
Δ = f_1 − f_0. For an IR h:

- onset o: the first index at or before the first maximum of |h| with
  `|h| ≥ 0.1*max|h|`;
- RC window: `a = max(0, o − int(0.002*fs))`, `w = h[a : a+int(0.5*fs)]`
  (shorter if h ends), the last `K = int(0.2*len(w))` samples multiplied by
  `0.5*(1+cos(π*k/K))`, k = 0…K−1;
- spectrum `H_p = rfft_N(w)*exp(−j*2π*f*(a−o)/fs)`: every position is placed
  on its own onset, so its window starts 2 ms before time zero. SECS places
  all positions on the listening position's onset (the earliest onset of all
  its speakers there). The chain removes each position's delay before using
  its phase, so only the long-mode analysis sees where a response sits in
  time; it must see each position as SECS sees its listening position, and
  positions recorded in different files have unrelated latencies. (In a SECS
  run of several speakers, one shared origin moves every speaker but the
  earliest away from −2 ms, which changes their long-mode analysis: such a run
  is a reference for levels only.)

Microphone calibration, when configured, divides every H by the minimum-phase
response whose magnitude is `10^(c(f)/20)`, c interpolated linearly in Hz with
end values held. (SECS receives calibrated responses from REW; this is not part
of its chain.) The room target T(f), when configured, is the target file
interpolated the same way; without one T = 0. Bass boost and tilt stay in the
downstream target stage, as in v1.

### Position policy

SECS weights its listening position 5× and runs three steps on it alone. Both
ears are listening positions here, so the weights are equal (w_p = 1) and each
single-position step runs on every position and combines as stated where it
appears: the long-mode mask is the union, the phase-resolution score is the
worst position, the Schroeder decay pools all positions. With one position the
chain is SECS's exactly. The implementation also carries SECS's own policy
(listening position p0 with weight w, all other weights 1, the three steps on
p0 only) for the reference tests; it is not an option.

The 3.14.0 options add three steps that SECS 2R runs on its listening position
alone. Here the mode-decay candidates and the decay target pool every position
("Mode-decay cuts"), and the arrival report takes the position with the
largest absolute arrival ("Arrival alignment"). The total-phase sum of the
arrival alignment runs over the same positions as the excess-phase sum V (both
ears, ADR 0015 §2). Under SECS's policy all three use p0 only.

The lenient upper-limit basis (3.15.0) pools every position and every speaker
under both policies, as SECS 2R does; only its strict estimate uses p0 alone
under SECS's policy. The pair-phase report (3.15.0) is measured at each ear
separately.

### Shared numerical primitives

- **Smoothing** `S_b(X)`, b a scalar or one value per bin: `h_k = 2^(0.5/b_k)`,
  `lo_k = clip(floor((f_k/h_k)/Δ), 0, N/2)`, `hi_k = clip(ceil((f_k*h_k)/Δ), 0, N/2)`,
  then `hi_k = max(hi_k, lo_k+1)`; `S = (C[hi+1] − C[lo]) / (hi+1−lo)` with C the
  sequential float64 cumulative sum, C[0] = 0. Complex input: real and
  imaginary parts separately. It is not v1's primitive.
- **Variable resolution** `b(f) = 24*(6/24)^t`,
  `t = clip((log10(max(f,1e-3)) − log10 200)/(log10 2000 − log10 200), 0, 1)`:
  1/24 octave below 200 Hz, 1/6 octave above 2 kHz.
- **Minimum phase** `MP(A)`: `L = ln(max(A, 1e-8))`, `c = irfft_N(L)`, fold to
  `[c_0, 2c_1 … 2c_(N/2−1), c_(N/2), 0 …]`, `MP = exp(rfft_N(fold))`. (v1 uses a
  different floor.)
- **Peaking (RBJ)** `P(f; f0, Q, G)`: `A = 10^(G/40)`, `w0 = 2π*f0/fs`,
  `α = sin(w0)/(2Q)`, numerator `(1+αA, −2cos w0, 1−αA)`, denominator
  `(1+α/A, −2cos w0, 1−α/A)`, `z = exp(−j*2π*f/fs)`,
  `P = (b0 + b1*z + b2*z*z)/(a0 + a1*z + a2*z*z)`. A PEQ is the product of its
  bands in order, starting from 1.
- **HP4** `(s²/(s²+√2 s+1))²`, `s = j*f/fc`.
- **HP8** `HP8(f; f_c)` (3.15.0), the analog order-8 Butterworth high-pass, in
  this arithmetic order. Poles `p_i = −(cos θ_i + j*sin θ_i)` with
  `θ_i = (π*(2i − 7))/16`, i = 0…7. Starting from the coefficient list `[1]`,
  multiply by `(s − p_i)` for i = 0…7 in turn: the new list has one more entry,
  `new[k] += old[k]` and `new[k+1] −= p_i*old[k]` in complex arithmetic. Keep the
  real parts `a_0 … a_8` (highest power first, a_0 = 1). With
  `s = j*(f*(1/f_c))` (the reciprocal taken first): `den = (…((0*s + a_0)*s + a_1)…)*s + a_8`
  (Horner from zero), `num` = eight successive products `s*…*s` starting from 1,
  and `HP8 = num/den` by the division: if `|Re d| ≥ |Im d|`, `r = Im d/Re d`,
  `t = 1/(Re d + Im d*r)`, `(Re n + Im n*r)*t + j*(Im n − Re n*r)*t`; otherwise
  `r = Re d/Im d`, `t = 1/(Re d*r + Im d)`, `(Re n*r + Im n)*t + j*(Im n*r − Re n)*t`.
  `|HP8|` is −3 dB at f_c and −48 dB an octave below.
- **Low rate** `LR(X, n)`: `fl = rfftfreq(2n, 1/600)`;
  `X_l = interp(fl, f, Re X) + j*interp(fl, f, Im X)`;
  `X_l *= clip((285 − fl)/60, 0, 1)`; `x = irfft_(2n)(X_l)[:n]`.
- **Late peaks** `LP(xs, count)`: for each x, `k = first index with |x| > 0.1*max|x|`,
  zero x before `k+90`, add `|rfft_4096|²`; on `rfftfreq(4096, 1/600)` multiply
  the sum by the 20–160 Hz mask over the whole grid (0 outside, the sum inside)
  and take the local maxima of that masked array (`scipy.signal.find_peaks`
  without conditions). Because the bins outside the band are zero, the first
  bin at or above 20 Hz and the last bin at or below 160 Hz (159.96 Hz) are
  maxima whenever the sum falls away from, or rises toward, the band edge;
  searching only inside the band would miss them. Such an edge bin is an
  artifact of the masking, not a room mode, but it is kept: the MIMO guard's
  modes and the RC's long-mode list depend on it, and on the demo it decides
  two guard values. Sort by height descending (stable), keep `count`, return
  their frequencies.
- **Mode decay** `T60(x, fc, half)` at a rate r, 600 Hz unless stated: band
  `[max(fc−half, 1), min(fc+half, 0.45*r)]` (270 Hz at 600 Hz), order-2
  Butterworth band-pass SOS at r; prepend `int(2*r)` zeros (1200 at 600 Hz),
  filter the reversed signal and reverse again, square → e; from `s = argmax e`,
  the reversed cumulative sum EDC; none if `EDC_0 ≤ 0`;
  `D = 10*log10(max(EDC/EDC_0, 1e-30))`; i5 / i25 the first indices with
  D ≤ −5 / ≤ −25 (0 if none); none if `i25 ≤ i5+2`; least-squares slope of D
  over `t = (i5 … i25−1)/r`; `T60 = −60/slope` if the slope is negative, else
  none. Only the mode-decay target (3.14.0) uses another rate, the sample rate
  fs.
- Conventions where the chain uses them: inverse real FFTs discard the
  imaginary parts of the DC and Nyquist bins; `interp` holds end values;
  `geomspace` has exact end points; `gradient` is `numpy.gradient` with a
  coordinate array and first-order edges; `unwrap` uses period 2π; medians
  average the two middle values; `round(x, 1)` is Python's; Butterworth SOS and
  filtering follow `scipy.signal.butter(..., output='sos')` and `sosfilt`.

### Channel level

`P_i = Σ_p w_p |H_p|² / Σ_p w_p`.
`L_i = median over 300 ≤ f ≤ 3000 of (10*log10(P_i + 1e-30) − T(f))`.
SECS cuts every channel to the quietest: `g_i = min_j L_j − L_i` dB over the
measured speakers. With `room_tuning_level_match=false` every g_i is 0.
Impulcifer keeps v1's consistency check: with d_i the omni level minus the
median omni level, and e_i the aligned in-ear BRIR level (both ears' power
summed over 100–500 Hz, dB) minus its median, a speaker with
`|d_i − e_i| > 2 dB` gets g_i = 0, is left out of the minimum, and logs
`cli_room_tuning_level_inconsistent` with the signed difference to one decimal.
The correction filter itself never depends on g_i or on the other speakers.

### Correction band

`lo = room_tuning2_low`. `hi = room_tuning2_high` when numeric. Automatic:
`f_S = schroeder_freq` when set; otherwise, with `room_volume = V` set, SECS's
estimate: for every omni IR (position policy: all positions; SECS: the
listening position) and fc ∈ {500, 1000} Hz, filter the whole uncropped IR with
an order-4 Butterworth band-pass `[fc/√2, fc*√2]` (SOS), take the reversed
cumulative energy E, `D = 10*log10(E/(E_0+1e-30) + 1e-30)`, i5 / i25 the first
indices with D < −5 / < −25 (0 if none), and keep `3*(i25−i5)/fs` when
`i25 > i5 > 0`. `T60 = median`, `f_S = 2000*sqrt(T60/V)`. Then `hi = 500` when
there is no f_S or `f_S > 500`, else `max(f_S, 100)`.

**Upper-limit basis and transition** (3.15.0). The rule above is the strict
basis with multiplier 1. In general, with `m = room_tuning2_high_transition`:

- **Lenient value** ℓ, only when `room_tuning2_high_basis = lenient`, `V` is set
  and `schroeder_freq` is not. For each centre `c` of 100, 125, 160, 200, 250,
  315, 400, 500 Hz in this order: filter every omni IR (every position and every
  speaker, under both position policies) with an order-4 Butterworth band-pass
  `[c/2^(1/6), c*2^(1/6)]` (SOS, `2^(1/6)` computed once) and keep its decay
  `3*(i25−i5)/fs` exactly as the strict estimate does. When at least one decay is
  kept, `T_c = median` and `g_c = 2000*sqrt(T_c/V)`; the centre is a candidate when
  `g_c ≥ c`. ℓ is the **centre** c of the last candidate in this order (a later
  candidate replaces an earlier one; candidates need not be adjacent), and
  `T_ℓ` its T_c. No candidate, no ℓ.
- **Combination.** `v = max(f_S, ℓ)` when both exist, else whichever exists.
  `hi = 500` when there is no v (the multiplier is not applied), else
  `hi = clamp(v*m, 100, 500*m)`. With m = 1 and no ℓ this is the rule above bit
  for bit.
- With `schroeder_freq` set, f_S is that value and ℓ is not computed (the
  override is the Schroeder frequency); the multiplier still applies. Without
  `room_volume` and `schroeder_freq` there is no v: hi is 500 Hz and both options
  do nothing (`cli_room_tuning2_high_no_volume`, "Diagnostics").

`hi` then enters the band set, the design and every later step as before. SECS 2R
also has a basis from the agreement of three or more positions; it is not
reproduced.

**Band set** (3.13.0). `bands = merge([(lo, hi)] ++ extras)`: sort the pairs by
their lower edge and merge a pair whose lower edge is at or below the previous
pair's upper edge (touching counts) into it, the merged upper edge being the
larger. With no extras the set is `[(lo, hi)]`. Below, "the band" is the primary
pair `(lo, hi)` unless the text says "the band set". The phase-score grid is the
concatenation over the band set of `geomspace(max(lo_b, 20), hi_b, 1200)` (a pair
with `max(lo_b, 20) ≥ hi_b` contributes no points); with the primary pair alone it
is `geomspace(max(lo, 20), hi, 1200)` as before.

### Design curve

For each measured speaker. The channel trim does not enter the design (in SECS
it cancels): the "comb" response at position p is `comb_p = H_p` and L is the
speaker's own level L_i. P is the position-weighted power
`Σ_p w_p |H_p|² / Σ_p w_p` of the channel level.

With `room_tuning2_mode_decay` (3.14.0) the cut list D of "Mode-decay cuts"
below is found first, from the responses as they are. Then
`Dr = PEQ(f; D)` (1 when D is empty), and P in steps 1 to 3 becomes
`Σ_p w_p |comb_p*Dr|² / Σ_p w_p`, so S, S3 and the dip limit's E see the cut
responses. L, the rolloff f_r, the long-mode mask and the cut search itself keep
the power and the responses without Dr.

1. `S = 10*log10(S_b(f)(P) + 1e-30)`, `S3 = 10*log10(S_3(P) + 1e-30)`,
   `S = max(S, S3 − 3)` (narrow dips are filled by at most 3 dB).
2. `U = clip(T(max(f,1)) + L − S, −25, cap)` with `cap = max_boost`, or
   `min(2, max_boost)` above 16 kHz.
3. Dip limit (`room_tuning2_dip_limit`, 3.13.0): `E = 10*log10(S_1(P) + 1e-30)`
   (one-octave smoothing of the same power), `d = max(E − S, 0)`, `a = d` when
   `d ≤ 2`, else `2 + (d − 2)/2`, then `a = min(a, 6)`;
   `U = min(U, max(T(max(f,1)) + L − E + a, −25))`. A dip below its one-octave
   envelope is filled by at most 2 dB plus half of the rest, 6 dB in all,
   instead of up to the boost cap. Keep `U_u`, the curve this step would have
   left alone, through steps 4 to 6 for the report below.
4. Low-end protection (`room_tuning2_low_protect`, 3.13.0) with the rolloff
   `f_r` defined below, when it exists: `U = min(U, 0)` where `f < f_r`;
   `U = min(U, max_boost*log2(f/f_r))` where `f_r ≤ f < 2*f_r`. Without a
   rolloff this step does nothing.
5. Long-mode limit: `U = min(U, 3)` inside the long-mode mask and, with
   mode-decay cuts, at `f_m*2^(−1/24) ≤ f ≤ f_m*2^(1/24)` for the centre f_m of
   every cut (3.14.0).
6. Band fade over the band set: `ℓ = log2(max(f,1e-3))` and, for each pair
   `(lo_b, hi_b)` with `e_b = min(hi_b*√2, 0.99*fs/2)`,
   `ramp_b = clip((ℓ − log2(lo_b/√2))/0.5, 0, 1) * clip((log2 e_b − ℓ)/max(log2(e_b/hi_b), 1e-3), 0, 1)`;
   `U0 = U * max_b ramp_b`. With the primary pair alone this is the fade of
   3.12.0. U0 is the design curve.

**Rolloff** `f_r` (3.13.0). `D = 10*log10(S_3(P) + 1e-30)`, `ref = median of D
over 200 ≤ f ≤ 1000`, `thr = ref − 10`. Walk downward from `u = 200` Hz with
`D_u = D(200)` (D interpolated linearly in f, end values held) over every grid
frequency `l` with `20 ≤ l < 200` in descending order and finally the point
`l = 20` itself. With `D_l = D(l)`: if `D_l ≤ thr`, the rolloff is
`f_r = l + (u − l)*(thr − D_l)/(D_u − D_l)` when `D_u > thr`, else `f_r = u`, and
the walk stops; otherwise `u, D_u ← l, D_l`. No crossing down to 20 Hz means no
rolloff: the protection is inert for this speaker and `cli_room_tuning2_low_protect`
says so. P is the same weighted power as above (position policy applies), so
with one position the rolloff is SECS 2R's.

**Limited dips (report).** With the dip limit on, after step 6 applied to both
U and U_u: the bins with `d ≥ 4` and `U0_u − U0 ≥ 0.5`. Contiguous bins form one
dip, reported at its deepest bin as (f, d, a); deepest first; at most six.

Long-mode mask of one position's comb response X: `x = LR(X, 300)`; peaks
`LP([x], 8)` with `p ≤ 160` inside a pair of the band set (`lo ≤ p ≤ min(hi, 160)`
with the primary pair alone); `T60(x, p, 1.5)` for each, dropping
none and zero; fewer than two left → empty. With `r` their median, mark the bins
`p*2^(−1/24) ≤ f ≤ p*2^(1/24)` of every peak with `T60 ≥ max(0.3, 1.3*r)`.
SECS reports the marked peaks in its notes; Impulcifer lists them in the README.
SECS's "no boost at excess group-delay peaks" mask is off by default and is not
reproduced.

**Mode-decay cuts** (`room_tuning2_mode_decay`, 3.14.0). A long mode is a pole
pair; the cut is the peaking band that replaces the measured pole Q
`Q_m = π*f0*T_m/6.91` by the one of a target decay, so a mode is shortened
instead of only limited in boost.

- *Candidates.* For every position p in order (position policy: every
  position; SECS: p0), the long-mode peaks of that position's mask computation
  before its median filter: `x_p = LR(comb_p, 300)`, the peaks of `LP([x_p], 8)`
  with `p ≤ 160` inside a pair of the band set, each with `T60(x_p, p, 1.5)`,
  dropping none and zero.
- *Refinement* of a candidate on its own position's response X on the design
  grid: `a` the first index with `f_a ≥ p − 3`, `b` the first index with
  `f_b > p + 3`; none if `b ≤ a + 2`. `k = a + ` the first index of the largest
  |X| over `a ≤ k < b` (a NaN counts as larger than every number); none if
  `k = a` or `k = b − 1`. With `dB(z) = 20*log10(|z| + 1e-12)`, `l = dB(X_(k−1))`,
  `m = dB(X_k)`, `r = dB(X_(k+1))` and `c = l − 2m + r`: none unless c is finite,
  `c < 0`, `m > l` and `m > r`. `δ = 0.5*(l − r)/c`, `f_m = f_k + δ*(f_(k+1) − f_k)`,
  `T_m = T60(LR(X, 1200), f_m, 1.5)` at 600 Hz; none unless T_m is finite and
  positive.
- *Target decay* `T_t`: for every position (pooled; SECS: p0) `x = irfft_N(comb_p)`
  and `T60(x, fc, 0.115*fc)` at rate fs for fc = 200, 250, 315, 400, 500 Hz,
  dropping none; `T_t = max(median, 0.25)` s, or 0.25 s when none is left.
- *Merge.* Take the refined modes in candidate order (positions in order),
  sort them by frequency (stable), and walk them with `prev = −∞`: a mode with
  `f_m − prev ≤ 1.5` replaces the last kept mode when its T_m is larger,
  otherwise it is appended; every walked mode sets `prev = f_m`. Sort the kept
  modes by T_m descending (stable).
- *Cuts*, taking the kept modes in that order until four cuts exist. Height
  `η = interp(f_m, f, S) − interp(f_m, f, T) − L` with S the curve of step 1
  computed **without** Dr and T the values `T(max(f,1))` of step 2. The cut is none
  when any of f_m, T_m, T_t, η is not finite, `f_m ≤ 0`, `T_t ≤ 0` or
  `T_m ≤ 1.5*T_t`; otherwise `depth = min(12, 20*log10(T_m/T_t), max(η, 0) + 3)`
  (3 dB being the long-mode boost limit of step 5, which is all the design curve
  can lift back, so a deeper cut would leave a hole), none when `depth < 1`, and
  else the band `(f_m, 10^(−depth/40)*π*f_m*T_m/6.91, −depth)`, the product
  evaluated left to right. D is the list of cuts in this order.

The reported design curve (the fixtures' `design_db`) is
`U0 + 20*log10(|Dr| + 1e-12)`; every fit and the touch-up use U0 itself. With
the option on, Dr enters even when D is empty (it is then 1 at every bin). README
and log report T_t and each cut as (f_m, T_m, depth).

### PEQ fit

`Fit(g, c, n, lo=20, hi=500, boost, fmax)` fits n peaking bands to the dB curve c
on the log grid g. Every call uses a ring limit τ = 30 ms with
`Qring(f0, G) = π*f0*τ/1000 / 10^(G/40)`.

Greedy start, at most n times: `cur = 20*log10(|PEQ(g; bands)| + 1e-12)`;
`r = c − cur` inside `[lo, hi]`, 0 outside; k the first `argmax|r|`; stop when
`|r_k| < 0.5`; `G = clip(r_k, −25, boost)`; widen `i0 ≤ k ≤ i1` while the next
neighbour has `|r| ≥ |r_k|/2` and the same sign as r_k;
`Q = clip(g_k / max(g_i1 − g_i0, 0.02*g_k), 0.5, 15)`, then
`Q = max(min(Q, Qring(g_k, G)), 0.31)`; append `(g_k, Q, G)`. No band → empty
result.

Refinement over `(ln f0, ln Q, G)` per band. Bounds start at
`(ln 15, ln 0.3, −25)` … `(ln f_top, ln 20, boost)`, `f_top = fmax` if given, else
`max(2000, 1.2*hi)`. Each band then narrows from its greedy values (f0, Q, G):
`ln f0 ∈ [max(lower, ln(f0/1.2)), max(min(upper, ln(1.2 f0)), lower' + 1e-3)]`;
for `G > 0` the gain range is `[0, min(G+3, boost)]`, else its upper bound is
`min(G/2, −0.25)` (lower stays −25); the upper ln Q becomes
`ln(max(min(e^upper, Qring(f0/1.2, G_upper)), 0.31))`. The start point is the
greedy result clipped to `[lower + 1e-6, upper − 1e-6]`. Residual:
`ω*(20*log10(|Π_bands P(g; e^lnf, e^lnQ, G)| + 1e-12) − c)`, ω = 1 in `[lo, hi]`,
0.15 elsewhere. Minimize half its squared norm with the semantics of
`scipy.optimize.least_squares` (scipy 1.18.1): `method='trf'`, `jac='2-point'`
(default step), bounds above, `x_scale=1`, linear loss, `ftol = xtol = gtol = 1e-8`,
`tr_solver='exact'`, `max_nfev=150`. The iteration often stops at max_nfev, so
the trust-region path is part of the result: port `trf_bounds`, its helpers and
the bounded two-point difference from scipy (BSD-3, credited in
THIRD_PARTY_LICENSES). Output `(e^lnf, min(e^lnQ, Qring(e^lnf, G)), G)` per band,
in order.

A residual value that is not finite (the cascade is NaN or infinite at a grid
point) is replaced by `1e12` (3.13.0, always on; a finite cascade gives the same
bits as 3.12.0). When the solver fails outright (a non-finite start point or
bound) instead of stopping, the result is the greedy start.

**Reach** (`room_tuning2_bands`, zero mode only, 3.13.0). When an extra pair
overlaps a fit's `[lo, hi]`, the fit runs with the reach set
`R = merge([(lo, hi_p*√2)] ++ [(lo_b/√2, hi_b*√2) for each extra])`, hi_p the
primary pair's upper edge, dropping a pair with `lo ≥ hi`: "inside `[lo, hi]`"
above then means "inside `[lo, hi]` and inside a pair of R", for the greedy
residual r and for ω alike; each greedy band's `ln f0` bounds are intersected
with the pair of R that holds its f0; and the start point is clipped with the
margin `min(1e-6, (upper − lower)/4)` per coordinate instead of 1e-6. Without an
overlapping extra pair the fit is unchanged.

### Low-end protection in the fits

With a rolloff `f_r` (`room_tuning2_low_protect`, 3.13.0), three rules keep the
correction from boosting below the speaker's own rolloff.

- **Fit floor.** A Fit's lower limit becomes `max(lo_fit, f_r)`: `lo = max(20, f_r)`
  for the FIR-mode fits and `lo = max(15, lo/1.4, f_r)` for the zero-mode low fit.
- **Centre clamp** `Clamp(B, f_r)`: a band with `f0 < f_r` gets `G = min(G, 0)`.
- **Realized-response limit** `Limit(B, X, f_r, o)`: X is the fixed response the
  PEQ multiplies (unity, or the FIR), o the outcome of an earlier call on the
  same list (the reduced band indices and the number of protective cuts appended
  at its end; empty at first). Grid: the n bins with `f < f_r`.
  `dB(z) = 20*log10(max(|z|, 1e-30))`, +∞ when z is not finite;
  `excess_i = dB(PEQ(B; f_i)*X_i) − 0.5`.
  1. Reduction, at most `4*|B| + 8` rounds. Eligible bins: `f_i ≥ 10`, not
     excluded, and some band with `G > 0` has `dB(P_band(f_i)) > 0.05`. The
     worst bin is the eligible one with the largest `excess_i > 0`; none ends
     the rounds. The candidate is the band with `G > 0` whose own
     `dB(P_band(f_i))` is the largest and `> 0.05`; none ends the rounds. Set
     its G to 0: if `excess_i > 0` still holds, restore G, exclude the bin and
     start the next round. Otherwise bisect 40 times with `(lo, hi) = (0, G)`:
     `mid = (lo + hi)/2`, `G ← mid`; if `excess_i ≤ 0` then `lo = mid` else
     `hi = mid`; finally `G = lo`, and the band is recorded as reduced.
  2. Protective cuts, while the cuts appended so far (o's and this call's)
     number fewer than four: the worst bin over all `f_i ≥ 10` (no exclusion)
     with `excess_i > 0`; none, or a non-finite excess, ends the call; append
     the band `(f_i, 1.4, −(excess_i + 0.1))`.
  3. Deepening, at most eight times: the worst bin as in step 2; none or
     non-finite stops. Among the appended cuts take the one with the largest
     finite attenuation `−dB(P_cut(f_i))` that is `≥ 1`; none stops. With
     `rel = attenuation/(−G_cut)`, `G_cut −= min(excess_i/rel, 12)`.

  `Limited(B, X, f_r)` is true when no bin with `10 ≤ f < f_r` has `excess > 0`.
- **Where.** FIR modes: after the first PEQ, `Clamp(B1, f_r)` then
  `Limit(B1, 1, f_r, ∅)`; after the second PEQ, `Clamp(B2, f_r)` then
  `Limit(B2, 1, f_r, ∅)` with outcome o2; after the FIR, `Limit(B2, F, f_r, o2)`
  on the realized FIR response F, and `Limited(B2, F, f_r)` is reported (with
  mode-decay cuts the list is `D ++ B2`, step 8 of "FIR modes"). Zero
  mode: `Clamp` on the combined list, no `Limit`. The touch-up clamp and the
  DC correction of "FIR modes" also depend on `f_r`.

### IIR-only mode (`zero`)

`g = geomspace(15, 20000, 900)`, `c = interp(g, f, U0)`.
`B_lo = Fit(g, c·[g ≤ 500], 16, lo = max(15, lo/1.4, f_r), hi = 400)`;
`rest = c − 20*log10(|PEQ(g; B_lo)| + 1e-12)`;
`B_hi = Fit(g, rest·[g ≥ 300], 16, lo = 400, hi = min(20000, hi_last))`, hi_last
the upper edge of the last pair of the band set (hi with the primary pair
alone); both fits follow the reach rule; then `Clamp(B_lo ++ B_hi, f_r)`.
With mode-decay cuts the list is `D ++ B_lo ++ B_hi` (D first, after the clamp
of the other two; 3.14.0). `F = PEQ(f; D ++ B_lo ++ B_hi)` (no D without the
option), no FIR, no lift, phase strength 0 and no phase
resolution (SECS reports a one-tap unit FIR and its default resolution 6;
both mean "none"). (`·[cond]` keeps
the value where the condition holds and puts 0 elsewhere.)

### FIR modes

Let `g = geomspace(15, 20000, 700)`, `f_F = 1.5*fs/taps`,
`ramp(f) = clip((f − f_F/2)/(f_F/2), 0, 1)`, `f_e = hi*√2`, λ = lift in seconds.

1. **First PEQ.** `B1 = Fit(g, interp(g, f, U0), 16, lo = max(20, f_r), fmax = hi)`,
   then `Clamp(B1, f_r)` and `Limit(B1, 1, f_r, ∅)` with a rolloff; `P1 = PEQ(f; B1)`,
   `U1 = (U0 − 20*log10(|P1| + 1e-12)) * ramp`; `M = MP(10^(U1/20))`.
2. **Excess phase common to the positions.** For each position:
   `R = comb_p*P1*M`, or `((comb_p*Dr)*P1)*M` with mode-decay cuts (3.14.0);
   `t = argmax|irfft_N(R)|/fs`; `R *= exp(+j*2π*f*t)`;
   `E = R/(MP(sqrt(S_b(f)(|R|²)) + 1e-12) + 1e-30)`; `V += w_p*E/(|E| + 1e-30)`.
   With the arrival alignment also `V_T += w_p*R/(|R| + 1e-30)` (the shifted R
   itself, not E).
   `V /= Σw_p`, `V_T /= Σw_p`; `φ = unwrap(angle(nan_to_num(S_β(V))))`.
3. **Delay budget.** `γ = clip((log2 f_e − log2 max(f,1e-3))/0.5, 0, 1)`, and
   `γ = clip(f/15, 0, 1)` below 15 Hz. With extra pairs,
   `γ = max(γ, max_b clip((ℓ − log2(lo_b/√2))/0.5, 0, 1) * clip((log2(hi_b*√2) − ℓ)/0.5, 0, 1))`
   over every pair of the band set, the primary included.
   `τ = −gradient(φ, 2π*max(f, Δ))`, non-finite values set to 0, `τ = S_β(τ)`;
   `x = (τ − median(τ over 3–6 kHz)) * γ`. The arrival alignment changes x where
   its weight κ is not 0 ("Arrival alignment" below).
4. **Realize(s, M′):** `adv = clip(x, −0.005, λ*s)`, with the arrival alignment
   the bound of "Arrival alignment", and with `room_tuning2_hf_phase` the unwind
   of "High-frequency phase" applied to adv;
   `ψ = −2π*cumsum(λ − adv)*Δ`, `h = irfft_N(M′*exp(jψ))[:taps]`, the last
   `K = int(0.1*taps)` samples multiplied by `0.5*(1+cos(π*k/K))`. With a
   rolloff, DC correction: `x_dc = Σ_n h[n] − 1`; when `taps > 2`, x_dc is finite
   and `x_dc > 10^(0.5/20) − 1`, then `h[n] −= x_dc*w[n]/Σw` with
   `w[n] = 0.5*(1 − cos(2π*n/(taps − 1)))`. `F = rfft_N(h)`; error
   `20*log10(|F|+1e-12) − 20*log10(|M′|+1e-12)` over `max(20, f_F) ≤ f ≤ f_e` or
   inside an extra pair `lo_b ≤ f ≤ min(hi_b*√2, 0.99*fs/2)`; return h, F, its
   RMS and maximum absolute value.
5. **Strength.** `(h, F, rms0, max0) = Realize(0, M)`, `s* = 0`. For s in
   0.9, 0.7, 0.5, 0.3 take the first Realize(s, M) with
   `rms ≤ max(0.5, rms0+0.3)` and `max ≤ max(2, max0+1)`; s* = s. s* is the
   reported phase strength.
6. **Second PEQ.** `B2 = Fit(g, interp(g, f, U0 − 20*log10(|F|+1e-12)), 16, lo = max(20, f_r), fmax = hi)`,
   then `Clamp(B2, f_r)` and `Limit(B2, 1, f_r, ∅)` with a rolloff (outcome o2);
   `P2 = PEQ(f; B2)`.
7. **Broad touch-up**, at most two rounds. ρ: bins with `f ≥ 20` inside a pair
   of the band set (`max(lo,20) ≤ f ≤ hi` with the primary pair alone). `err(F′)`:
   with `e = 10*log10(S_24(|F′*P2|²) + 1e-30) − U0` on ρ, `sqrt(mean((e − median e)²))`.
   Round: `r = ρ·(U0 − 20*log10(|F*P2| + 1e-12))`; `ζ = S_3(r)`, then with a
   rolloff `ζ = min(ζ, 0)` where `f < f_r`; `ζ = ζ*ramp*ρ`;
   `M2 = MP(|M|*10^(ζ/20))`; `(h2, F2) = Realize(s*, M2)`; stop if
   `err(F2) ≥ err(F)`, else `h, F, M ← h2, F2, M2`.
8. The correction is `F_total = F*P2`: FIR h and PEQ B2. With mode-decay cuts
   (3.14.0) it is `(F*P2)*Dr` and the PEQ list is `D ++ B2`. With a rolloff, on
   the candidate the phase resolution keeps: `Limit(L, F, f_r, o2)` on the final F
   with `L = B2`, or `L = D ++ B2` and o2's reduced band indices raised by |D|;
   `Limited(L, F, f_r)` is reported, and then `F_total = F*PEQ(f; L)` with the
   limited list.

**Phase resolution (linear, x ms).** Run steps 1–7 and the first sentence of
step 8 with β = 24 and with β = 6. Score each by `GD − median(GD)`'s maximum,
where `GD = GroupDelay(comb_p*F_total)` on the phase-score grid of the band set
and the position policy takes the worst position. Keep the lower score, β = 24 on
a tie, then run the rest of step 8 on the kept candidate. (3.13.0 ran the
rolloff Limit on both candidates before scoring; SECS 2R scores first, and
3.14.0 follows it. Without a rolloff, and in `mixed` and `long`, which have one
candidate, nothing changes.)
`GroupDelay(X)`: `t = argmax|irfft_N(X)|/fs`, `Xs = S_24(X*exp(j*2π*f*t))`,
`c = interp(grid, f, Re Xs) + j*interp(grid, f, Im Xs)`,
`GD = −gradient(unwrap(angle(c)), 2π*grid)*1000` ms.

**Arrival alignment** (`room_tuning2_lf_align`, FIR modes, 3.14.0). Below about
200 Hz the FIR aligns the speaker's *total* group delay, not only its excess
delay, to its 3–6 kHz arrival, so the low end arrives with the high end. Below
the speaker's own rolloff the target keeps the rolloff's minimum-phase delay, so
the high-pass is not made linear-phase, and the pre-ringing the pull costs is
bounded per frequency. `D_τ(Z)` below means
`S_3(−gradient(unwrap(angle(nan_to_num(Z))), 2π*max(f, Δ)))` with non-finite
values set to 0 before the smoothing (the derivative of step 3).

- *Weight* κ, once per speaker after the design curve. `f_lin = max(1.5*f_r, lo)`
  with f_r the rolloff of "Design curve", computed whether or not
  `room_tuning2_low_protect` is on; `f_lin = lo` without a rolloff. `w(f) = 0`
  when `f_lin ≥ 200` or `f ≤ 0`; otherwise, with
  `a = clip(2*log2(f/f_lin) + 1, 0, 1)` and `b = clip(1 − 2*log2(f/200), 0, 1)`,
  `w(f) = 0.5*(1 − cos(π*a)) * 0.5 * (1 − cos(π*b))` evaluated left to right
  (1 from f_lin to 200 Hz, half-octave raised-cosine edges below f_lin and above
  200 Hz). `κ_raw = 0` at the bins of the long-mode mask and, with low-end
  protection and a rolloff, at the bins with `f < f_r`; elsewhere `w(f)`.
  `κ = clip(S_6(κ_raw), 0, 1)`.
- *Target delay* τ_T, once per speaker. `Y = MP(10^((S + U0)/20))` with S the
  step-1 curve (after the mode-decay cuts when they are on); `τ_Y = D_τ(Y)`;
  `τ_lin = interp(f_lin, f, τ_Y)`; `τ_T = max(τ_Y − τ_lin, 0)` where `f < f_lin`,
  else 0.
- *Per phase-resolution candidate*, after step 3. `T = S_β(V_T)`; `τ_A = D_τ(T)`;
  `r_A = median(τ_A over 3–6 kHz)`; `e = (τ_A − r_A) − τ_T`, but NaN at a bin
  where a real or imaginary part of V_T or T is not finite. At each bin
  `x = γ*((1 − κ)*(τ − r) + κ*e)` when e, κ and this value are finite, else the
  step-3 value `(τ − r)*γ` (τ and r the step-3 delay and its median).
- *Bound in Realize(s).* `adv = clip(x, −0.005, (1 − κ)*λ*s + κ*min(λ*s, 1.5/f))`,
  the bound evaluated left to right, for `f > 0`; `clip(x, −0.005, λ*s)` at
  f = 0. Where κ = 1 a bin is pulled forward by at most 1.5 periods (12 ms at
  125 Hz).
- *Report.* f_lin, s*, `limited` and the arrival. `limited` is true when
  `f_lin ≥ 200`, `s* = 0`, or a bin with `κ ≥ 0.5` has `x − adv > 0.001`, adv being
  the bound at s* without the high-frequency unwind; in `mixed` the 8 ms lift
  usually limits it. Arrival, after step 8 of the kept candidate: for each
  position `τ_p = D_τ(comb_p*F_total)` and
  `a_p = 1000*(median_A − median_B)` ms, the medians over the finite τ_p in
  `max(f_lin, 40) ≤ f ≤ 150` (A) and `3000 ≤ f ≤ 6000` (B); none when either set
  is empty. The reported arrival is the a_p with the largest absolute value (the
  first on a tie; none when every a_p is none).
- Without the option none of this runs and steps 2 to 5 are those of 3.13.0.

**High-frequency phase** (`room_tuning2_hf_phase`, FIR modes, 3.14.0). Above the
band γ is 0, so adv is 0 and the FIR phase is the lift delay `−2π*f*λ` plus the
constant `ρ = 2π*Δ*(Σ_k adv_k − λ)`: the cumulative sum counts the lift once more
at bin 0, and Σ adv depends on the speaker's excess delay and strength, so every
speaker carries its own rotation above the band. The option unwinds it over three
octaves above the band, always by adding delay there (removing delay would move
energy ahead of the first arrival).

- *Range* per speaker: `ν_1 = hi_last*√2`, hi_last the upper edge of the last
  pair of the band set (hi with the primary pair alone), and
  `ν_2 = min(8*ν_1, 0.45*fs)`. When `ν_2 < 2*ν_1` nothing is unwound for that
  speaker and it is reported as having no range. Otherwise, with
  `L = ln(ν_2/ν_1)` computed once, `x_k = ln(f_k/ν_1)/L` and
  `w_k = 0.5*(1 − cos(2π*x_k))` (the product `2π*x_k` taken after the division)
  for `ν_1 ≤ f_k ≤ ν_2`, 0 elsewhere, and `W = Σ_k w_k` summed in bin order.
- *In every Realize(s)*, the strength ladder and the touch-up alike, after adv:
  `A = Σ_k adv_k` in bin order, `ρ = 2π*Δ*(A − λ)` (left to right),
  `u = ρ mod 2π` in [0, 2π) (Euclidean remainder), `c = u/(2π*Δ)`. For
  `ν_1 ≤ f_k ≤ ν_2`: `q = adv_k − c*w_k/W` and `adv_k = clip(q, −0.005, λ)` (λ,
  not λ*s); the realization is `limited` when a clip changed some q. ψ then uses
  these adv.
- *Report*: the rotation `θ = u − 2π` when `u > π`, else u, in degrees (so in
  (−180°, 180°]), of the Realize call at s* (the touch-up does not change it),
  and `limited`; or "no range".
- Without the option, or with no range, Realize is that of 3.13.0 (with the
  arrival bound when that option is on).

### MIMO supports

Run after the RC, on the aligned in-ear BRIRs before any tuning. Positions are
the left and right ear, equally weighted. Inputs are the measured speakers (they
have an RC), in speaker order; every speaker with a BRIR may support.

- **Long spectra.** As the RC window but 2 s long with a 10% taper:
  `w = h[a : a+2*fs]`, last `int(0.1*len(w))` samples half-Hann tapered;
  `B = rfft_N(w)*exp(−j*2π*f*(a−b)/fs)`, b the earliest left-ear onset over all
  speakers (any common b gives the same supports).
- **Input high-pass** (3.15.0). With `room_tuning2_input_hp = f_c`, every long
  spectrum, of every speaker at both ears, is multiplied by `HP8(f; f_c)` before
  anything below uses it, so the support bands, the input x, the paths and the
  guard all see the cut, as the supports will play it (SECS 2R designs its MIMO
  on responses that include the cut). `B` below means that product. The strength
  ratio's denominator `||LR(F_total,i, n)||²` does not contain the cut.
- **Support bands.** For each speaker: `D = 10*log10(S_3(mean_e |B_e|²) + 1e-30)`,
  `ref = median D over 200–1000 Hz`, `start = min(200, Fsiso)`. Walking
  `geomspace(start, 15, 200)` (D interpolated), `low` is the first point below
  `ref − 10` (15 if none), raised to at least 50; walking
  `geomspace(start, Fsiso, 200)`, `high` is the first point below `ref − 10`
  (Fsiso if none). The band is `(round(low,1), round(high,1))` if
  `low < 0.8*min(high, Fsiso)`, else the speaker does not support. A configured
  `room_tuning2_mimo_low` raises low to at least itself and drops the band when
  that low is not below `0.8*high`.
- **Paths at 600 Hz.** `n = 720`. Input `x_e = LR(B_e,i * 10^(g_i/20) * F_total,i, n)`;
  support path `G_e,j = B_e,j * HP4(f; low_j)`, `γ_e,j = LR(G_e,j, n)`;
  `ℓ = firwin(31, Fsiso, fs=600)` (Hamming, unit DC gain). Candidates C for input
  i: the supporting speakers except i, R = |C|.
- **Least squares.** Per ear: `k_e = first index with |x_e| > 0.1*max|x_e|`
  (0 if none). The early window is `E = room_tuning2_mimo_early` ms, or
  `e = max(round(E*600/1000), 3)` samples at 600 Hz, rounded half away from zero
  (60 ms → 36, 30 ms → 18, 20 ms → 12, 7.5 ms → 5, 5 ms → 3; before 3.16.0 e was
  always 36). Late window `L_e[t] = 1` for `t ≥ k_e + e`, else 0 (all 0 when
  `k_e + e ≥ n`). For each
  candidate `c_e,j = (γ_e,j ⊛ ℓ)[:n]` and the n × 180 convolution matrix
  `C(c)[t, k] = c[t−k]` (t ≥ k). Stack `A_e = [C(c_e,1) … C(c_e,R)]`. Rows: the
  late blocks `L_e·A_e` for left then right, then the early blocks
  `√10·(1−L_e)·A_e`; right side `−[L_left·x_left; L_right·x_right; 0; 0]`.
  Solve `(AᵀA + λI) u = Aᵀb`. The solver is free as long as it solves this
  system: the normal matrix has Toeplitz-like blocks that may be built directly,
  and any accurate symmetric factorization may be used.
- **Strength by bisection.** Split u into R blocks of 180 taps; support FIRs
  `s_j = ℓ ⊛ u_j` (210 taps); `ratio = Σ_j ||s_j||² / max(||LR(F_total,i, n)||², 1e-30)`.
  With `σ = mean(diag AᵀA)`, start `lo = −8`, `hi = 4` (log10 of λ/σ) and the
  solution at hi; 18 times take `mid = (lo+hi)/2`; if `ratio(σ*10^mid) > 10^(−1.2)`
  set lo = mid, else set hi = mid and keep that solution.
- **Guard.** Try scales 1, then −3, −6, −9, −12 dB. With
  `y_e = x_e + Σ_j (γ_e,j ⊛ scale*s_j)[:n]`, accept the first scale whose band
  change and tail change are both at most 1 dB; none accepted → this input has
  no supports (`cli_room_tuning2_mimo_off`).
  *Band change:* on `rfftfreq(1440, 1/600)`, bands `[e_m, e_(m+1))` between
  consecutive edges `e = 20*2^a`, a the elements of
  `numpy.arange(0, log2(Fsiso/20) + 1e-9, 1/3)` (20–127 Hz for 150 Hz), plus `[p − 1.5, p + 1.5)` for each p in `LP({x_e}, 6)`. The guard has its
  own late window `W_e[t] = 1` for `t ≥ k_e + 36`, else 0; it stays at 60 ms
  whatever `room_tuning2_mimo_early` is. Sum the band energy of
  `|rfft_1440(W_e*x_e)|²` (before) and `|rfft_1440(W_e*y_e)|²` (after) over both
  ears; the change is the largest `10*log10((after + 1e-30)/before)` over bands
  with energy before (−99 if none).
  *Tail change:* modes = sorted set of `round(p, 1)` over `LP({x_e}, 6)` and
  `LP({y_e}, 6)`. For each mode, order-2 Butterworth band-pass
  `[max(p−1.5, 1), p+1.5]` at 600 Hz; a = Σ_e Σ_(t ≥ k_e+180) of the filtered
  x_e squared, b the same for y_e (same k_e; the 300 ms start does not follow
  `room_tuning2_mimo_early` either). Over modes with `a > 0` and
  `a ≥ 0.01*max a`, the largest `10*log10((b + 1e-30)/a)` (−99 if none).
- **Ear guard** (`room_tuning2_mimo_ear_guard`, 3.16.0). Off, both changes
  compare energies summed over the two ears, as above, so a support that helps
  one ear more than it hurts the other passes. On, each ear is judged on its own
  and the worse ear decides. With
  `c(a, b) = 10*log10((b + 1e-30)/(a + 1e-30))` when `a > 0`, `+99` when `a = 0`
  and `b > 0`, and no value when both are 0 (the floor is on both sides here,
  unlike the summed form; a support that puts energy where an ear had none is a
  violation, an ear with none before and after says nothing):
  *Band change:* with `a_e,m` and `b_e,m` ear e's band-m energy before and after
  (each ear's own sum over the band's bins, same bands and windows as above),
  the change is the largest of −99 and every `c(a_e,m, b_e,m)` over ears and
  bands. Scan ears in order (left, then right) and, within an ear, the bands in
  the order above, starting from −99; only a strictly larger value replaces the
  current one (this decides which ear and band are recorded on a tie).
  *Tail change:* the modes, filters and starts are as above. A mode is used when
  its energy summed over the ears, `a = Σ_e a_e`, satisfies `a > 0` and
  `a ≥ 0.01*max a` (the same selection as off). Its value is the largest of −99
  and `c(a_e, b_e)` over the ears (left first, strictly larger replaces), and the
  change is the largest of −99 and the used modes' values, scanned in ascending
  frequency (strictly larger replaces).
  The scales, the order of trials and the 1 dB limits do not change. For the
  diagnostics the design keeps, for the last scale the guard rejected (none if
  the first scale passed), which ear set the band change and the band
  `[lo, hi)`, when that change was above 1 dB, and which ear set the tail change
  and the mode's frequency, when that change was above 1 dB, each with its value
  in dB. Off, none of this is kept.
- **Result.** `s_ij = scale*s_j`, level `10*log10(max(ratio*scale², 1e-30))` dB,
  logged per input as `cli_room_tuning2_mimo`.

SECS realizes these supports as IIR chains fitted to the FIR result (its
low-latency DSP cannot run long FIRs); that fit dominated its run time. The
BRIR has no tap or latency limit, so the FIR supports are used directly. SECS's
three-position minimum does not apply either: it exists because a loudspeaker
room must be sampled to generalize, while the BRIR is fixed at the ears.

### Applying to the BRIR

`D_s = round(lift*fs/1000)` (0 for `zero`). For measured speaker i, ear e:
`f_i = irfft_N(F_total,i)`; for each support
`q_ij = irfft_N(HP4(f; low_j) * S_ij(f) * clip((285 − f)/60, 0, 1))` with
`S_ij(f) = Σ_n s_ij[n]*exp(−j*2π*f*n/600)`. The tuned response is the first
`len(BRIR_i,e) + D_s` samples of the linear convolution
`10^(g_i/20)*(BRIR_i,e ⊛ f_i) + Σ_j BRIR_j,e ⊛ q_ij` (all BRIR_j,e untuned), with
the last 5 ms faded by a falling half-Hann. Unmeasured speakers are only shifted
by D_s. The frequency-domain taper reproduces the band limit the design saw;
its small non-causal part wraps to the end of q_ij and falls outside the kept
samples.

**Input high-pass** (`room_tuning2_input_hp = f_c`, 3.15.0). It is the last
operation of the stage and comes after every diagnostic of "Diagnostics" and the
pair-phase report have been measured, so they read the same with the cut on or
off. With `hp = irfft_N(HP8(f; f_c))`, every speaker's response r at each ear,
measured or not and in every mode, becomes the first `len(r)` samples of the
linear convolution `r ⊛ hp`, the last 5 ms faded by a falling half-Hann. Without
ear-position measurements the RC and MIMO do not run (`cli_room_tuning_no_data`),
D_s = 0, and the cut still applies to every BRIR. Every speaker passes the same
filter, so the phase between speakers above the cut is unchanged and only the
drive below it falls; the bass arrives later by the cut's group delay. As in SECS
2R the RC never sees the cut (multiplied into the measurement it would read as a
deficit to boost), while the MIMO design does ("MIMO supports"). The virtual
bass stage runs later and its added bass does not pass this cut.

### Pair phase (report, 3.15.0)

Always on in this mode; it changes no output. It reproduces SECS 2R's check of the
corrected low-frequency phase between main channels, made per ear here (ADR 0015
§2). The omni spectra cannot carry the phase between speakers: each sits on its
own onset, and the files have unrelated latencies. The aligned in-ear BRIRs share
one time base, so the check uses their long spectra `B_e,i` ("MIMO supports",
without the input high-pass), computed for this purpose whether or not MIMO is on.

For every speaker i with a correction filter, in speaker order, and each ear e,
`R_e,i = B_e,i * 10^(g_i/20) * F_total,i` at the grid bins with `40 ≤ f_k ≤ 200`:
the RC only, no supports and no cut (the common lift cancels in a pair). With
fewer than two such speakers nothing is checked.

- **Bands.** Centres 50, 63, 80, 100, 125, 160 Hz. Edges `E_0 = 40`,
  `E_m = sqrt(c_(m−1)*c_m)` for m = 1…5, `E_6 = 200`; band m holds the bins with
  `E_m ≤ f < E_(m+1)`, and the last band also `f = 200`. A band without bins is
  omitted.
- **One band of a pair (a, b)**, sums over its bins in bin order starting from
  zero: `X = Σ R_a*conj(R_b)`; `φ = atan2(Im X, Re X)*57.29577951308232` (the
  f64 nearest 180/π, as Rust's `to_degrees`), and φ ≤ −180 becomes 180;
  `num = Σ |R_a + R_b|²` (re² + im²); `den = Σ (|R_a| + |R_b|)²` (|·| the hypot,
  the square a product). The band is omitted when φ, num or den is not finite.
  Otherwise `loss = 0` when den = 0, else `10*log10(num/den)`, then
  `loss = max(loss, −30)`. In phase the loss is 0 dB, at 90° −3 dB, at 120° −6 dB.
- **Report.** A pair is reported when some band at either ear has `loss ≤ −6`.
  Its record lists, per ear, those bands as `(E_m, E_(m+1), φ, loss)`; its worst
  value is the smallest such loss over both ears. Reported pairs are sorted by
  worst value (total order), then by the first speaker's order, then the
  second's, and at most six are kept.

The cancellation happens only when two speakers play the same signal, and the
check cannot tell which of the two is wrong, so it is a note, not a warning.

### Diagnostics

Log `cli_room_tuning2` once with mode, latency (ms), lo and hi (Hz, rounded).
v1's geometry check (`cli_room_tuning_mismatch`), representativeness
(`cli_room_tuning_weak`), pre-echo and the information-only LF EDT and median
excess group delay apply unchanged to the v2 result (with MIMO included). The
pre-echo warning uses its own key, `cli_room_tuning2_preecho`, because the cure
is a lower-latency mode rather than a shorter delay. Per input with MIMO log
`cli_room_tuning2_mimo` (speaker, number of supports, level in dB to one
decimal) or `cli_room_tuning2_mimo_off`. The README section lists mode, latency, band
and its source, per speaker points, level, trim and source, PEQ band count,
phase strength and resolution, long modes, representativeness, pre-echo,
EDT and excess group delay before/after, and with MIMO each input's supports,
level and guard scale.

With the 3.13.0 options: per speaker `cli_room_tuning2_low_protect` (speaker,
rolloff in Hz to one decimal or `none`, reduced band count, cut count, limited as
`true`/`false`) when `room_tuning2_low_protect` is on; `cli_room_tuning2_dip_limit`
(speaker, the number of limited dips, and the deepest as Hz, depth and fill to
one decimal) when `room_tuning2_dip_limit` is on and a dip was limited;
`cli_room_tuning2_bands` once (the merged band set as `lo-hi` pairs) when
`room_tuning2_bands` is set. The README lists the same under each speaker.

With the 3.14.0 options, per speaker:

- `cli_room_tuning2_lf_align` (FIR modes, `room_tuning2_lf_align` on): speaker,
  f_lin in Hz to one decimal, phase strength s*, arrival in ms to one decimal or
  `none`, limited as `true`/`false`.
- `cli_room_tuning2_mode_decay` (`room_tuning2_mode_decay` on, at least one
  cut): speaker, T_t in s to two decimals, the cut count, and the cuts as
  `<f_m> Hz <T_m> s -<depth> dB` (one, two and one decimals) joined by `, `;
  `cli_room_tuning2_mode_decay_none` (speaker, T_t) when no mode needed a cut.
- `cli_room_tuning2_hf_phase` (FIR modes, `room_tuning2_hf_phase` on): speaker,
  rotation in degrees to one decimal, limited as `true`/`false`;
  `cli_room_tuning2_hf_phase_none` (speaker, ν_1 and ν_2 in Hz rounded) when the
  range is less than an octave.

`cli_room_tuning2_zero_inert` once in `zero` mode when `room_tuning2_lf_align`
or `room_tuning2_hf_phase` is on (the option names, comma-separated). The README
lists the same under each speaker.

With the 3.15.0 options and report, once per run unless stated:

- `cli_room_tuning2_high` when the band is automatic and the basis is `lenient`
  or the multiplier above 1: basis, multiplier, f_S in Hz rounded (the
  `schroeder_freq` value when set) or `none`, ℓ in Hz and T_ℓ in s to two
  decimals or `none`, and hi in Hz rounded.
  `cli_room_tuning2_high_no_volume` (warning) in its place when neither
  `room_volume` nor `schroeder_freq` is set: hi stays 500 Hz and the options do
  nothing.
- `cli_room_tuning2_input_hp` when `room_tuning2_input_hp` is on: f_c in Hz to
  one decimal.
- `cli_room_tuning2_pair_phase` for each reported pair and each ear with
  affected bands, in report order (left ear first): the two speakers, the ear
  (`left` or `right`) and the spans. Consecutive affected bands form one span
  from the first band's lower edge to the last band's upper edge, written
  `<lo>-<hi> Hz <|φ|>° <loss> dB` with the edges and |φ| rounded and the loss to
  one decimal; φ and loss come from the span's band with the smallest loss (the
  first one on a tie). Spans are joined by `, `.
  `cli_room_tuning2_pair_phase_hint` once when a pair is reported in a FIR mode
  with `room_tuning2_lf_align` off (the arrival alignment brings the speakers'
  bass phase closer).

The README lists the upper-limit basis with the band, the cut with the mode,
and the pair-phase records in a section of their own.

With the 3.16.0 options, only when `room_tuning2_mimo` is on:

- `cli_room_tuning2_mimo_early` once when `room_tuning2_mimo_early` is not 60:
  E in ms to one decimal.
- With `room_tuning2_mimo_ear_guard` on, per input whose guard rejected at least
  one scale, after that input's `cli_room_tuning2_mimo` or
  `cli_room_tuning2_mimo_off` line and for the last rejected scale:
  `cli_room_tuning2_mimo_ear_band` (speaker, the rejected scale in dB as an
  integer, the ear `left` or `right`, lo and hi in Hz to one decimal, the change
  in dB to one decimal) when the band change set it, and
  `cli_room_tuning2_mimo_ear_tail` (speaker, the rejected scale, the ear, the
  mode in Hz to one decimal, the change in dB to one decimal) when the tail
  change set it. Both lines when both did.

The README lists the early window and the ear guard with the MIMO settings, and
the same ear records under each input.

### Reference acceptance

The port is gated like the 2.x migration: `tests/migration/export_goldens_secs2.py`
runs SECS 2 on fixed inputs and freezes every function and stage boundary as an
`s2_*` fixture (primitives, every PEQ fit with its full trust-region trace,
each correction run's intermediate spectra and FIR realizations, MIMO paths,
normal equations, bisection, guard and supports). `tests/migration/README-secs2.md`
documents the families, the encoding and the measured budgets. The end-to-end
references below sit on top of them.

The oracle runs with NumPy's SIMD dispatch limited to the X86-64-v2 baseline, so
its `log10`/`exp` are the C library's like Rust's. That matters: SECS 2 itself,
on the same data, changes its corrections by up to 2.66 dB, and 7–9 of 61
channels by more than 1 dB, when only the last bits of some operations change
the way another computer changes them (NumPy's AVX-512 kernels, OpenBLAS kernels
of older CPUs, LAPACK's other SVD driver): its PEQ refinement usually stops at
the evaluation cap and its path is determined only for the first 1–15
evaluations. Equivalence is therefore stage by stage on the oracle's own inputs
(fit traces up to the oracle's own horizon), and end to end within the oracle's
own spread across computers (`tests/migration/README-secs2.md`, "SECS against
itself").

MIMO follows the same split. Fed the oracle's own RC outputs (`x` per ear and
the direct correction energy), the paths, normal equations, bisection, guard
and supports reproduce it to floating-point noise (supports within 6e-13
relative). Two guard values (the first tail change of BL and FC in the
`mixed`/100 Hz/40 Hz setting) first disagreed: the port read "the sum masked
to 20–160 Hz" as a search restricted to that band, while the oracle multiplies
the whole grid by the mask, so its 159.96 Hz band-edge bin is a peak (see
"Late peaks" above, now stated explicitly). With the edge bin, the
oracle's own late-peak function reproduces both recorded values exactly.
End to end, the tail change is a maximum over a top-six peak set and so is
discontinuous: a slightly different RC can move a near-threshold input by one
guard step (3 dB of support level). The oracle's own variants do so for 1–3 of
7 inputs per setting; the allowance over the worst variant is recorded next to
`room_tuning2_matches_secs2_mimo`.

**SECS 2R fixtures (`s2r_*`, ADR 0015).** The 3.13.0 options reproduce
improvements the maintainer made in SECS 2R (GPL-3.0, published crates
AGPL-3.0), used as an oracle the same way: a feature-gated example inside a
SECS 2R checkout runs its functions on the demo omni recordings and on synthetic
inputs and freezes `inputs`/`outputs`/`meta` as `tests/migration/goldens/s2r_*`
(`tests/migration/README-secs2r.md`: families, encoding, budgets). The example
is not part of this repository; only its results are. Function-level fixtures
(rolloff, centre clamp, realized-response limit, DC correction, dip limit,
masks, band set, residual) are gated exactly or at 1e-12 relative on the
oracle's libm and at 1e-9 elsewhere (`s2r_libm_probe` tells which); the
end-to-end `s2r_rc_*` runs are report-only beyond the budgets of the `s2_*`
family, because that oracle weights its listening position 5× and its PEQ
refinement diverges the same way. People porting these options must not open
or run the exporter. The 3.14.0 options add families for the arrival alignment
(weight, pull bound, per-speaker preparation, per-candidate combination), the
mode-decay cuts (cut rule, refinement, decay at 48 kHz, the whole cut search and
its effect on the design curve), the high-frequency unwind (range, realization
with its intermediate sums) and end-to-end runs in `mixed`, `linear` and `zero`
modes; `tests/migration/README-secs2r.md` lists them with their gate classes.
The 3.15.0 additions add families for the band decays of both upper-limit bases
on every demo omni IR, the combination rule, HP8 (coefficients and response) and
the pair-phase bands and report, on synthetic responses and on the oracle's own
corrected responses. Two parts have no oracle: SECS 2R refuses MIMO with fewer
than three positions, so the MIMO design with the cut is checked against its own
definition (every long spectrum times HP8), and the final convolution with the
cut is Impulcifer's own; tests check them directly and brir-3x checks their bytes
against thread count.

The 3.16.0 additions go under that refusal: SECS 2R checks the position count
only around its whole MIMO run, so the exporter feeds the two-ear stage
boundaries of the `s2_mimo_*` fixtures (SECS 2's x, paths, low-pass and direct
energy per input) to SECS 2R's own early-window conversion, normal equations,
guards and per-input design. The families are the early-window and ear-guard
rules as tables, the normal equations at several early windows, the whole design
per input (bisection, every guard trial with the ear that set it, supports,
level) at 60, 20 and 5 ms with the ear guard off and on, and guard evaluations
on constructed responses (one ear worse, both better, new energy at a silent ear,
an ear with no late energy, a tie). The 60 ms runs with the guard off reproduce
the `s2_mimo_*` results and serve as the control. The demo BRIRs pass through
Impulcifer's own RC before MIMO, so end to end there is still no oracle;
brir-3x checks those bytes against thread count.

Bundle 5 (3.17.0) is not part of the room tuning: SECS 2R's relative speaker
polarity check runs in the recording check on the in-ear takes and is
specified in `docs/rust/ALIGNMENT.md` ("Speaker polarity"). Its `s2r_polarity_*`
families hold the band weight, the direct-sound window, the correlation of two
windows, the verdict on synthetic pulses and on the demo's aligned in-ear BRIRs
with each ear as one of the oracle's positions.

`tests/migration/goldens/room_tuning_secs2_rc.json` holds SECS's correction
responses (|F_total| dB and phase with the lift removed, at FFT bins of
N = 131072) for 62 runs on the demo omni files: every file/speaker as one
position (`mixed`), every speaker with both ears in all five modes (60 ms for
ultra), both ears with SECS's own listening-position weight 5, the demo room
target, an automatic band from V = 40 m³, a manual 30–300 Hz band, a 6 dB
boost limit, and all seven speakers in one run for the channel levels. Each
entry stores SECS's PEQ bands, every intermediate PEQ fit, phase strength and
resolution and, for one-position entries, the design curve. Tests use SECS's
position policy (listening position 1, its weight) to compare.
`tests/migration/goldens/room_tuning_secs2_mimo.json` holds SECS's support
bands, support FIRs, levels and guard results for three settings on the
aligned demo BRIRs, after an RC on the same BRIRs. Bounds are set from the
measured agreement and recorded with the tests.

### Deliberately not reproduced

Subwoofer alignment (BA), subwoofer bundles and DBA, two-way subwoofers,
bass-management crossovers and their PEQ, the subwoofer bus, GD cuts and the
no-boost mask (both off by default in SECS), the IIR realization of the
supports, the per-input support limit (a DSP budget), SECS's arrival-delay
alignment (Impulcifer's alignment already places the speakers),
REW/CamillaDSP export, and SECS's environment knobs (fixed at their defaults:
ring 30 ms, common-phase positions, long-mode boost 3 dB, guard 1 dB, 180
support taps). From SECS 2R (ADR 0015): the position-agreement basis of the
upper limit (it needs three positions), the subwoofer, bus and bundle parts of
its low-end protection and its subwoofer high-pass export, and the no-boost
mask's own criterion (its only use here is the rolloff clamp). From bundle 3: the
input high-pass's DSP exports and the scorecard that divides the cut back out
(here every diagnostic is measured before the cut), its LFE input (no LFE is
tuned here), and the pair-phase check's exclusion of subwoofers (there are
none). From bundle 4: the early window's effect on SECS 2R's support ranking
(the ranking exists only for the per-input support limit, which is not
reproduced) and on its IIR realization (not reproduced), the seat guard's IIR
guards, and the project-file and note formats (the ear records above take the
notes' place).

Virtual room tuning v2 reproduces the correction method of SECS 2 by the
Speaker Gallery (DCinside), released under GPL-3.0, and the 3.13.0, 3.14.0,
3.15.0 and 3.16.0 options reproduce improvements the maintainer made in SECS 2R
(GPL-3.0/AGPL-3.0).
Impulcifer's implementation is independent and contains no SECS or SECS 2R
code; both were used only as oracles to produce the reference numbers.

## Why not invert everything?

A recorded BRIR is fixed at the measured point, so usable low-frequency nulls can be filled in a way that ordinary loudspeaker room EQ cannot safely maintain across listener positions. That does not make a signal below the measurement rolloff usable: it is mostly unavailable measurement energy or noise, not information to amplify. The headphone can reproduce low bass, but the room recording cannot establish its correction there. Virtual bass supplies synthetic bass instead, so room modes must not be imposed onto it.

Above the room-mode/Schroeder region (often a few hundred Hz, not a universal fixed 400 Hz cutoff), interference varies rapidly in space. The half-wavelength spatial period is about 57 cm at 300 Hz and 17 cm at 1 kHz. SNR and increasingly broad smoothing therefore restrict boosts. The omni microphone has no head shadow: its inter-ear differences at higher frequencies must not create artificial binaural level differences. Extreme mode's final diotic blend enforces this while retaining broad tonal correction.
