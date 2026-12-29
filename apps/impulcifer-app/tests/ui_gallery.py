"""Render the 3.x UI against deterministic IPC fixtures, without launching the app.

py -3.14 apps/impulcifer-app/tests/ui_gallery.py --out target/ui-gallery
Uses the installed Playwright Chromium. No browser download or real service calls.
"""
from __future__ import annotations

import argparse
import itertools
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SKINS = ("studio", "stable")
THEMES = ("dark", "light")
LANGUAGES = ("en", "ko")
VIEWS = ("settings", "info", "recorder")
RECOVERY_STATES = ("empty", "planning", "ready", "nothing", "error", "succeeded")
EQ_SCENARIOS = ("eq-folder", "eq-mixed")
ADV_TABS = ("tone", "time", "output", "correction")
ALL_LANGUAGES = ("en", "ko", "ja", "de", "es", "fr", "ru", "zh_CN", "zh_TW")
# The Android page (android_shots): its four views and the processing view with every group open in
# both themes and English/Korean, and thirteen states once each in dark, English and Korean.
ANDROID_VIEWS = ("processing", "recovery", "settings", "info")
ANDROID_ONCE = ("storage-notice", "chooser-folder", "chooser-file", "chooser-no-access", "job-running", "job-succeeded",
                "job-failed", "job-bar", "tip", "options", "update", "ask", "first-run", "headphone-files")
ANDROID_SHOTS = 2 * 2 * (len(ANDROID_VIEWS) + 1) + 2 * len(ANDROID_ONCE)
DESKTOP_SHOTS = (2 * 2 * 2 * 3 + 2 * 2 * 6 + 2 * 2 * 2 * 2 + 2 * 2 * 2 * 2 + 2 * 2 + 2 * 2 * (len(ADV_TABS) + 1)
                  + 2 * 2 * 2 + 2 * 2 * 2 + 2 * 2 + 2 * 2 * 2 * 2 + 2 * (2 * 2 * 2 * 2) + 3 * (2 * 2 * 2) + 2 * 2 + 2 * 2
                  + 2 * 2 * 2  # bundle 2: mixed and zero, English/Korean, dark/light
                  + 2 * 2  # bundle 3: lenient, ×2 and input high-pass, English/Korean, dark/light
                  + 2 * 2  # bundle 4: MIMO early interval and ear guard, English/Korean, dark/light
                  + 2  # bundle 5: speaker polarity warnings, English/Korean, dark
                  + 2  # test signal file the recordings were not made with, English/Korean, dark
                  + 2 * 2 * 2 * 3 + 2 * 2)  # headphone WAV list: empty, three files, problems; Studio result (#339)
EXPECTED_SHOTS = DESKTOP_SHOTS + ANDROID_SHOTS
# NHK 22.2 as bootstrap describes it (ADR 0007): SMPTE order, each channel's
# speaker code. 22.2's FL is the ±60° pair, Impulcifer's WL.
NHK_22_2 = [("FL", "WL"), ("FR", "WR"), ("FC", "FC"), ("LFE1", "LFE"), ("BL", "BL"), ("BR", "BR"),
            ("FLc", "FL"), ("FRc", "FR"), ("BC", "BC"), ("LFE2", "LFE2"), ("SiL", "SL"), ("SiR", "SR"),
            ("TpFL", "HFL"), ("TpFR", "HFR"), ("TpFC", "HFC"), ("TpC", "TC"), ("TpBL", "HBL"), ("TpBR", "HBR"),
            ("TpSiL", "TSL"), ("TpSiR", "TSR"), ("TpBC", "HBC"), ("BtFC", "DFC"), ("BtFL", "DFL"), ("BtFR", "DFR")]
IMMERSIVE = [{"id": "22.2", "name": "NHK 22.2", "file_name": "nhk_22.2.wav",
              "channels": [{"label": label, "slot": slot} for label, slot in NHK_22_2]}]
# 7.1 as bootstrap describes it: the Windows (WAVE) device order the sweep
# tracks are written in, and the order an HDMI output on macOS takes (ADR 0012).
TRACK_ORDERS = {"7.1": ["FL", "FR", "FC", "LFE", "BL", "BR", "SL", "SR"],
                "7.1.4": ["FL", "FR", "FC", "LFE", "BL", "BR", "SL", "SR", "TFL", "TFR", "TBL", "TBR"]}
HDMI_ORDERS = {"7.1": ["FL", "FR", "LFE", "FC", "SL", "SR", "BL", "BR"],
               "7.1.4": ["FL", "FR", "LFE", "FC", "SL", "SR", "BL", "BR", "TFL", "TFR", "TBL", "TBR"]}


def wrap(azimuth):
    wrapped = (azimuth + 180) % 360 - 180
    return 180.0 if wrapped == -180 else float(wrapped)


def guided_take(speakers, yaw, outputs):
    return {"speakers": speakers, "tracks": "stereo", "yaw": float(yaw),
            "sources": [{"speaker": s, "azimuth": wrap(outputs[i] - yaw), "output": i} for i, s in enumerate(speakers)]}


# bootstrap sweep.guided as the service sends it (impulcifer-types guided.rs): ITU angles,
# positive left; a step's yaw is the listener's turn, positive left.
STEREO_OUT, MONO_OUT = [30.0, -30.0], [0.0]
GUIDED = {
    "mono": {"outputs": MONO_OUT, "plans": {"7.1": [guided_take([s], -az, MONO_OUT) for s, az in
             [("FC", 0), ("FL", 30), ("FR", -30), ("SL", 90), ("SR", -90), ("BL", 135), ("BR", -135)]]}},
    "stereo": {"outputs": STEREO_OUT, "plans": {
        "7.1": [guided_take(["FL", "FR"], 0, STEREO_OUT), guided_take(["BR", "BL"], 180, STEREO_OUT),
                guided_take(["SL"], -60, STEREO_OUT), guided_take(["SR"], 120, STEREO_OUT),
                guided_take(["FC"], 30, STEREO_OUT)],
        "5.1": [guided_take(["FL", "FR"], 0, STEREO_OUT), guided_take(["BR", "BL"], 180, STEREO_OUT),
                guided_take(["FC"], 30, STEREO_OUT)],
        "9.1": [guided_take(["FL", "FR"], 0, STEREO_OUT), guided_take(["BR", "BL"], 180, STEREO_OUT),
                guided_take(["SL"], -60, STEREO_OUT), guided_take(["SR"], 120, STEREO_OUT),
                guided_take(["FC", "WR"], 30, STEREO_OUT), guided_take(["WL"], -30, STEREO_OUT)]}},
}
# bootstrap sweep.speaker_names: the 40 slot codes in slot order (ADR 0007), as
# crates/impulcifer-types/src/layouts.rs SLOTS lists them.
SPEAKER_NAMES = ["FL", "FR", "FC", "BL", "BR", "SL", "SR", "WL", "WR", "TFL", "TFR", "TSL", "TSR", "TBL", "TBR",
                 "FCL", "FCR", "SCL", "SCR", "SL1", "SR1", "SL2", "SR2", "BL1", "BR1", "BL2", "BR2", "BCL", "BCR",
                 "BC", "HFL", "HFR", "HFC", "HBL", "HBR", "HBC", "TC", "DFL", "DFR", "DFC"]
# bootstrap sweep.layout_speakers: every speaker a layout sweeps, without LFE.
LAYOUT_SPEAKERS = {"stereo": ["FL", "FR"], "7.1": ["FL", "FR", "FC", "BL", "BR", "SL", "SR"],
                   "7.1.4": ["FL", "FR", "FC", "BL", "BR", "SL", "SR", "TFL", "TFR", "TBL", "TBR"],
                   "22.2": [slot for _, slot in NHK_22_2 if not slot.startswith("LFE")]}
ADVANCED_KEYS = {"fs", "target_level", "channel_balance", "bass_boost_gain", "bass_boost_fc", "bass_boost_q", "tilt",
                 "decay", "head_ms", "head_mode", "itd_mode", "head_radius", "jamesdsp", "hangloose", "remove_silent_channels", "interactive_plots",
                 "microphone_deviation_correction", "mic_deviation_strength", "mic_deviation_debug_plots",
                 "output_truehd_layouts", "layout_files"}


def catalog(language):
    merged = {}
    for directory in ("i18n/locales", "crates/impulcifer-service/locales"):
        for code in ("en", language):
            merged.update(json.loads((ROOT / directory / f"{code}.json").read_text(encoding="utf-8")))
    return merged


def release_notes():
    """The update dialog shows the release body, which release-3x.yml takes
    from the workspace version's CHANGELOG section; render that same text."""
    sys.path.insert(0, str(ROOT / ".github/scripts"))
    from release_gate import workspace_version
    from release_notes import changelog_section
    version = workspace_version((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    notes = changelog_section((ROOT / "CHANGELOG.md").read_text(encoding="utf-8"), version)
    assert notes, f"CHANGELOG.md has no section for {version}"
    return version, notes


def mock_script(skin, theme, language, scenario):
    version, notes = release_notes() if scenario == "update" else (None, None)
    fixture = json.dumps({"skin": skin, "theme": theme, "language": language,
                         "scenario": scenario, "strings": catalog(language),
                         "release": {"version": version, "notes": notes}, "immersive": IMMERSIVE,
                         "layoutSpeakers": LAYOUT_SPEAKERS, "speakerNames": SPEAKER_NAMES, "guided": GUIDED,
                         "trackOrders": TRACK_ORDERS, "hdmiOrders": HDMI_ORDERS,
                         "catalogs": {code: catalog(code) for code in LANGUAGES}}, ensure_ascii=False)
    return "const fixture = " + fixture + ";\n" + r"""
(() => {
  const {skin, theme, language, scenario, strings} = fixture;
  const calls = [];
  window.galleryCalls = calls;
  // WKWebView (macOS) answers window.confirm with false and drops alert and
  // prompt, so the screen must ask with its own dialog (askDialog). The mock
  // behaves the same way and records any call, which no check allows.
  window.galleryNativeDialogs = [];
  window.confirm = text => { window.galleryNativeDialogs.push(text); return false; };
  window.alert = text => { window.galleryNativeDialogs.push(text); };
  window.prompt = text => { window.galleryNativeDialogs.push(text); return null; };
  const mac = scenario === "darwin";
  const ok = data => Promise.resolve({ok: true, data});
  const error = (code, message, details = {}) => ({ok: false, error: {code, message, details, retryable: false}});
  const directory = "C:/Impulcifer/output";
  const meta = {source_kind: "hesuvi", source_path: `${directory}/hesuvi.wav`, output_dir: directory,
    sample_rate: 48000, sample_count: 24000, speakers: ["FL", "FR"], existing_files: [`${directory}/hesuvi.wav`]};
  let written = false;
  // "resume-brir" and "resume-update": the page loads while that job still runs.
  const resumed = {"resume-brir": "brir", "resume-update": "update"}[scenario] || null;
  let kind = resumed || "output_recovery";
  let updatePolls = 0;
  let lastRequest = {};
  const plan = request => {
    const planned = [{path: `${directory}/hrir.wav`, kind: "hrir", channels: 16, speaker: null}];
    if (request.include_hangloose) for (const speaker of meta.speakers)
      planned.push({path: `${directory}/Hangloose/${speaker}.wav`, kind: "hangloose", channels: 2, speaker});
    const allPresent = scenario === "nothing" || written;
    return {...meta, existing_files: allPresent ? [...meta.existing_files, ...planned.map(file => file.path)] : meta.existing_files,
      planned_files: allPresent ? [] : planned, hangloose_dir: request.include_hangloose ? `${directory}/Hangloose` : null};
  };
  const job = status => ({job_id: "gallery", kind, status, cancellable: kind === "recording" || kind === "brir",
    result: null, error: null});
  // "recording-running": the recording keeps running until it is cancelled.
  let cancelRequested = false;
  const settings = {skin, theme, language, strings, frontend: "webview", first_run: false,
    languages: [{code: "en", name: "English"}, {code: "ko", name: "한국어"}]};
  const methods = {
    bootstrap: () => ok({version: "3.0.0-alpha.1", platform: mac ? "darwin" : "windows", install_kind: "dev",
      webview_backend: mac ? "cocoa" : "edgechromium",
      brir_defaults: {itd_mode: "off", head_radius: null}, sweep: {layouts: ["stereo", "7.1", "7.1.4", "22.2"], default_fs: 48000, default_duration: 5,
        speaker_names: fixture.speakerNames, layout_speakers: fixture.layoutSpeakers, immersive: fixture.immersive,
        guided: fixture.guided, track_orders: fixture.trackOrders, hdmi_orders: fixture.hdmiOrders},
      capabilities: {recording: true, brir: true, output_recovery: true, recording_cancel: false,
        brir_cancel: true, output_recovery_cancel: false, share_modes: scenario === "disabled" ? ["auto"] : ["auto", "exclusive", "shared"]},
      active_job: resumed ? job("running") : null, ui: settings}),
    list_audio_devices: () => ok(mac
      ? {host_apis: ["CoreAudio"], default_input_index: 1, default_output_index: 0,
        devices: [{index: 0, name: "DENON-AVR", host_api: "CoreAudio", max_input_channels: 0, max_output_channels: 8, hdmi: true},
          {index: 1, name: "Binaural microphones", host_api: "CoreAudio", max_input_channels: 2, max_output_channels: 0, hdmi: false},
          {index: 2, name: "Scarlett 18i20 USB", host_api: "CoreAudio", max_input_channels: 18, max_output_channels: 20, hdmi: false}]}
      : {host_apis: ["Windows WASAPI"], default_input_index: 1, default_output_index: 0,
        devices: [{index: 0, name: "Speakers (USB Audio)", host_api: "Windows WASAPI", max_input_channels: 0, max_output_channels: 2, hdmi: false},
          {index: 1, name: "Binaural microphones (USB Audio)", host_api: "Windows WASAPI", max_input_channels: 2, max_output_channels: 0, hdmi: false}]}),
    get_system_info: () => ok({version: "3.0.0-alpha.1", install_kind: "dev", os: "Windows 11", cpu_count: 16,
      runtime: {language: "Rust", toolchain: "rustc 1.99.0", audio_backend: "WASAPI", shell: "Tauri 2.11.5", webview: "WebView2 152.0.4191.66"},
      paths: {data_dir: "C:/Impulcifer/data", settings_path: "C:/Users/Listener/.impulcifer/settings.json"}, update_channel: "prerelease"}),
    get_ui_settings: () => ok(settings),
    set_language: code => ok({...settings, language: code, strings: fixture.catalogs[code]}),
    set_skin: skin => ok({skin}), set_theme: theme => ok({theme}), set_frontend: frontend => ok({frontend}),
    resolve_recording_paths: (dir, play, mode, sweep) =>
      ok({record_path: `${dir}/${mode === "headphones" ? "headphones" : sweep ? sweep.speakers : "FL,FR"}.wav`}),
    plan_output_recovery: async request => {
      if (scenario === "planning") return new Promise(() => {});
      if (scenario === "error") return error("NO_RECOVERY_SOURCE", strings.recovery_inventory_error);
      // The first request is deliberately slower, to exercise stale-result suppression.
      if (request.dir_path.endsWith("/slow")) {
        await new Promise(resolve => setTimeout(resolve, 1000));
        return error("STALE_RESPONSE", "Stale response must never be rendered");
      }
      return ok(plan(request));
    },
    start_output_recovery: request => {kind = "output_recovery"; lastRequest = request; return ok({job: job("running")});},
    start_recording: request => {
      // An 8-channel DENON with a 7.1.4 sweep of its height speakers: the service asks first.
      const speakers = String(request.sweep?.speakers || "").split(",");
      if (mac && !request.confirm_warnings && !request.output_device && request.sweep?.tracks === "7.1.4"
          && speakers.includes("TFL")) {
        return Promise.resolve(error("CONFIRMATION_REQUIRED", "DENON-AVR has 8 output channels",
          {warning: "output_channels_short", device: "DENON-AVR", available: 8, required: 12, first: 9, last: 12,
           missing: "TFL, TFR, TBL, TBR", layout: "7.1.4"}));
      }
      lastRequest = request; kind = "recording";
      if (scenario === "unavailable") return Promise.resolve(error("INVALID_REQUEST", "backend cannot fix mode",
        {kind: "share_mode_unavailable", share_mode: request.share_mode, backend: "cpal"}));
      return ok({job: job("running")});
    },
    start_brir: () => {kind = "brir"; return ok({job: job("running")});},
    poll_job: () => {
      // The bridge itself fails (the call throws instead of answering).
      if (window.galleryPollThrows) return Promise.reject(new Error("bridge lost"));
      if (kind === "update") {
        updatePolls += 1;
        if (updatePolls === 1) return ok({job: job("running"), next_seq: 1,
          events: [{seq: 1, timestamp_ms: 0, type: "progress", payload: {progress: 0.5, message: "Downloading: 50%"}}]});
        return ok({job: {...job("succeeded"), result: {progress: 1, status_key: "", status_default: "Downloaded",
          title_key: "", title_default: "", message_key: "", message_default: "Ready to restart.", requires_restart: true}},
          events: [], next_seq: 2});
      }
      if (kind === "recording" && scenario === "recording-running") {
        return ok({job: job(cancelRequested ? "cancelled" : "running"), events: [], next_seq: 1});
      }
      if (kind === "recording") {
        if (scenario === "refused") return ok({job: {...job("failed"), error: error("DEVICE_ERROR", "device refused exclusive",
          {kind: "share_mode_refused", share_mode: "exclusive", reason: "AUDCLNT_E_DEVICE_IN_USE"}).error}, events: [], next_seq: 1});
        const share = {requested: lastRequest.share_mode, output: "exclusive", input: "shared_auto_convert"};
        // A guided step that turned too far: the rear pair's BR reads 170° instead of 150°.
        const checks = scenario === "polarity"
          ? [{key: "record_check_speaker_polarity", speaker: "SL", severity: "warning",
              values: {compared: 3, opposite: 3, confidence: "0.78"}},
             {key: "record_check_speaker_polarity_split", speaker: "FL", severity: "warning",
              values: {group_a: "FL", group_b: "FC", confidence: "1.00"}}]
          : (lastRequest.expected_azimuths || {}).BR === undefined ? []
            : [{key: "record_check_angle_too_far", speaker: "BR", severity: "warning",
                values: {itd_us: 89, measured: 170, expected: 150}}];
        return ok({job: {...job("succeeded"), result: {mode: lastRequest.mode,
          record_path: `${lastRequest.record_dir}/${lastRequest.mode === "headphones" ? "headphones" : lastRequest.sweep?.speakers || "FL,FR"}.wav`,
          summary: null,
          sweep: null, sidecar_path: null, share, checks,
          measurements: Object.entries(lastRequest.expected_azimuths || {}).map(([speaker, azimuth]) => ({
            speaker, peak_db: -12, snr_db: 60, itd_us: Math.sign(azimuth) * 250, lf_db: -20, lf_ild_db: -6.5, azimuth,
            ...(lastRequest.mode === "speakers" ? {direct: {fs: 48000,
              left: [0, azimuth / 180, -0.25], right: [0, 0.125, -azimuth / 180]}} : {})}))}},
          events: [{seq: 1, timestamp_ms: 0, type: "log",
            payload: {level: "info", key: "recording_share_mode_opened", message: "untranslated fixture", share}}], next_seq: 1});
      }
      if (kind === "brir") {
        const status = window.galleryBrirStatus || "succeeded";
        const alignment = {mode: "off", yaw_deg: 4.4, common_offset_us: -20,
          input_balance_db: -6.5, headphone_balance_db: 7.0, predicted_balance_db: -13.5,
          hf_asymmetry_db: 2.1, head_radius_cm: 11.2, head_radius_source: "estimated",
          speakers: [["FL", 288, 334, -7.3, 0.4], ["FR", -309, -334, -6.5, -9.2],
            ["FC", -25, 0, -6.2, -4.4], ["BL", 329, 487, -6.7, -1.2], ["BR", -327, -487, -6.4, -7.6],
            ["SL", 882, 839, -6.9, 1.0], ["SR", -874, -839, -6.1, -9.8]]
            .map(([speaker, measured_us, model_us, lf_ild_db, hf_ild_db]) => ({speaker, measured_us, model_us,
              after_us: measured_us, target_us: null, applied_us: null, lf_ild_db, hf_ild_db, skipped: false})),
          pairs: [{left: "FL", right: "FR", sum_us: -21, yaw_deg: -0.9},
            {left: "BL", right: "BR", sum_us: 2, yaw_deg: 4.4},
            {left: "SL", right: "SR", sum_us: 8, yaw_deg: null}]};
        // Issue #338: a warning that the head crop cut the low end (the reporter's numbers).
        const low_end = {mode: "warn", requested_head_ms: 1.0, effective_head_ms: 1.0, threshold_db: 0.5,
          speakers: [{speaker: "FL", left: {db: -3.3, hz: 198.4}, right: {db: -2.9, hz: 198.4}},
            {speaker: "FR", left: {db: -3.1, hz: 198.4}, right: {db: -3.7, hz: 198.4}}],
          worst_db: 3.66, exceeded: true, suggested_head_ms: 20.0, residual_db: 3.66};
        return ok({job: {...job(status), error: status === "failed" ? window.galleryBrirError || null : null,
          result: status === "succeeded" ? {output_path: directory, alignment, low_end,
            // Issue #339: three headphone recordings averaged (the reporter's spread).
            headphones: {files: ["headphones.wav", "headphones_n.wav", "D:/takes/KSC75/headphones.wav"],
              spread: [[100, 3000, 0.6, 0.7], [3000, 5000, 1.9, 1.7], [5000, 8000, 2.6, 3.5],
                [8000, 12500, 7.9, 19.3], [12500, 20000, 9.4, 12.1]]
                .map(([lo_hz, hi_hz, left_db, right_db]) => ({lo_hz, hi_hz, left_db, right_db}))}} : null},
          events: [], next_seq: 1});
      }
      const result = {...meta, created_files: plan(lastRequest).planned_files.map(file => file.path)};
      written = true;
      return ok({job: {...job("succeeded"), result}, events: [], next_seq: 1});
    },
    cancel_job: () => { cancelRequested = true; return ok({job: job("cancelled")}); },
    check_for_updates: () => scenario === "update"
      ? ok({update_available: true, current_version: "3.0.0-alpha.1", latest_version: fixture.release.version,
        download_url: "https://example.invalid/Impulcifer-win-Setup.exe", release_notes: fixture.release.notes, release_url: null})
      : ok({update_available: false, current_version: "3.0.0-alpha.1", latest_version: "3.0.0-alpha.1",
        download_url: null, release_notes: null, release_url: null}),
    start_update: () => {kind = "update"; return ok({job: job("running")});},
    apply_pending_update: () => ok({restarting: true}),
    select_directory: () => ok({path: directory}),
    select_file: kind => ok({path: kind === "text" ? "D:/EQ presets/HD800S left.csv"
      : kind === "measurement" ? "D:/Measurements/living room.mdat" : null}),
    // ADR 0010 and 0011: a REW file like the io crate's fixture (two impulse responses and a
    // frequency-response-only measurement) and a Dirac Live 4.2 project, each assigned for the
    // request's purpose the way the io crate's automatic rules do. A Dirac path with "single"
    // has only position 1.
    // inspect_brir_recording: a recording named "...-N.wav" holds N sweeps 8 s apart (six
    // otherwise, the length of the single-recording checks' list), "silent" none, and a sweep
    // path with "44k" has another sampling rate than the recording.
    inspect_brir_recording: request => {
      const file = request.recording_file || "";
      if ((request.recording_sweep || "").includes("44k")) return error("INVALID_REQUEST",
        "The sweep file and the recording have different sampling rates.", {path: request.recording_sweep, sweep_fs: 44100, recording_fs: 48000});
      const named = file.match(/-(\d+)\.wav$/);
      const found = file.includes("silent") ? 0 : named ? Number(named[1]) : 6;
      return ok({found, starts_seconds: Array.from({length: found}, (_, i) => Math.round((1.5 + 8 * i) * 100) / 100),
        sweep_seconds: 6.15, fs: 48000, reference: request.recording_sweep ? "file" : "test_signal"});
    },
    inspect_room_measurements: request => {
      const path = request.path;
      const purpose = request.purpose || "room";
      if (path.includes("missing")) return Promise.resolve(error("FILE_NOT_FOUND", "file not found", {path}));
      if (path.includes("broken")) return Promise.resolve(error("INVALID_REQUEST", "not a REW measurement file", {path}));
      // A path with "slow" answers after 1.5 s, so a check can act while it is pending.
      const answer = response => path.includes("slow")
        ? new Promise(resolve => setTimeout(() => resolve(response), 1500)) : response;
      if (path.endsWith(".liveproject")) {
        const names = ["Left", "Right", "LeftSurround", "RightSurround", "Subwoofer", "Subwoofer"];
        // Subwoofers take LFE and LFE2 for room and BRIR measurements (ADR 0016, 0017), not for headphones.
        const slots = purpose === "headphones" ? ["FL", "FR", "SL", "SR", null, null]
          : ["FL", "FR", "SL", "SR", "LFE", "LFE2"];
        const positions = path.includes("single") ? [1] : [1, 2, 3, 4, 5, 6, 7, 8, 9];
        // "partial": the Right speaker was not measured at position 2 (no matrix element).
        const missing = path.includes("partial") ? new Set(["2@2"]) : new Set();
        const right = purpose === "room" ? 1 : positions[1] || positions[0];
        const mapping = purpose === "headphones"
          ? [{slot: "FL", side: "left", id: "1@1"}, {slot: "FR", side: "right", id: `2@${right}`}]
          : slots.flatMap((slot, i) => slot ? [{slot, side: "left", id: `${i + 1}@1`}, {slot, side: "right", id: `${i + 1}@${right}`}] : [])
            .filter(entry => !missing.has(entry.id));
        const map = purpose === "headphones" ? `left=1@1,right=2@${right}`
          : purpose === "brir" ? mapping.map(e => `${e.slot}.${e.side}=${e.id}`).join(",")
          : "FL=1@1,FR=2@1,SL=3@1,SR=4@1,LFE=5@1,LFE2=6@1";
        return answer(ok({format: "dirac", path, title: "Living room", sample_rate: 48000,
          microphone: "Umik-1  Gain: 18dB", mic_calibration: true, positions,
          speakers: names.map((name, i) => ({index: i + 1, name, subwoofer: i >= 4, slot: slots[i]})),
          measurements: positions.flatMap(position => names.map((name, i) => ({id: `${i + 1}@${position}`, name,
            speaker: i + 1, position, samples: 32769, skipped: null}))).filter(m => !missing.has(m.id)),
          mapping, map, auto: true, purpose}));
      }
      return ok({format: "rew", path, title: null, sample_rate: 48000, microphone: null, mic_calibration: false,
        positions: [], speakers: [],
        measurements: [
          {id: "1", name: "FL left", speaker: null, position: null, samples: 8192, skipped: null},
          {id: "2", name: "FL 오른쪽 🎧", speaker: null, position: null, samples: 8192, skipped: null},
          {id: "3", name: "FR only", speaker: null, position: null, samples: 0, skipped: "no_impulse_response"},
          {id: "4", name: "secs aver", speaker: null, position: null, samples: 131072, skipped: null}],
        mapping: purpose === "headphones"
          ? [{slot: "FL", side: "left", id: "1"}, {slot: "FR", side: "right", id: "2"}]
          : [{slot: "FL", side: "left", id: "1"}, {slot: "FL", side: "right", id: "2"}],
        map: purpose === "headphones" ? "left=1,right=2" : "FL.left=1,FL.right=2", auto: true, purpose});
    },
    open_path: path => ok({path}), open_url: url => ok({url}),
    generate_sweep_set: () => ok({files: [], play_path: null}), detect_sweep: (dir, check) => {
      // A check (the second argument) asks whether a test signal file fits the
      // recordings; the Dirac sweep is 13.04 s, the folder was recorded with 6.15 s.
      if (!check) return ok({found: false, sidecar: false});
      const wrong = check.test_signal.includes("dirac");
      const mismatches = wrong ? [
        ...(check.speakers === false ? [] : ["FL,FR.wav", "FC.wav"]),
        ...(typeof check.headphone_file === "string" ? [check.headphone_file || "headphones.wav"] : []),
      ].map(file => ({file, duration_seconds: 6.15})) : [];
      return ok({found: false, sidecar: false,
        test_signal: {readable: true, fs: 48000, duration_seconds: wrong ? 13.04 : 6.15, mismatches}});
    },
    inspect_eq: request => {
      const grid = Array.from({length: 121}, (_, i) => 20 * 2 ** (i / 12)).filter(f => f <= 20000.02);
      const bell = (gain, center, width) => grid.map(f => gain * Math.exp(-(Math.log2(f / center) ** 2) / width));
      const round = values => values.map(v => Math.round(v * 100) / 100);
      const slot = (name, extra) => ({slot: name, source: "folder", path: null, name: null,
        folder_default: name === "both" ? "eq.csv" : `eq-${name}.csv`, ignored: [], format: null, channels: null, error: null, ...extra});
      const both = request.eq_file === false ? slot("both", {source: "off"})
        : slot("both", {path: "C:/Impulcifer/my_hrir/eq.txt", name: "eq.txt", format: "eqapo", channels: "split",
          eqapo: {preamp_db: [-6, -6], applied: 3, bypassed: 1, skipped: 0}});
      let left = slot("left");
      if (typeof request.eq_left_file === "string") {
        const name = request.eq_left_file.split("/").pop();
        left = scenario === "eq-mixed"
          ? slot("left", {source: "file", path: request.eq_left_file, name, error: "missing CSV value"})
          : slot("left", {source: "file", path: request.eq_left_file, name, format: "csv", channels: "both"});
      }
      const right = request.eq_right_file === false ? slot("right", {source: "off"}) : slot("right");
      const on = both.source !== "off";
      const leftCurve = left.source === "file" && !left.error ? round(bell(-3, 3000, 0.8))
        : on ? round(bell(6, 1000, 0.6).map(v => v - 6)) : null;
      const rightCurve = on ? round(bell(-4, 1000, 0.6).map(v => v - 6)) : null;
      const blocked = Boolean(left.error);
      return ok({slots: [both, left, right], blocked,
        ears: blocked ? {left: null, right: null} : {
          left: left.source === "file" ? {slot: "left", channel: "both"} : on ? {slot: "both", channel: "left"} : null,
          right: on ? {slot: "both", channel: "right"} : null},
        curves: {frequency: grid, left: blocked ? null : leftCurve, right: blocked ? null : rightCurve}});
    },
  };
  window.pywebview = {api: new Proxy(methods, {get(target, method) {
    if (!(method in target)) throw new Error(`Unexpected IPC method: ${String(method)}`);
    return (...args) => {calls.push({method, args}); return target[method](...args);};
  }})};
})();
"""


def open_page(browser, skin, theme, language, scenario):
    context = browser.new_context(viewport={"width": 1280, "height": 860}, device_scale_factor=1)
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("console", lambda message: errors.append(message.text) if message.type == "error" else None)
    page.on("requestfailed", lambda request: errors.append(f"{request.url}: {request.failure}"))
    page.add_init_script(script=mock_script(skin, theme, language, scenario))
    page.goto((ROOT / "apps/impulcifer-app/ui/index.html").as_uri())
    page.wait_for_function("document.querySelector('#info-system').childElementCount > 0")
    page.evaluate("document.fonts.ready")
    assert page.locator("#sf-frontend").input_value() == "webview"
    assert page.locator("#view-settings .card").count() == 2
    assert page.locator("#rf-host-api-row").get_attribute("hidden") is not None
    assert "auto" in page.locator("#rf-share-mode option").evaluate_all("nodes => nodes.map(n => n.value)")
    assert not errors, errors
    return context, page, errors


def navigate(page, view):
    page.locator(f'#nav [data-view="{view}"]').click()


def answer(page, ok=True):
    """Answer the screen's own dialog (askDialog) and return its message."""
    page.locator("#ask-modal:not([hidden])").wait_for()
    message = page.locator("#ask-modal-message").inner_text()
    page.locator("#ask-modal-ok" if ok else "#ask-modal-cancel").click()
    # Closed, or already showing the next dialog (Stable tells a refusal in a notice).
    page.wait_for_function("text => document.querySelector('#ask-modal').hidden"
                           " || document.querySelector('#ask-modal-message').innerText !== text", arg=message)
    return message


def native_dialogs(page):
    return page.evaluate("galleryNativeDialogs.length")


def shoot(page, output, name, errors):
    page.set_viewport_size({"width": 1280, "height": 860})
    height = page.evaluate("document.querySelector('#content').scrollHeight")
    page.set_viewport_size({"width": 1280, "height": min(3200, max(860, height + 96))})
    page.evaluate("document.querySelector('#content').scrollTop = 0")
    path = output / f"{name}.png"
    page.screenshot(path=str(path))
    assert not errors, errors
    print(path.as_posix(), flush=True)
    return path


def behavior_checks(browser):
    context, page, errors = open_page(browser, "studio", "dark", "en", "ready")
    navigate(page, "recovery")
    page.locator("#recovery-dir-path").fill("C:/Impulcifer/output/slow")
    page.wait_for_function("galleryCalls.some(c => c.method === 'plan_output_recovery')")
    page.locator("#recovery-dir-path").fill("C:/Impulcifer/output/new")
    page.locator('#recovery-inventory[data-state="ready"]').wait_for()
    page.wait_for_timeout(1100)
    assert page.locator("#recovery-inventory").get_attribute("data-state") == "ready"
    assert "STALE_RESPONSE" not in page.locator("#recovery-inventory").inner_text()
    page.evaluate("""() => { const n = document.querySelector('#recovery-dir-path');
      for (const value of ['a', 'ab', 'abc']) {n.value = value; n.dispatchEvent(new Event('input'));} }""")
    page.locator('#recovery-inventory[data-state="ready"]').wait_for()
    assert page.evaluate("galleryCalls.filter(c => c.method === 'plan_output_recovery').length") == 3
    page.locator("#recovery-include-hangloose").check()
    page.locator('#recovery-ledger [data-file="Hangloose/FL.wav"]').wait_for()
    page.locator("#recovery-remove-silent-channels").check()
    page.wait_for_function("galleryCalls.filter(c => c.method === 'plan_output_recovery').at(-1).args[0].remove_silent_channels")
    navigate(page, "settings")
    page.locator("#btn-open-settings").click()
    assert page.evaluate("galleryCalls.filter(c => c.method === 'open_path').at(-1).args[0]") == "C:/Users/Listener/.impulcifer"
    page.locator("#sf-language").select_option("ko")
    page.wait_for_function("document.documentElement.lang === 'ko'")
    assert "Python" not in page.locator("#runtime-status").inner_text()
    assert "연결하는 중" not in page.locator("#runtime-status").inner_text()
    page.locator("#sf-skin").select_option("stable")
    page.wait_for_function("document.documentElement.dataset.skin === 'stable'")
    before = page.evaluate("galleryCalls.filter(c => c.method === 'plan_output_recovery').length")
    navigate(page, "recovery")
    page.locator("#recovery-dir-path").fill("C:/stable")
    page.wait_for_timeout(450)
    assert page.evaluate("galleryCalls.filter(c => c.method === 'plan_output_recovery').length") == before
    assert page.locator("#btn-start-recovery").is_enabled()
    assert not page.locator("#recovery-inventory").is_visible()
    assert not errors, errors
    context.close()
    context, page, errors = open_page(browser, "studio", "dark", "en", "ready")
    navigate(page, "recovery")
    page.locator("#recovery-dir-path").fill("C:/Impulcifer/output")
    page.locator('#recovery-inventory[data-state="ready"]').wait_for()
    page.locator("#btn-start-recovery").click()
    page.locator('.recovery-result[data-status="succeeded"]').wait_for()
    page.locator("#recovery-include-hangloose").check()
    page.locator('#recovery-inventory[data-state="nothing"]').wait_for()
    assert page.locator('#recovery-ledger [data-status="created"]').count() == 0
    assert not errors, errors
    context.close()
    for scenario in ("success", "unavailable"):
        context, page, errors = open_page(browser, "studio", "dark", "ko", scenario)
        page.locator("#rf-share-mode").select_option("shared")
        page.locator("#btn-record-headphones").click()
        confirmation = answer(page)
        page.wait_for_function("galleryCalls.some(c => c.method === 'start_recording')")
        assert page.evaluate("galleryCalls.find(c => c.method === 'start_recording').args[0].share_mode") == "shared"
        assert "{play_file}" not in confirmation and "{share_mode}" not in confirmation
        assert native_dialogs(page) == 0
        if scenario == "success":
            page.wait_for_function("document.querySelector('[data-rec-detail]').textContent.includes('자동 변환')")
            assert "untranslated fixture" not in page.locator("[data-log]").first.inner_text()
        else:
            page.wait_for_function("document.querySelector('[data-rec-detail]').textContent.includes('고정할 수 없습니다')")
        assert not errors, errors
        context.close()
    context, page, errors = open_page(browser, "studio", "dark", "en", "eq-folder")
    navigate(page, "processing")
    open_eq(page)
    page.locator('#bf-eq-slots .eq-slot[data-state="found"] .eq-file-name', has_text="eq.txt").wait_for()
    assert page.locator("#bf-eq-preview polyline").count() == 2
    assert "left channel" in page.locator('#bf-eq-ears [data-ear="left"]').inner_text()
    left_slot = page.locator("#bf-eq-slots .eq-slot").nth(1)
    left_slot.get_by_role("button", name="Choose file…").click()
    page.wait_for_function("galleryCalls.filter(c => c.method === 'inspect_eq').at(-1).args[0].eq_left_file === 'D:/EQ presets/HD800S left.csv'")
    left_slot.locator(".eq-file-name", has_text="HD800S left.csv").wait_for()
    page.locator("#bf-eq-slots .eq-slot").nth(2).get_by_role("button", name="Turn off").click()
    page.wait_for_function("galleryCalls.filter(c => c.method === 'inspect_eq').at(-1).args[0].eq_right_file === false")
    page.locator("#btn-generate-brir").click()
    page.wait_for_function("galleryCalls.some(c => c.method === 'start_brir')")
    request = page.evaluate("galleryCalls.find(c => c.method === 'start_brir').args[0]")
    assert request["eq_left_file"] == "D:/EQ presets/HD800S left.csv" and request["eq_right_file"] is False, request
    assert "eq_file" not in request, request
    page.locator("#bf-eq-slots .eq-slot").nth(1).get_by_role("button", name="Use folder").click()
    page.wait_for_function("!('eq_left_file' in galleryCalls.filter(c => c.method === 'inspect_eq').at(-1).args[0])")
    assert not errors, errors
    context.close()
    print("Gallery behavior checks: debounce, stale responses, option replan, Stable no-plan, folder parent, language refresh, confirmation, share success/error, EQ slots OK", flush=True)


def brir_request(page):
    """Press Generate and return the start_brir request it sent."""
    before = page.evaluate("galleryCalls.filter(c => c.method === 'start_brir').length")
    page.locator("#btn-generate-brir").click()
    page.wait_for_function(f"galleryCalls.filter(c => c.method === 'start_brir').length > {before}")
    request = page.evaluate("galleryCalls.filter(c => c.method === 'start_brir').at(-1).args[0]")
    page.evaluate("document.querySelector('#btn-cancel-brir').click()")
    return request


def disabled(page, selector):
    """:disabled as the browser computes it, fieldsets and their contents included."""
    return page.locator(selector).evaluate("n => n.matches(':disabled')")


def adv_switch(page, tab, on):
    page.locator(f"#adv-tab-{tab}").click()
    switch = page.locator(f"#adv-on-{tab}")
    if (switch.get_attribute("aria-checked") == "true") != on:
        switch.click()
    assert disabled(page, f"#adv-fields-{tab}") != on


def disclosure(page, name, open_):
    if ("open" in (page.locator(f"#dis-{name}").get_attribute("class") or "")) != open_:
        page.locator(f"#dis-{name} > .disclosure-head").click()


def advanced_checks(browser):
    """Studio's Advanced Options: tabs send only when their switch is on, and
    what cannot apply is locked rather than explained."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "processing")
    assert not page.locator("#dis-advanced").is_visible() and page.locator("#adv-studio").is_visible()
    assert page.locator("#adv-studio .seg-btn.is-off").count() == 4
    request = brir_request(page)
    assert not ADVANCED_KEYS & request.keys(), request

    # No equalization stage: bass boost and tilt are locked, level still works.
    adv_switch(page, "tone", True)
    assert disabled(page, "#ba-tone-eq") and disabled(page, "#ba-bass-gain")
    assert page.locator("#ba-tone-eq").get_attribute("title")
    assert not disabled(page, "#ba-target-level") and not disabled(page, "#ba-balance")
    page.locator("#ba-target-level").fill("-12")
    request = brir_request(page)
    assert request["target_level"] == -12 and "bass_boost_gain" not in request and "tilt" not in request, request

    disclosure(page, "headphone", True)
    assert not disabled(page, "#ba-bass-gain") and disabled(page, "#ba-bass-fc")
    page.locator("#ba-bass-gain").fill("4")
    assert not disabled(page, "#ba-bass-fc") and not disabled(page, "#ba-bass-q")
    page.locator("#ba-balance").select_option("number")
    page.locator("#ba-balance-db").fill("2")
    request = brir_request(page)
    assert request["bass_boost_gain"] == 4 and request["bass_boost_fc"] == 105 and request["channel_balance"] == 2, request
    assert "fs" not in request and "jamesdsp" not in request and "head_ms" not in request, request

    # Headphone compensation on: mic deviation correction is locked and unchecked.
    adv_switch(page, "correction", True)
    assert disabled(page, "#ba-mic-deviation") and not page.locator("#ba-mic-deviation").is_checked()
    assert page.locator("#ba-mic-row").get_attribute("title")
    page.locator("#ba-interactive-plots").check()
    disclosure(page, "headphone", False)
    page.locator("#ba-mic-deviation").check()
    assert not disabled(page, "#ba-mic-strength")
    disclosure(page, "headphone", True)
    assert disabled(page, "#ba-mic-deviation") and not page.locator("#ba-mic-deviation").is_checked()
    request = brir_request(page)
    assert request["interactive_plots"] is True and request["microphone_deviation_correction"] is False, request
    disclosure(page, "headphone", False)
    assert page.locator("#ba-mic-deviation").is_checked(), "the choice returns when the lock lifts"
    disclosure(page, "headphone", True)

    adv_switch(page, "time", True)
    page.locator("#ba-decay-per-channel").check()
    assert disabled(page, "#ba-decay") and page.locator("#ba-decay-channels").is_visible()
    page.locator("#ba-decay-FL").fill("300")
    adv_switch(page, "output", True)
    page.locator("#adv-panel-output .file-opt", has_text="jamesdsp.wav").click()
    request = brir_request(page)
    assert request["decay"] == {"FL": 0.3} and request["head_ms"] == 1.0 and request["jamesdsp"] is True, request
    assert request["fs"] is None and request["output_truehd_layouts"] is False, request

    # A tab switched off keeps its values but sends none of them.
    adv_switch(page, "tone", False)
    assert page.locator("#adv-tab-tone").get_attribute("class").count("is-off") == 1
    assert page.locator("#ba-bass-gain").input_value() == "4"
    request = brir_request(page)
    assert not {"bass_boost_gain", "target_level", "channel_balance"} & request.keys(), request
    adv_switch(page, "tone", True)
    page.locator("#adv-reset-tone").click()
    assert page.locator("#ba-bass-gain").input_value() == "0" and page.locator("#ba-target-level").input_value() == ""
    assert page.locator("#ba-balance").input_value() == "none" and disabled(page, "#ba-bass-fc")
    page.locator("#ba-bass-gain").fill("3")
    adv_switch(page, "tone", False)

    # Arrow keys move between tabs.
    page.locator("#adv-tab-tone").focus()
    page.keyboard.press("ArrowRight")
    assert page.locator("#adv-tab-time").get_attribute("aria-selected") == "true"
    assert page.evaluate("document.activeElement.id") == "adv-tab-time"
    page.keyboard.press("End")
    assert page.locator("#adv-panel-correction").is_visible() and not page.locator("#adv-panel-time").is_visible()

    # Switching skins carries the values: tabs that are off hand Stable their defaults.
    navigate(page, "settings")
    page.locator("#sf-skin").select_option("stable")
    page.wait_for_function("document.documentElement.dataset.skin === 'stable'")
    if page.locator("#job-modal").is_visible():  # Stable shows the finished job in its dialog
        page.locator("#job-modal-close").click()
    navigate(page, "processing")
    assert "open" in page.locator("#dis-advanced").get_attribute("class")
    assert page.locator("#bf-jamesdsp").is_checked() and page.locator("#bf-bass-gain").input_value() == "0"
    assert page.locator("#bf-decay-per-channel").is_checked() and page.locator("#bf-decay-FL").input_value() == "300"
    page.locator("#bf-tilt").fill("1.5")
    navigate(page, "settings")
    page.locator("#sf-skin").select_option("studio")
    page.wait_for_function("document.documentElement.dataset.skin === 'studio'")
    navigate(page, "processing")
    assert page.locator("#adv-studio .seg-btn.is-off").count() == 0
    assert page.locator("#ba-tilt").input_value() == "1.5" and page.locator("#ba-jamesdsp").is_checked()
    assert not errors, errors
    context.close()

    # Every language fits: no tab strip or panel wider than the card.
    for language in ALL_LANGUAGES:
        context, page, errors = open_page(browser, "studio", "light", language, "idle")
        navigate(page, "processing")
        for tab in ADV_TABS:
            adv_switch(page, tab, True)
            if tab == "time":
                page.locator("#ba-decay-per-channel").check()
            overflow = page.evaluate("""() => [...document.querySelectorAll('#adv-studio, #adv-studio .adv-panel:not([hidden]) *')]
                .filter(n => !n.closest('.sr-only'))
                .filter(n => n.offsetParent && n.scrollWidth > n.clientWidth + 1 && getComputedStyle(n).overflowX !== 'visible'
                  || n.getBoundingClientRect && n.offsetParent && n.getBoundingClientRect().right > document.querySelector('#adv-studio').getBoundingClientRect().right + 1)
                .map(n => n.id || n.className || n.tagName)""")
            assert not overflow, (language, tab, overflow)
        assert page.locator("#adv-studio .seg").bounding_box()["height"] <= 42, language
        assert not errors, errors
        context.close()
    print("Gallery advanced checks: per-tab requests, locks, reset, keyboard, skin carry-over, 9-language layout OK", flush=True)


def dialog_checks(browser):
    """WKWebView refuses window.confirm, which left the record buttons dead on
    macOS. The screen's own dialog keeps focus, cancels on Escape and returns
    focus to the button, and only OK starts the recording."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "darwin")
    navigate(page, "recorder")
    starts = "galleryCalls.filter(c => c.method === 'start_recording').length"
    button = page.locator("#btn-record-headphones")
    button.click()
    page.locator("#ask-modal:not([hidden])").wait_for()
    assert page.locator("#ask-modal [role=alertdialog]").get_attribute("aria-modal") == "true"
    assert page.evaluate("document.activeElement.id") == "ask-modal-ok"
    page.keyboard.press("Tab")
    assert page.evaluate("document.activeElement.id") == "ask-modal-cancel"
    page.keyboard.press("Tab")
    assert page.evaluate("document.activeElement.id") == "ask-modal-ok"
    page.keyboard.press("Escape")
    page.locator("#ask-modal").wait_for(state="hidden")
    assert page.evaluate("document.activeElement.id") == "btn-record-headphones"
    button.click()
    answer(page, ok=False)
    assert page.evaluate(starts) == 0
    page.locator("#btn-start-recording").click()
    message = answer(page)
    assert "{" not in message and message.strip(), message
    page.wait_for_function(f"{starts} === 1")
    assert native_dialogs(page) == 0
    assert not errors, errors
    context.close()
    print("Gallery dialog checks: own dialog, focus, Escape, Cancel, OK OK", flush=True)


def job_run_checks(browser):
    """Every job follows one poll loop (jobs.js followJob): the update download,
    a job still running when the page loads, and a poll the bridge drops."""
    polls = "galleryCalls.filter(c => c.method === 'poll_job').length"
    context, page, errors = open_page(browser, "studio", "dark", "en", "update")
    navigate(page, "info")
    page.locator("#btn-check-updates").click()
    page.locator("#update-modal:not([hidden])").wait_for()
    page.locator("#update-now").click()
    page.locator("#update-restart:not([hidden])").wait_for()
    assert page.locator("#update-close").is_hidden() and page.locator("#update-now").is_hidden()
    assert page.locator("#update-result").inner_text() == "Ready to restart."
    assert page.locator("#update-status").inner_text() == "Downloaded"
    assert page.evaluate("updateState.jobId") is None and page.evaluate(polls) == 2
    assert not errors, errors
    context.close()

    context, page, errors = open_page(browser, "studio", "dark", "en", "resume-update")
    page.locator("#update-restart:not([hidden])").wait_for()
    assert page.locator("#update-now").is_hidden() and page.locator("#update-notes").inner_text() == ""
    assert page.locator("#update-result").inner_text() == "Ready to restart."
    assert not errors, errors
    context.close()

    context, page, errors = open_page(browser, "studio", "dark", "en", "resume-brir")
    page.wait_for_function("state.lastJob?.status === 'succeeded' && state.jobId === null")
    assert page.evaluate("document.querySelector('#brir-alignment').hidden") is False
    # Resumed, so the screen does not know the output folder to open.
    assert page.locator("#btn-open-output").get_attribute("hidden") is not None
    assert page.locator("#btn-generate-brir").is_enabled()
    assert not errors, errors
    context.close()

    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "processing")
    page.evaluate("window.galleryPollThrows = true")
    page.locator("#btn-generate-brir").click()
    page.wait_for_function("galleryCalls.some(c => c.method === 'poll_job') && state.jobId === null")
    # The job is no longer followed and the screen is free again, not stuck busy.
    assert page.evaluate("state.lastJob") is None and page.locator("#btn-generate-brir").is_enabled()
    assert "bridge lost" in page.locator("[data-log]").first.text_content()
    assert not errors, errors
    context.close()
    print("Gallery job run checks: update download, resumed update and BRIR, dropped poll OK", flush=True)


def channel_order_checks(browser):
    """On a Mac an HDMI or DisplayPort output takes LFE on 3 and FC on 4, the
    side pair on 5-6 and the back pair on 7-8 (ADR 0012). The choice shows on
    macOS for layouts with an HDMI order; auto follows the output's hdmi flag,
    the device map shows the order the recording will use, and the request
    carries the choice."""
    standard, hdmi = TRACK_ORDERS["7.1"], HDMI_ORDERS["7.1"]
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "recorder")
    page.locator("#rf-sweep-layout").select_option("7.1")
    # No channel order on Windows; the map shows here only for the 2-channel
    # output's shortage warning (short_output_checks).
    assert page.locator("#rf-channel-order-row").is_hidden()
    assert page.locator("#rf-layout-row").is_visible() and page.locator("#rf-channel-shortage").is_visible()
    page.locator("#btn-start-recording").click()
    answer(page)
    page.wait_for_function("galleryCalls.some(c => c.method === 'start_recording')")
    assert page.evaluate("galleryCalls.find(c => c.method === 'start_recording').args[0].channel_order") == "auto"
    assert not errors, errors
    context.close()

    strings = catalog("en")
    context, page, errors = open_page(browser, "studio", "dark", "en", "darwin")
    navigate(page, "recorder")
    row, auto = page.locator("#rf-channel-order-row"), page.locator("#rf-channel-order-auto")
    slots = lambda: page.locator("#rf-layout-map .layout-ch-label").all_inner_texts()
    assert row.is_hidden()
    page.locator("#rf-sweep-layout").select_option("7.1")
    assert row.is_visible() and page.locator("#rf-layout-row").is_visible()
    assert slots() == hdmi, slots()
    assert page.locator('#rf-layout-map .layout-ch[data-lfe="true"] .layout-ch-num').inner_text() == "3"
    assert auto.inner_text() == strings["hint_channel_order_auto_hdmi"]
    page.locator("#rf-output-device").select_option("Scarlett 18i20 USB")
    assert slots() == standard, slots()
    assert auto.inner_text() == strings["hint_channel_order_auto_standard"]
    page.locator("#rf-channel-order").select_option("hdmi")
    assert auto.is_hidden() and slots() == hdmi
    page.locator("#rf-channel-order").select_option("standard")
    assert slots() == standard
    page.locator("#rf-channel-order").select_option("hdmi")
    page.locator("#btn-start-recording").click()
    answer(page)
    page.wait_for_function("galleryCalls.some(c => c.method === 'start_recording')")
    request = page.evaluate("galleryCalls.find(c => c.method === 'start_recording').args[0]")
    assert request["channel_order"] == "hdmi" and request["sweep"]["tracks"] == "7.1", request
    page.locator("#rf-sweep-layout").select_option("stereo")
    assert row.is_hidden() and page.locator("#rf-layout-row").is_hidden()
    page.locator("#rf-sweep-source").select_option("file")
    play = page.locator("#rf-play")
    play.fill("D:/Sweeps/sweep-seg-FL,FR,FC,BL,BR,SL,SR-7.1-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav")
    assert row.is_visible()
    play.fill("D:/Sweeps/sweep-seg-FL,FR-stereo-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav")
    assert row.is_hidden()
    assert native_dialogs(page) == 0
    assert not errors, errors
    context.close()
    print("Gallery channel order checks: Windows hidden, macOS auto by HDMI flag, map order, request OK", flush=True)


def short_output_checks(browser):
    """An output with fewer channels than the layout still records (the
    maintainer chose a warning over a block): the note names the device and the
    swept speakers that will not play, the device map strikes the channels the
    device lacks, the record button carries the warning and stays enabled, and
    the confirmation repeats it. Speakers within the device bring no warning."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "darwin")
    navigate(page, "recorder")
    note, record = page.locator("#rf-channel-shortage"), page.locator("#btn-start-recording")
    struck = lambda: page.locator('#rf-layout-map .layout-ch[data-missing="true"] .layout-ch-slot').all_inner_texts()
    assert note.is_hidden() and record.get_attribute("data-warn") is None
    page.locator("#rf-sweep-layout").select_option("7.1.4")
    text = note.inner_text()
    assert note.is_visible() and "DENON-AVR" in text and "TFL, TFR, TBL, TBR" in text and "9" in text and "12" in text, text
    assert struck() == ["TFL", "TFR", "TBL", "TBR"], struck()
    assert record.get_attribute("data-warn") == "true" and record.is_enabled()
    record.click()
    answer(page)  # the setup confirmation
    # The service asks for the short output (confirm_warnings), worded like the note.
    assert answer(page) == text
    page.wait_for_function("galleryCalls.filter(c => c.method === 'start_recording').length === 2")
    assert page.evaluate("galleryCalls.filter(c => c.method === 'start_recording').at(-1).args[0].confirm_warnings") is True
    page.wait_for_function("!document.querySelector('#btn-start-recording').disabled")
    page.locator("#rf-sweep-speakers").fill("FL,FR")
    assert note.is_hidden() and record.get_attribute("data-warn") is None
    assert struck() == ["TFL", "TFR", "TBL", "TBR"]  # the map still shows what the device lacks
    page.locator("#rf-layout-use-all").click()
    assert note.is_visible()
    page.locator("#rf-output-device").select_option("Scarlett 18i20 USB")
    assert note.is_hidden() and struck() == []
    assert native_dialogs(page) == 0 and not errors, errors
    context.close()

    # Windows, a stereo output and 7.1: the map appears for the warning alone.
    context, page, errors = open_page(browser, "studio", "dark", "ko", "idle")
    navigate(page, "recorder")
    page.locator("#rf-sweep-layout").select_option("7.1")
    text = page.locator("#rf-channel-shortage").inner_text()
    assert "Speakers (USB Audio)" in text and "FC, BL, BR, SL, SR" in text, text
    assert page.locator("#rf-layout-row").is_visible()
    assert struck() == ["FC", "—", "BL", "BR", "SL", "SR"], struck()
    assert not errors, errors
    context.close()
    print("Gallery short output checks: note, struck channels, warned record button, confirmation, quiet within the device OK", flush=True)


def recording_cancel_checks(browser):
    """A running recording can be cancelled: from the page header in Studio,
    from the job dialog in Stable; the status then says nothing was saved."""
    strings = catalog("en")
    status = ("[...document.querySelectorAll('[data-rec-status]')]"
              ".some(node => node.textContent.includes(%s))" % json.dumps(strings["recording_status_cancelled"]))
    context, page, errors = open_page(browser, "studio", "dark", "en", "recording-running")
    navigate(page, "recorder")
    cancel = page.locator("#btn-cancel-recording")
    assert cancel.is_hidden()
    page.locator("#btn-record-headphones").click()
    answer(page)
    cancel.wait_for(state="visible")
    cancel.click()
    page.wait_for_function("galleryCalls.some(c => c.method === 'cancel_job')")
    page.wait_for_function(status)
    cancel.wait_for(state="hidden")
    assert not errors, errors
    context.close()

    context, page, errors = open_page(browser, "stable", "dark", "en", "recording-running")
    navigate(page, "recorder")
    page.locator("#btn-record-headphones").click()
    answer(page)
    page.locator("#job-modal-cancel").wait_for(state="visible")
    assert page.locator("#btn-cancel-recording").is_hidden()
    page.locator("#job-modal-cancel").click()
    page.wait_for_function("galleryCalls.some(c => c.method === 'cancel_job')")
    page.wait_for_function(status)
    assert not errors, errors
    context.close()
    print("Gallery recording cancel checks: Studio header, Stable dialog, cancelled status OK", flush=True)


def layout_checks(browser):
    """Immersive layouts (ADR 0007): the recorder shows which speaker code each
    device channel plays; choosing any layout fills in its speakers, which name
    the recording; the output options send
    layout_files as auto, none or the formats forced with missing speakers."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "recorder")
    assert not page.locator("#rf-layout-row").is_visible()
    layout = page.locator("#rf-sweep-layout")
    assert layout.locator('option[value="22.2"]').inner_text() == "NHK 22.2"
    layout.select_option("22.2")
    assert page.locator("#rf-layout-row").is_visible()
    items = page.locator("#rf-layout-map .layout-ch")
    assert items.count() == len(NHK_22_2)
    first = items.nth(0)
    assert [first.locator(cls).inner_text() for cls in (".layout-ch-num", ".layout-ch-label", ".layout-ch-slot")] == ["1", "FL", "WL"]
    assert items.nth(3).get_attribute("data-lfe") == "true" and items.nth(3).locator(".layout-ch-slot").inner_text() == "—"
    assert items.nth(6).locator(".layout-ch-slot").inner_text() == "FL"
    # Choosing a layout fills Speakers with all of it; the button restores that after an edit.
    speakers = page.locator("#rf-sweep-speakers")
    expected = ",".join(LAYOUT_SPEAKERS["22.2"])
    assert speakers.input_value() == expected
    speakers.fill("WL,WR")
    page.locator("#rf-layout-use-all").click()
    assert speakers.input_value() == expected
    # 7.1 has no channel map of its own (the mock's 2-channel output shows one only
    # with the shortage warning), and still names the recording after its seven speakers.
    layout.select_option("7.1")
    assert page.locator("#rf-layout-row").is_visible() == page.locator("#rf-channel-shortage").is_visible()
    assert speakers.input_value() == "FL,FR,FC,BL,BR,SL,SR"
    page.wait_for_function("document.getElementById('rf-resolved-path').textContent.includes('FL,FR,FC,BL,BR,SL,SR.wav')")
    layout.select_option("stereo")
    assert not page.locator("#rf-layout-row").is_visible()
    assert speakers.input_value() == "FL,FR"

    navigate(page, "processing")
    assert "layout_files" not in brir_request(page)
    adv_switch(page, "output", True)
    assert brir_request(page)["layout_files"] == "auto"
    # Each mode explains what it writes in the row's tooltip; the format list opens
    # only when the user asks for formats with speakers missing, and its picks count only there.
    row = page.locator("#ba-layout-files-row")
    pick = row.locator(".layout-force-pick")
    mode = page.locator("#ba-layout-files")
    layout_tip = lambda: page.locator("#ba-layout-files-tip").text_content()
    assert layout_tip() == page.evaluate("t('hint_layout_files_auto')") and not pick.is_visible()
    assert page.locator("#ba-layout-files").get_attribute("aria-describedby") == "ba-layout-files-tip"
    mode.select_option("listed")
    assert pick.is_visible() and layout_tip() == page.evaluate("t('hint_layout_files')")
    assert brir_request(page)["layout_files"] == "auto"
    pick.locator(".file-opt", has_text="atmos_24.1.10.wav").click()
    pick.locator(".file-opt", has_text="dtsx_30.2.wav").click()
    assert brir_request(page)["layout_files"] == "24.1.10,30.2"
    mode.select_option("auto")
    assert not pick.is_visible() and brir_request(page)["layout_files"] == "auto"
    mode.select_option("none")
    assert layout_tip() == page.evaluate("t('hint_layout_files_none')") and not pick.is_visible()
    assert disabled(page, "#ba-layout-force-5")
    assert brir_request(page)["layout_files"] == "none"
    page.locator("#adv-reset-output").click()
    assert mode.input_value() == "auto" and not pick.is_visible()
    assert not page.locator("#ba-layout-force-5").is_checked()
    assert brir_request(page)["layout_files"] == "auto"
    assert not errors, errors
    context.close()
    print("Gallery layout checks: recorder channel map, layout speakers, use-all, layout_files auto/none/forced OK", flush=True)


def sofa_checks(browser):
    """ADR 0019: the SOFA file and the headphone EQ split. The split needs the
    SOFA file and headphone compensation; a locked box keeps its tick and is
    not sent; Studio sends both only with the Output tab on."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "processing")
    request = brir_request(page)
    assert "sofa" not in request and "sofa_split_headphone_eq" not in request, request
    adv_switch(page, "output", True)
    disclosure(page, "headphone", True)
    request = brir_request(page)
    assert request["sofa"] is False and request["sofa_split_headphone_eq"] is False, request
    assert disabled(page, "#ba-sofa-split")
    assert page.locator("#ba-sofa-split-row").get_attribute("title") == page.evaluate("t('tooltip_sofa_split_locked')")
    assert page.locator("#ba-sofa-row").get_attribute("title") == page.evaluate("t('tooltip_sofa')")
    page.locator("#ba-sofa").check()
    assert not disabled(page, "#ba-sofa-split")
    page.locator("#ba-sofa-split").check()
    request = brir_request(page)
    assert request["sofa"] is True and request["sofa_split_headphone_eq"] is True, request
    # Without headphone compensation the split locks, keeps its tick, and is not sent.
    disclosure(page, "headphone", False)
    assert disabled(page, "#ba-sofa-split") and page.locator("#ba-sofa-split").is_checked()
    request = brir_request(page)
    assert request["sofa"] is True and request["sofa_split_headphone_eq"] is False, request
    disclosure(page, "headphone", True)
    assert not disabled(page, "#ba-sofa-split")
    assert brir_request(page)["sofa_split_headphone_eq"] is True
    page.locator("#ba-sofa").uncheck()
    assert disabled(page, "#ba-sofa-split")
    request = brir_request(page)
    assert request["sofa"] is False and request["sofa_split_headphone_eq"] is False, request
    page.locator("#adv-reset-output").click()
    assert not page.locator("#ba-sofa").is_checked() and not page.locator("#ba-sofa-split").is_checked()
    assert not errors, errors
    context.close()

    context, page, errors = open_page(browser, "stable", "dark", "ko", "idle")
    navigate(page, "processing")
    disclosure(page, "advanced", True)
    disclosure(page, "headphone", True)
    payload = page.evaluate("gatherBrirPayload()")
    assert payload["sofa"] is False and payload["sofa_split_headphone_eq"] is False, payload
    assert disabled(page, "#bf-sofa-split")
    page.locator("#bf-sofa").check()
    assert not disabled(page, "#bf-sofa-split")
    page.locator("#bf-sofa-split").check()
    payload = page.evaluate("gatherBrirPayload()")
    assert payload["sofa"] is True and payload["sofa_split_headphone_eq"] is True, payload
    disclosure(page, "headphone", False)
    assert disabled(page, "#bf-sofa-split")
    assert page.evaluate("gatherBrirPayload()")["sofa_split_headphone_eq"] is False
    assert not errors, errors
    context.close()


def fill_lfe_checks(browser):
    """ADR 0013: what the output files carry for unmeasured speakers and the LFE
    channel. Studio sends both only with the Output tab on, Stable always; each
    LFE choice shows its own explanation; reset returns the defaults."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "processing")
    request = brir_request(page)
    assert "missing_speakers" not in request and "lfe_mode" not in request, request
    assert "itd_mode" not in request and "head_radius" not in request, request
    adv_switch(page, "time", True)
    request = brir_request(page)
    assert request["itd_mode"] == "off" and request["head_radius"] is None, request
    page.locator("#ba-itd-mode").select_option("model")
    page.locator("#ba-head-radius").fill("9")
    request = brir_request(page)
    assert request["itd_mode"] == "model" and request["head_radius"] == 9, request
    assert page.locator('#ba-itd-mode-row [data-itd-mode="model"]').is_visible()
    assert not page.locator('#ba-itd-mode-row [data-itd-mode="off"]').is_visible()
    page.locator("#ba-itd-mode").select_option("symmetric")
    assert page.locator('#ba-itd-mode-row [data-itd-mode="symmetric"]').is_visible()
    assert brir_request(page)["itd_mode"] == "symmetric"
    adv_switch(page, "time", False)
    request = brir_request(page)
    assert "head_ms" not in request and "head_mode" not in request and "itd_mode" not in request and "head_radius" not in request, request
    assert page.locator("#ba-head-radius").input_value() == "9"
    adv_switch(page, "time", True)
    page.locator("#adv-reset-time").click()
    assert page.locator("#ba-itd-mode").input_value() == "off" and page.locator("#ba-head-radius").input_value() == ""
    assert page.locator('#ba-itd-mode-row [data-itd-mode="off"]').is_visible()
    request = brir_request(page)
    assert request["itd_mode"] == "off" and request["head_radius"] is None, request
    adv_switch(page, "output", True)
    request = brir_request(page)
    assert request["missing_speakers"] == "silent" and request["lfe_mode"] == "none", request
    # The tooltip's first paragraph explains the chosen mode, the second a measured subwoofer.
    hint_text = {mode: page.evaluate(f"t('hint_lfe_mode_{mode}')") for mode in ("none", "center", "all")}
    measured = page.evaluate("t('hint_lfe_measured')")

    def hints():
        paragraphs = page.locator("#ba-lfe-mode-tip .tip-para").all_text_contents()
        assert len(paragraphs) == 2 and paragraphs[1] == measured, paragraphs
        return [mode for mode, text in hint_text.items() if text == paragraphs[0]]
    assert hints() == ["none"]
    page.locator("#ba-missing-speakers").select_option("neighbor")
    page.locator("#ba-lfe-mode").select_option("all")
    assert hints() == ["all"]
    request = brir_request(page)
    assert request["missing_speakers"] == "neighbor" and request["lfe_mode"] == "all", request
    page.locator("#ba-lfe-mode").select_option("center")
    assert hints() == ["center"] and brir_request(page)["lfe_mode"] == "center"
    page.locator("#adv-reset-output").click()
    assert page.locator("#ba-missing-speakers").input_value() == "silent"
    assert page.locator("#ba-lfe-mode").input_value() == "none" and hints() == ["none"]
    assert not errors, errors
    context.close()

    context, page, errors = open_page(browser, "stable", "dark", "ko", "idle")
    navigate(page, "processing")
    disclosure(page, "advanced", True)
    payload = page.evaluate("gatherBrirPayload()")
    assert payload["missing_speakers"] == "silent" and payload["lfe_mode"] == "none", payload
    assert payload["itd_mode"] == "off" and payload["head_radius"] is None, payload
    page.locator("#bf-itd-mode").select_option("model")
    page.locator("#bf-head-radius").fill("9")
    payload = page.evaluate("gatherBrirPayload()")
    assert payload["itd_mode"] == "model" and payload["head_radius"] == 9, payload
    assert page.locator('#bf-itd-mode-row [data-itd-mode="model"]').is_visible()
    assert not page.locator('#bf-itd-mode-row [data-itd-mode="off"]').is_visible()
    page.locator("#bf-missing-speakers").select_option("neighbor")
    page.locator("#bf-lfe-mode").select_option("all")
    assert page.locator("#bf-lfe-mode-tip .tip-para").all_text_contents() == [
        page.evaluate("t('hint_lfe_mode_all')"), page.evaluate("t('hint_lfe_measured')")]
    payload = page.evaluate("gatherBrirPayload()")
    assert payload["missing_speakers"] == "neighbor" and payload["lfe_mode"] == "all", payload
    assert not errors, errors
    context.close()
    print("Gallery fill/LFE checks: Studio sends only with Output on, Stable always, LFE hints per choice, reset OK", flush=True)


def itd_checks(browser):
    """ADR 0014: report lifecycle, service defaults and folder-scoped references,
    including headphone requests without replacing the speaker references."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "processing")
    page.evaluate("state.brirDefaults = {itd_mode: 'model', head_radius: 9}; applyTimeDefaults(); applyStrings()")
    for prefix in ("bf", "ba"):
        assert page.locator(f"#{prefix}-itd-mode").input_value() == "model"
        assert page.locator(f"#{prefix}-head-radius").input_value() == "9"
    adv_switch(page, "time", True)
    page.locator("#ba-itd-mode").select_option("symmetric")
    page.locator("#ba-head-radius").fill("10")
    page.locator("#adv-reset-time").click()
    request = brir_request(page)
    assert request["itd_mode"] == "model" and request["head_radius"] == 9, request
    page.evaluate("state.brirDefaults = {}; applyTimeDefaults(); applyStrings()")
    assert page.locator("#ba-itd-mode").input_value() == "off"
    assert page.locator("#ba-head-radius").input_value() == ""
    page.locator("#brir-alignment:not([hidden])").wait_for()
    assert page.locator("#brir-alignment-rows tr").count() == 7
    assert page.locator("#brir-alignment .align-flag.warn").count() == 3
    assert "-13.5 dB" in page.locator("#brir-alignment-summary").inner_text()
    # Issue #339: the averaged recordings and their spread, wide bands flagged.
    page.locator("#brir-hp-average:not([hidden])").wait_for()
    assert page.locator("#brir-hp-average-files li").count() == 3
    assert page.locator("#brir-hp-average-rows tr").count() == 5
    assert page.locator("#brir-hp-average .hp-spread-wide").count() == 4
    # Issue #338: the low-end warning names the worst ear and the pre-response that fixes it.
    page.locator("#brir-low-end:not([hidden])").wait_for()
    assert page.locator("#brir-low-end-rows tr").count() == 2
    assert page.locator("#brir-low-end .low-end-over").count() == 4
    body = page.locator("#brir-low-end-body").inner_text()
    assert "FR" in body and "-3.7" in body and "20.0" in body and "19.0" in body, body
    page.locator("#ba-head-mode").select_option("extend")
    assert brir_request(page)["head_mode"] == "extend"
    page.locator("#adv-reset-time").click()
    assert brir_request(page)["head_mode"] == "warn"
    page.wait_for_function("state.jobId === null && !document.querySelector('#btn-generate-brir').disabled")
    page.locator("#brir-low-end:not([hidden])").wait_for()
    page.evaluate("window.galleryBrirStatus = 'running'")
    page.locator("#btn-generate-brir").click()
    page.wait_for_function("state.jobId !== null && document.querySelector('#brir-alignment').hidden")
    page.evaluate("window.galleryBrirStatus = 'succeeded'")
    page.locator("#brir-alignment:not([hidden])").wait_for()
    for status in ("failed", "cancelled"):
        page.evaluate("status => { window.galleryBrirStatus = status; }", status)
        page.locator("#btn-generate-brir").click()
        page.wait_for_function("status => state.lastJob?.status === status && state.jobId === null", arg=status)
        assert page.locator("#brir-alignment").is_hidden()
        assert page.locator("#brir-low-end").is_hidden()
        assert page.locator("#brir-hp-average").is_hidden()

    # Missing older fields become null; headphone measurements never replace
    # the session's speaker references, and a different folder sees none.
    page.evaluate("""() => {
      const direct = {fs: 48000, left: [0, 0.5, -0.25], right: [0, 0.25, -0.125]};
      const measurements = [{speaker: 'FL', peak_db: -12, snr_db: 60, itd_us: 250, lf_ild_db: -6.5, direct},
        {speaker: 'FR', peak_db: -12, snr_db: 60, itd_us: -250}];
      // A retake replaces the old window, including clearing it when absent.
      rememberMeasurements({mode: 'speakers', record_dir: 'data/my_hrir',
        measurements: measurements.map(item => ({...item, direct: {fs: 48000, left: [1], right: [-1]}}))});
      rememberMeasurements({mode: 'speakers', record_dir: 'data/my_hrir', measurements});
      rememberMeasurements({mode: 'headphones', record_dir: 'data/my_hrir',
        measurements: [{...measurements[0], lf_ild_db: 7, direct: null}]});
    }""")
    refs = page.evaluate("gatherRecordingPayload('headphones').reference_measurements")
    assert [(item["speaker"], item["lf_ild_db"]) for item in refs] == [("FL", -6.5), ("FR", None)], refs
    assert refs[0]["direct"] == {"fs": 48000, "left": [0, 0.5, -0.25], "right": [0, 0.25, -0.125]}, refs
    assert refs[1]["direct"] is None, refs
    assert page.evaluate("gatherRecordingPayload('speakers').reference_measurements") == refs
    assert page.evaluate("state.takeMeasurements[folderKey('data/my_hrir')][1].lf_ild_db") is None
    assert page.evaluate("state.takeMeasurements[folderKey('data/my_hrir')][1].direct") is None
    assert "direct" not in page.evaluate("gatherRecordingPayload('headphones')")
    navigate(page, "recorder")
    page.locator("#btn-record-headphones").click()
    answer(page)
    page.wait_for_function("state.lastJob?.kind === 'recording' && state.jobId === null")
    sent = page.evaluate("galleryCalls.filter(c => c.method === 'start_recording').at(-1).args[0]")
    assert sent["mode"] == "headphones" and sent["reference_measurements"] == refs, sent
    page.locator("#rf-record-dir").fill("data/other_hrir")
    assert page.evaluate("gatherRecordingPayload('headphones').reference_measurements") == []
    assert page.evaluate("gatherRecordingPayload('speakers').reference_measurements") == []
    page.locator("#rf-record-dir").fill("data/my_hrir")
    assert page.evaluate("gatherRecordingPayload('speakers').reference_measurements") == refs
    assert not errors, errors
    context.close()
    print("Gallery ITD checks: defaults, reset, report success/start/failure/cancel, warning badges, headphone references OK", flush=True)


def guided_checks(browser):
    """Head-turn measurement: each step's turn, ear and diagram; a step records
    its speakers with the angles it expects after a countdown; a clean step moves
    on, a warned one stays with the service's warning; the countdown cancels."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "recorder")
    assert not page.locator("#gd-body").is_visible()
    page.locator("#gd-setup").select_option("stereo")
    # 7.1 stays the default target although 9.1 comes after it.
    assert page.locator("#gd-target option").all_text_contents() == ["5.1", "7.1", "9.1"]
    assert page.locator("#gd-target").input_value() == "7.1"
    page.locator("#gd-target").select_option("9.1")
    assert page.locator("#gd-steps .gd-step").count() == 6
    page.locator("#gd-target").select_option("7.1")
    steps = page.locator("#gd-steps .gd-step")
    assert steps.count() == 5
    assert page.locator("#gd-turn").inner_text() == "Face the point midway between the two speakers."
    assert page.locator('#gd-diagram .gd-spk[data-on="true"]').count() == 2
    assert page.locator("#gd-diagram .gd-spk-label").all_text_contents() == ["FL", "FR"]
    page.evaluate("document.getElementById('guided-card').dataset.countdown = '0'")
    starts = "galleryCalls.filter(c => c.method === 'start_recording')"
    page.locator("#btn-gd-record").click()
    page.wait_for_function(f"{starts}.length === 1")
    request = page.evaluate(f"{starts}.at(-1).args[0]")
    assert request["sweep"]["speakers"] == "FL,FR" and request["sweep"]["tracks"] == "stereo", request
    assert request["expected_azimuths"] == {"FL": 30, "FR": -30} and request["append"] is False, request
    assert "play_path" not in request, request
    page.wait_for_function("document.querySelectorAll('#gd-steps .gd-step')[0].dataset.status === 'ok'")
    assert steps.nth(1).get_attribute("aria-current") == "step"
    assert page.locator("#gd-turn").inner_text() == "Turn around so the speakers are behind you."
    assert sorted(page.locator("#gd-diagram .gd-spk-label").all_text_contents()) == ["BL", "BR"]
    page.locator("#btn-gd-record").click()
    page.wait_for_function(f"{starts}.length === 2")
    references = page.evaluate(f"{starts}.at(-1).args[0]")["reference_measurements"]
    assert [(item["speaker"], item["azimuth"]) for item in references] == [("FL", 30), ("FR", -30)], references
    assert all(item["lf_ild_db"] == -6.5 for item in references), references
    for item, azimuth in zip(references, (30, -30), strict=True):
        assert item["direct"] == {"fs": 48000, "left": [0, azimuth / 180, -0.25],
                                  "right": [0, 0.125, -azimuth / 180]}, references
    page.wait_for_function("document.querySelectorAll('#gd-steps .gd-step')[1].dataset.status === 'warning'")
    assert steps.nth(1).get_attribute("aria-current") == "step"
    warning = page.locator('#gd-checks .gd-check[data-severity="warning"]')
    assert "170°" in warning.inner_text() and "150°" in warning.inner_text(), warning.inner_text()
    assert "170°" in page.locator("#view-recorder [data-log]").inner_text()
    # Steps belong to their folder: another folder starts with nothing recorded.
    page.locator("#rf-record-dir").fill("data/other_hrir")
    assert steps.nth(0).get_attribute("data-status") == "todo"
    page.locator("#rf-record-dir").fill("data/my_hrir")
    assert steps.nth(0).get_attribute("data-status") == "ok"
    # A recording started by hand during the countdown is not taken for the step.
    page.evaluate("document.getElementById('guided-card').dataset.countdown = '1'")
    page.locator("#btn-gd-record").click()
    page.evaluate("state.jobId = 'started-by-hand'")
    page.wait_for_timeout(1500)
    assert page.evaluate(f"{starts}.length") == 2
    assert page.evaluate("state.guided.pending") is None
    page.evaluate("state.jobId = null")
    assert steps.nth(1).get_attribute("data-status") == "warning"
    page.locator("#btn-gd-next").click()
    assert page.locator("#gd-turn").inner_text() == "Turn 60° to your right."
    assert page.locator("#gd-ear").inner_text() == "Turn so your left ear points toward the left speaker."
    assert page.locator('#gd-diagram .gd-spk[data-on="true"]').count() == 1
    page.evaluate("document.getElementById('guided-card').dataset.countdown = '3'")
    page.locator("#btn-gd-record").click()
    assert page.locator("#gd-countdown").is_visible() and "3" in page.locator("#gd-countdown").inner_text()
    page.locator("#btn-gd-cancel").click()
    assert not page.locator("#gd-countdown").is_visible() and page.locator("#btn-gd-record").is_visible()
    page.wait_for_timeout(1200)
    assert page.evaluate(f"{starts}.length") == 2
    page.locator("#gd-setup").select_option("mono")
    assert page.locator("#gd-steps .gd-step").count() == 7
    assert page.locator("#gd-turn").inner_text() == "Face the speaker."
    page.locator("#btn-gd-next").click()
    assert page.locator("#gd-turn").inner_text() == "Turn 30° to your right."
    assert page.locator("#gd-plays").inner_text() == "FL (30° left)"
    page.locator("#gd-setup").select_option("")
    assert not page.locator("#gd-body").is_visible()
    assert not errors, errors
    context.close()
    print("Gallery guided checks: steps, turn and ear text, diagram, request angles, countdown, warnings OK", flush=True)


def polarity_take(page):
    """Show both speaker-polarity warnings through the recording result."""
    navigate(page, "recorder")
    page.locator("#gd-setup").select_option("stereo")
    page.locator("#gd-steps .gd-step").nth(2).click()  # SL
    page.evaluate("document.getElementById('guided-card').dataset.countdown = '0'")
    page.locator("#btn-gd-record").click()
    page.wait_for_function("document.querySelectorAll('#gd-steps .gd-step')[2].dataset.status === 'warning'")
    warnings = page.locator('#gd-checks .gd-check[data-severity="warning"]')
    assert warnings.count() == 2
    polarity, split = warnings.all_text_contents()
    assert all(value in polarity for value in ("SL", "3", "0.78")), polarity
    assert all(value in split for value in ("FL", "FC", "1.00")), split
    assert "{" not in polarity + split and "record_check_" not in polarity + split
    log = page.locator("#view-recorder [data-log]").inner_text()
    assert polarity in log and split in log, log
    page.locator("#gd-checks").scroll_into_view_if_needed()


def polarity_checks(browser):
    for language in LANGUAGES:
        context, page, errors = open_page(browser, "studio", "dark", language, "polarity")
        polarity_take(page)
        assert not errors, errors
        context.close()
    print("Gallery polarity checks: direct windows round-trip, missing windows null, retakes, folder/headphone isolation, "
          "both warnings in English/Korean OK", flush=True)


def room_phase_checks(browser):
    """Virtual room tuning: its own rows replace the Room EQ rows, the timing
    limit is an eight-stop slider in Studio and one checkbox in Stable, the
    rows it governs (room facts, delay) follow it, a skin switch keeps its
    meaning, and only tuning mode sends the room_tuning_* fields."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "processing")
    disclosure(page, "room", True)
    eq_rows = ("#bf-room-range-row", "#bf-room-max-boost-row", "#bf-fr-combination-row")
    tuning_rows = ("#bf-room-tuning-max-boost-row", "#bf-room-tuning-curtain-row", "#bf-room-tuning-level-match-row",
                   'button.info-tip[aria-describedby="bf-room-phase-limit-tip"]')
    facts = ("#bf-room-volume-row", "#bf-schroeder-freq-row")

    def shown(selectors):
        return [page.locator(selector).is_visible() for selector in selectors]

    request = brir_request(page)
    assert request["room_mode"] == "eq" and not any(key.startswith("room_tuning") for key in request), request
    assert all(shown(eq_rows + facts)) and not any(shown(tuning_rows + ("#bf-room-tuning-delay-row",)))
    # The mode and range tooltips follow the choice.

    def tip_text(tip):
        return page.locator(f"#{tip}").text_content()

    assert tip_text("bf-room-mode-tip") == page.evaluate("t('tooltip_room_mode_eq')")
    page.locator("#bf-room-range").select_option("modes")
    assert tip_text("bf-room-range-tip") == page.evaluate("t('tooltip_room_range_modes')")
    page.locator("#bf-room-range").select_option("schroeder")

    page.locator("#bf-room-mode-tuning").click()
    assert tip_text("bf-room-mode-tip") == page.evaluate("t('tooltip_room_mode_tuning')")
    slider = page.locator("#bf-room-phase-limit")
    assert slider.is_visible() and not page.locator("#bf-room-phase-schroeder").is_visible()
    assert all(shown(tuning_rows)) and not any(shown(eq_rows + facts))
    assert slider.input_value() == "7" and page.locator("#bf-room-tuning-delay-row").is_visible()
    request = brir_request(page)
    assert request["room_tuning_phase_limit"] == "full" and request["room_tuning_delay"] == 10, request
    assert request["room_tuning_max_boost"] == 6 and request["room_tuning_curtain"] == 300, request
    assert request["room_tuning_level_match"] is True, request
    assert not {"room_range", "room_max_boost", "fr_combination_method", "room_volume", "schroeder_freq"} & request.keys(), request

    named = {"off": "option_room_tuning_phase_off", "schroeder": "option_room_tuning_phase_schroeder",
             "full": "option_room_tuning_phase_full"}
    for stop, limit in enumerate(("off", "schroeder", 500, 1000, 2000, 5000, 10000, "full")):
        slider.focus()  # Generate takes the focus
        page.keyboard.press("Home")
        for _ in range(stop):
            page.keyboard.press("ArrowRight")
        text = page.locator("#bf-room-phase-limit-value").inner_text()
        assert slider.get_attribute("aria-valuetext") == text, stop
        if limit in named:
            assert text == page.evaluate(f"t('{named[limit]}')"), (stop, text)
        assert page.locator("#bf-room-tuning-delay-row").is_visible() == (limit != "off"), stop
        assert all(shown(facts)) == (limit == "schroeder") and any(shown(facts)) == (limit == "schroeder"), stop
        request = brir_request(page)
        assert request["room_tuning_phase_limit"] == limit, (stop, request)
        assert ("room_tuning_delay" in request) == (limit != "off"), (stop, request)
        assert ("room_volume" in request) == (limit == "schroeder"), (stop, request)

    # Automatic delay locks the number and sends "auto"; level matching can be turned off.
    page.locator("#bf-room-tuning-delay-auto").check()
    assert disabled(page, "#bf-room-tuning-delay")
    page.locator("#bf-room-tuning-level-match").uncheck()
    request = brir_request(page)
    assert request["room_tuning_delay"] == "auto" and request["room_tuning_level_match"] is False, request
    page.locator("#bf-room-tuning-delay-auto").uncheck()
    page.locator("#bf-room-tuning-level-match").check()
    assert not disabled(page, "#bf-room-tuning-delay")

    # Defaults arrive as CLI specs: a numeric or named limit, a delay of "auto" or a number as text.
    page.evaluate("state.brirDefaults = {room_mode: 'tuning', room_tuning_phase_limit: '2000', room_tuning_delay: 'auto'};"
                  "applyRoomDefaults()")
    assert slider.input_value() == "4" and page.locator("#bf-room-tuning-delay-auto").is_checked()
    page.evaluate("state.brirDefaults = {room_mode: 'tuning', room_tuning_phase_limit: 'schroeder', room_tuning_delay: '7'};"
                  "applyRoomDefaults()")
    assert slider.input_value() == "1" and page.locator("#bf-room-tuning-delay").input_value() == "7"
    assert not page.locator("#bf-room-tuning-delay-auto").is_checked() and all(shown(facts))
    page.evaluate("state.brirDefaults = {room_mode: 'tuning'}; applyRoomDefaults()")
    assert slider.input_value() == "7" and page.locator("#bf-room-tuning-delay").input_value() == "10"

    def switch(skin):
        navigate(page, "settings")
        page.locator("#sf-skin").select_option(skin)
        page.wait_for_function(f"document.documentElement.dataset.skin === '{skin}'")
        if page.locator("#job-modal").is_visible():  # Stable shows the finished job in its dialog
            page.locator("#job-modal-close").click()
        navigate(page, "processing")

    # Stable runs jobs in a dialog, so its requests are read without starting one.
    def stable_request():
        return page.evaluate("gatherBrirPayload()")

    # Stable shows only whether the limit is the Schroeder stop. A limit it cannot show (Off, a Hz stop) is
    # kept until the checkbox is used, so switching skins never changes what is processed, and the line
    # under the checkbox names it.
    checkbox = page.locator("#bf-room-phase-schroeder")
    current = page.locator("#bf-room-phase-current")
    for stop, limit in ((0, "off"), (1, "schroeder"), (4, 2000), (7, "full")):
        slider.focus()
        page.keyboard.press("Home")
        for _ in range(stop):
            page.keyboard.press("ArrowRight")
        assert not current.is_visible(), stop
        readout = page.locator("#bf-room-phase-limit-value").inner_text()
        switch("stable")
        schroeder = limit == "schroeder"
        assert checkbox.is_visible() and checkbox.is_checked() == schroeder and not slider.is_visible(), stop
        assert page.locator('button.info-tip[aria-describedby="bf-room-phase-schroeder-tip"]').is_visible()
        assert page.locator("#bf-room-tuning-delay-row").is_visible() == (limit != "off"), stop
        assert all(shown(facts)) == schroeder, stop
        assert current.is_visible() == (limit in ("off", 2000)), stop
        if limit in ("off", 2000):  # named as Studio's readout names it
            expected = page.evaluate("(name) => fmt(t('label_room_tuning_phase_current'), {limit: name})", readout)
            assert current.inner_text() == expected and readout in expected, (stop, current.inner_text())
        request = stable_request()
        assert request["room_tuning_phase_limit"] == limit, (stop, request)
        switch("studio")
        assert slider.input_value() == str(stop), stop
    switch("stable")
    assert not current.is_visible()  # the loop ends on the full band
    checkbox.check()
    assert stable_request()["room_tuning_phase_limit"] == "schroeder" and all(shown(facts))
    assert not current.is_visible()
    checkbox.uncheck()
    assert stable_request()["room_tuning_phase_limit"] == "full" and not any(shown(facts))
    assert not current.is_visible()
    checkbox.check()
    assert stable_request()["room_tuning_phase_limit"] == "schroeder" and all(shown(facts))
    page.locator("#bf-room-mode-eq").click()
    request = stable_request()
    assert not any(key.startswith("room_tuning") for key in request) and not checkbox.is_visible(), request
    assert all(shown(eq_rows + facts))
    assert not errors, errors
    context.close()
    print("Gallery room tuning checks: rows per mode and limit, eight stops, auto delay, defaults, Stable checkbox, "
          "skin carry-over OK", flush=True)


def room_tuning2_checks(browser):
    """Virtual room tuning 2 (ADR 0008): its rows replace the other modes' rows,
    the filter shows the latency row only for a custom latency, an empty upper
    band end shows the room facts and sends them, MIMO shows and sends its
    limits, the tooltips follow the choices, bootstrap defaults apply, and only
    tuning 2 sends room_tuning2_* fields. Both skins send the same request."""
    bundle1_rows = ("#bf-room-tuning2-bands-row", "#bf-room-tuning2-dip-limit-row", "#bf-room-tuning2-low-protect-row")
    bundle2_options = ("mode-decay", "lf-align", "hf-phase")
    bundle2_rows = tuple(f"#bf-room-tuning2-{option}-row" for option in bundle2_options)
    fir_hint = "#bf-room-tuning2-fir-hint"
    high_rows = ("#bf-room-tuning2-high-basis-row", "#bf-room-tuning2-high-transition-row")
    volume_hint = "#bf-room-tuning2-high-volume-hint"
    hp_row = "#bf-room-tuning2-input-hp-row"
    t2_rows = ("#bf-room-tuning2-mode-row", "#bf-room-tuning2-max-boost-row", "#bf-room-tuning2-low-row",
               "#bf-room-tuning2-high-row", "#bf-room-tuning-level-match-row", "#bf-room-tuning2-mimo-row") + bundle1_rows + bundle2_rows
    others = ("#bf-room-range-row", "#bf-room-max-boost-row", "#bf-fr-combination-row", "#bf-room-tuning-max-boost-row",
              "#bf-room-tuning-curtain-row", "#bf-room-tuning-delay-row", "#bf-room-phase-limit-row",
              "#bf-room-phase-schroeder-row")
    facts = ("#bf-room-volume-row", "#bf-schroeder-freq-row")
    mimo_rows = ("#bf-room-tuning2-fsiso-row", "#bf-room-tuning2-mimo-low-row",
                 "#bf-room-tuning2-mimo-early-row", "#bf-room-tuning2-mimo-ear-guard-row")
    mimo_keys = {"room_tuning2_fsiso", "room_tuning2_mimo_low", "room_tuning2_mimo_early", "room_tuning2_mimo_ear_guard"}
    latency = "#bf-room-tuning2-latency-row"
    for skin in SKINS:
        context, page, errors = open_page(browser, skin, "dark", "en", "idle")
        navigate(page, "processing")
        disclosure(page, "room", True)

        def shown(selectors, page=page):
            return [page.locator(selector).is_visible() for selector in selectors]

        def tip(name, page=page):
            return page.locator(f"#{name}").text_content()

        def request(page=page):
            return page.evaluate("gatherBrirPayload()")

        for mode in ("eq", "tuning"):
            page.locator(f"#bf-room-mode-{mode}").click()
            assert not any(key.startswith("room_tuning2") for key in request()), (skin, mode)
            assert not any(shown(("#bf-room-tuning2-mode-row", "#bf-room-tuning2-high-row", "#bf-room-tuning2-mimo-row")
                                 + bundle1_rows + bundle2_rows + mimo_rows + high_rows
                                 + (latency, fir_hint, volume_hint, hp_row))), (skin, mode)
        page.locator("#bf-room-mode-tuning2").click()
        assert tip("bf-room-mode-tip") == page.evaluate("t('tooltip_room_mode_tuning2')")
        assert tip("bf-room-tuning-level-match-tip") == page.evaluate("t('tooltip_room_tuning2_level_match')")
        assert tip("bf-room-tuning2-mode-tip") == page.evaluate("t('tooltip_room_tuning2_mode_mixed')")
        assert all(shown(t2_rows + facts)) and not any(shown(others + mimo_rows + (latency, fir_hint))), skin
        sent = request()
        assert sent["room_mode"] == "tuning2" and sent["room_tuning2_mode"] == "mixed", sent
        assert sent["room_tuning2_max_boost"] == 10 and sent["room_tuning2_low"] == 20, sent
        assert sent["room_tuning2_high"] == "auto" and sent["room_tuning2_mimo"] is False, sent
        assert sent["room_tuning_level_match"] is True and {"room_volume", "schroeder_freq"} <= sent.keys(), sent
        assert not (mimo_keys | {"room_range", "room_max_boost", "fr_combination_method", "room_tuning_delay",
                                 "room_tuning_phase_limit", "room_tuning_max_boost", "room_tuning_curtain"}) & sent.keys(), sent
        assert sent["room_tuning2_dip_limit"] is False and sent["room_tuning2_low_protect"] is False, sent
        assert sent["room_tuning2_bands"] == "", sent
        assert all(shown(high_rows + (hp_row,))) and not page.locator(volume_hint).is_visible(), skin
        assert sent["room_tuning2_high_basis"] == "strict" and sent["room_tuning2_high_transition"] == 1, sent
        assert sent["room_tuning2_input_hp"] == "off", sent
        assert page.locator("#bf-room-tuning2-input-hp").get_attribute("placeholder") == page.evaluate(
            "t('placeholder_room_tuning2_off')")
        basis = page.locator("#bf-room-tuning2-high-basis")
        transition = page.locator("#bf-room-tuning2-high-transition")
        hp = page.locator("#bf-room-tuning2-input-hp")
        basis.select_option("lenient")
        assert page.locator(volume_hint).is_visible(), skin
        page.locator("#bf-room-volume").fill("50")
        assert not page.locator(volume_hint).is_visible(), skin
        page.locator("#bf-room-volume").fill("")
        assert page.locator(volume_hint).is_visible(), skin
        page.locator("#bf-schroeder-freq").fill("180")
        assert not page.locator(volume_hint).is_visible(), skin
        page.locator("#bf-schroeder-freq").fill("")
        basis.select_option("strict")
        assert not page.locator(volume_hint).is_visible(), skin
        transition.select_option("4")
        assert page.locator(volume_hint).is_visible() and request()["room_tuning2_high_transition"] == 4, skin
        transition.select_option("1")
        assert not page.locator(volume_hint).is_visible(), skin
        basis.select_option("lenient")
        transition.select_option("2")
        hp.fill("25")
        sent = request()
        assert sent["room_tuning2_high_basis"] == "lenient" and sent["room_tuning2_high_transition"] == 2, sent
        assert sent["room_tuning2_input_hp"] == 25 and page.locator(volume_hint).is_visible(), sent
        for option in bundle2_options:
            control = page.locator(f"#bf-room-tuning2-{option}")
            key = "room_tuning2_" + option.replace("-", "_")
            assert sent[key] is False and not control.is_checked() and control.is_enabled(), (skin, option, sent)
            control.check()
            assert request()[key] is True, (skin, option)
        # PEQ-only keeps the ticks but never sends enabled FIR-only options.
        mode = page.locator("#bf-room-tuning2-mode")
        for value in ("zero", "mixed"):
            mode.select_option(value)
            assert page.locator(fir_hint).is_visible() == (value == "zero"), (skin, value)
            assert all(shown(bundle2_rows)), (skin, value)
            sent = request()
            for option in bundle2_options:
                control = page.locator(f"#bf-room-tuning2-{option}")
                enabled = option == "mode-decay" or value != "zero"
                assert control.is_enabled() == enabled and control.is_checked(), (skin, value, option)
                assert sent["room_tuning2_" + option.replace("-", "_")] is enabled, (skin, value, sent)
        page.locator("#bf-room-tuning2-dip-limit").check()
        page.locator("#bf-room-tuning2-low-protect").check()
        page.locator("#bf-room-tuning2-bands").fill("  1000-3000, 6000-9000  ")
        sent = request()
        assert sent["room_tuning2_dip_limit"] is True and sent["room_tuning2_low_protect"] is True, sent
        assert sent["room_tuning2_bands"] == "1000-3000, 6000-9000", sent
        for other_mode in ("eq", "tuning"):
            page.locator(f"#bf-room-mode-{other_mode}").click()
            assert not any(key.startswith("room_tuning2") for key in request()), (skin, other_mode)
            assert not any(shown(bundle1_rows + bundle2_rows + high_rows + (fir_hint, volume_hint, hp_row))), (skin, other_mode)
        page.locator("#bf-room-mode-tuning2").click()
        assert request()["room_tuning2_bands"] == "1000-3000, 6000-9000"
        assert page.locator("#bf-room-tuning2-dip-limit").is_checked()
        assert page.locator("#bf-room-tuning2-low-protect").is_checked()
        # Only trim here; the service owns validation of the band syntax.
        page.locator("#bf-room-tuning2-bands").fill("  bad band  ")
        assert request()["room_tuning2_bands"] == "bad band"
        page.locator("#bf-room-tuning2-bands").fill("   ")
        assert request()["room_tuning2_bands"] == ""
        for value in ("zero", "linear", "long"):
            mode.select_option(value)
            assert request()["room_tuning2_mode"] == value and not page.locator(latency).is_visible(), (skin, value)
            assert tip("bf-room-tuning2-mode-tip") == page.evaluate(f"t('tooltip_room_tuning2_mode_{value}')"), value
            assert page.locator(fir_hint).is_visible() == (value == "zero"), (skin, value)
            for option in bundle2_options:
                control = page.locator(f"#bf-room-tuning2-{option}")
                enabled = option == "mode-decay" or value != "zero"
                assert control.is_enabled() == enabled and control.is_checked(), (skin, value, option)
                assert request()["room_tuning2_" + option.replace("-", "_")] is enabled, (skin, value, option)
        mode.select_option("custom")
        assert page.locator(latency).is_visible() and not page.locator(fir_hint).is_visible()
        for option in bundle2_options:
            assert page.locator(f"#bf-room-tuning2-{option}").is_enabled(), (skin, option)
            assert request()["room_tuning2_" + option.replace("-", "_")] is True, (skin, option)
        assert tip("bf-room-tuning2-mode-tip") == page.evaluate("t('tooltip_room_tuning2_mode_custom')")
        assert request()["room_tuning2_mode"] == 200
        page.locator("#bf-room-tuning2-latency").fill("60")
        assert request()["room_tuning2_mode"] == 60
        # A manual upper end hides the room facts and disables the basis and the reach
        # (still in view), not the independent high-pass.
        page.locator("#bf-room-tuning2-high").fill("300")
        assert not any(shown(facts + (volume_hint,))) and page.locator(hp_row).is_visible(), skin
        assert all(shown(high_rows)) and disabled(page, "#bf-room-tuning2-high-basis"), skin
        assert disabled(page, "#bf-room-tuning2-high-transition"), skin
        sent = request()
        assert sent["room_tuning2_high"] == 300 and not {"room_volume", "schroeder_freq"} & sent.keys(), sent
        assert sent["room_tuning2_high_basis"] == "lenient" and sent["room_tuning2_high_transition"] == 2, sent
        assert sent["room_tuning2_input_hp"] == 25, sent
        page.locator("#bf-room-tuning2-high").fill("")
        assert all(shown(facts + high_rows + (volume_hint, hp_row))), skin
        assert not disabled(page, "#bf-room-tuning2-high-basis"), skin
        page.locator("#bf-room-tuning2-mimo").check()
        assert all(shown(mimo_rows))
        sent = request()
        assert sent["room_tuning2_mimo"] is True and sent["room_tuning2_fsiso"] == 150, sent
        assert sent["room_tuning2_mimo_low"] == "auto", sent
        early = page.locator("#bf-room-tuning2-mimo-early")
        ear_guard = page.locator("#bf-room-tuning2-mimo-ear-guard")
        assert early.input_value() == "60" and not ear_guard.is_checked(), skin
        assert sent["room_tuning2_mimo_early"] == 60 and sent["room_tuning2_mimo_ear_guard"] is False, sent
        early.fill("")
        assert request()["room_tuning2_mimo_early"] == 60, skin
        early.fill("20")
        ear_guard.check()
        page.locator("#bf-room-tuning2-fsiso").fill("100")
        page.locator("#bf-room-tuning2-mimo-low").fill("40")
        sent = request()
        assert sent["room_tuning2_fsiso"] == 100 and sent["room_tuning2_mimo_low"] == 40, sent
        assert sent["room_tuning2_mimo_early"] == 20 and sent["room_tuning2_mimo_ear_guard"] is True, sent
        for other_mode in ("eq", "tuning"):
            page.locator(f"#bf-room-mode-{other_mode}").click()
            assert not any(shown(mimo_rows)) and not mimo_keys & request().keys(), (skin, other_mode)
        page.locator("#bf-room-mode-tuning2").click()
        assert all(shown(mimo_rows)), skin
        page.locator("#bf-room-tuning2-mimo").uncheck()
        assert not any(shown(mimo_rows)) and not mimo_keys & request().keys(), skin
        page.locator("#bf-room-tuning2-mimo").check()
        assert early.input_value() == "20" and ear_guard.is_checked(), skin
        assert page.locator("#bf-room-tuning2-high").get_attribute("placeholder") == page.evaluate(
            "t('placeholder_room_tuning2_auto')")
        page.evaluate("state.brirDefaults = {room_mode: 'tuning2', room_tuning2_mode: '60', room_tuning2_high: '250',"
                      " room_tuning2_mimo: true, room_tuning2_mimo_low: 'auto', room_tuning2_fsiso: 120,"
                      " room_tuning2_mimo_early: 30, room_tuning2_mimo_ear_guard: true,"
                      " room_tuning2_dip_limit: true, room_tuning2_low_protect: true,"
                      " room_tuning2_mode_decay: true, room_tuning2_lf_align: true, room_tuning2_hf_phase: true,"
                      " room_tuning2_high_basis: 'lenient', room_tuning2_high_transition: 4, room_tuning2_input_hp: '30',"
                      " room_tuning2_bands: '1200-2400'}; applyRoomDefaults()")
        assert mode.input_value() == "custom" and page.locator("#bf-room-tuning2-latency").input_value() == "60"
        assert page.locator("#bf-room-tuning2-high").input_value() == "250" and not any(shown(facts))
        assert page.locator("#bf-room-tuning2-mimo").is_checked()
        assert page.locator("#bf-room-tuning2-mimo-low").input_value() == ""
        assert page.locator("#bf-room-tuning2-fsiso").input_value() == "120"
        assert early.input_value() == "30" and ear_guard.is_checked(), skin
        sent = request()
        assert sent["room_tuning2_mimo_early"] == 30 and sent["room_tuning2_mimo_ear_guard"] is True, sent
        early.fill("")
        assert request()["room_tuning2_mimo_early"] == 30, skin
        assert page.locator("#bf-room-tuning2-dip-limit").is_checked()
        assert page.locator("#bf-room-tuning2-low-protect").is_checked()
        assert page.locator("#bf-room-tuning2-bands").input_value() == "1200-2400"
        assert basis.input_value() == "lenient" and transition.input_value() == "4" and hp.input_value() == "30", skin
        assert request()["room_tuning2_input_hp"] == 30, skin
        page.evaluate("state.brirDefaults.room_tuning2_high_basis = 'unknown';"
                      " state.brirDefaults.room_tuning2_high_transition = 3;"
                      " state.brirDefaults.room_tuning2_input_hp = 'off'; applyRoomDefaults()")
        assert basis.input_value() == "strict" and transition.input_value() == "1" and hp.input_value() == "", skin
        assert request()["room_tuning2_input_hp"] == "off", skin
        page.evaluate("state.brirDefaults.room_tuning2_input_hp = 25; applyRoomDefaults()")
        assert hp.input_value() == "25" and request()["room_tuning2_input_hp"] == 25, skin
        for value in ("zero", "mixed"):
            page.evaluate("value => { state.brirDefaults.room_tuning2_mode = value; applyRoomDefaults(); }", value)
            assert page.locator(fir_hint).is_visible() == (value == "zero"), (skin, value)
            for option in bundle2_options:
                control = page.locator(f"#bf-room-tuning2-{option}")
                enabled = option == "mode-decay" or value != "zero"
                assert control.is_checked() and control.is_enabled() == enabled, (skin, value, option)
                assert request()["room_tuning2_" + option.replace("-", "_")] is enabled, (skin, value, option)
        # Reset directly from zero to verify defaults also remove the disabled state.
        page.evaluate("state.brirDefaults.room_tuning2_mode = 'zero'; applyRoomDefaults()")
        page.evaluate("state.brirDefaults = {}; applyRoomDefaults()")
        assert page.locator("#bf-room-mode-eq").get_attribute("aria-checked") == "true"
        assert mode.input_value() == "mixed" and page.locator("#bf-room-tuning2-high").input_value() == ""
        assert not page.locator("#bf-room-tuning2-mimo").is_checked()
        assert early.input_value() == "60" and not ear_guard.is_checked(), skin
        assert not any(shown(mimo_rows)), skin
        assert not page.locator("#bf-room-tuning2-dip-limit").is_checked()
        assert not page.locator("#bf-room-tuning2-low-protect").is_checked()
        assert page.locator("#bf-room-tuning2-bands").input_value() == ""
        for option in bundle2_options:
            control = page.locator(f"#bf-room-tuning2-{option}")
            assert not control.is_checked() and control.is_enabled(), (skin, option)
        assert basis.input_value() == "strict" and transition.input_value() == "1" and hp.input_value() == "", skin
        assert not any(shown(bundle2_rows + high_rows + (fir_hint, volume_hint, hp_row))), skin
        assert not any(key.startswith("room_tuning2") for key in request()), skin
        page.locator("#bf-room-mode-tuning2").click()
        for option in bundle2_options:
            assert request()["room_tuning2_" + option.replace("-", "_")] is False, (skin, option)
        assert not errors, errors
        context.close()
    print("Gallery room tuning 2 checks: rows per mode, filters and latency, automatic band facts, MIMO limits, "
          "dip limit, low-end protection, extra bands, mode decay, bass arrival, treble phase, FIR-only state, "
          "upper-limit basis and multiplier, volume hint, input high-pass, MIMO early interval and ear guard, "
          "tooltips, defaults, both skins OK", flush=True)


def room_table_checks(browser):
    """The room options table (room.js): every ROOM_FIELDS input and row and every ROOM_ROWS element exists in the
    room correction card, every row of the card is in a table or always shows, and in every mode and every state
    that changes rows (range, timing limit, tuning 2 filter, MIMO, upper band end), a setting is in the request
    exactly when its row shows. Both skins."""
    # The measurement source and the mode switch; the target and microphone calibration rows have no id.
    always = {"bf-room-source-row", "bf-room-mode-row"}
    # The page's own events: a select or checkbox changes, a number or range input is typed or dragged.
    set_value = ("([id, value]) => { const node = document.getElementById(id); node.value = value;"
                 " node.dispatchEvent(new Event(node instanceof HTMLSelectElement ? 'change' : 'input')); }")
    tick = ("([id, on]) => { const node = document.getElementById(id); node.checked = on;"
            " node.dispatchEvent(new Event('change')); }")
    rows_and_request = """() => {
      const request = gatherBrirPayload();
      return {mode: request.room_mode, fields: ROOM_FIELDS.map(field => ({arg: field.arg,
        shown: document.getElementById(`${field.id}-row`).closest('[hidden]') === null, sent: field.arg in request}))};
    }"""
    limits = (("off", 0), ("schroeder", 1), (2000, 4), ("full", 7))
    for skin in SKINS:
        context, page, errors = open_page(browser, skin, "dark", "en", "idle")
        navigate(page, "processing")
        disclosure(page, "room", True)
        tables = page.evaluate("""() => {
          const card = document.getElementById('dis-room');
          const inCard = id => { const node = document.getElementById(id); return node !== null && card.contains(node); };
          return {fields: ROOM_FIELDS.map(field => ({id: field.id, input: inCard(field.id), row: inCard(`${field.id}-row`)})),
            rows: ROOM_ROWS.map(row => ({id: row.id, row: inCard(row.id)})),
            cardRows: Array.from(card.querySelectorAll('[id$="-row"]'), node => node.id)};
        }""")
        missing = [f for f in tables["fields"] if not (f["input"] and f["row"])] + [r for r in tables["rows"] if not r["row"]]
        assert not missing, (skin, missing)
        listed = {f"{f['id']}-row" for f in tables["fields"]} | {r["id"] for r in tables["rows"]} | always
        assert set(tables["cardRows"]) <= listed, (skin, sorted(set(tables["cardRows"]) - listed))
        assert len(tables["fields"]) + len(tables["rows"]) == len(listed - always), (skin, "a row is listed twice")

        sent_somewhere, absent_somewhere, states = set(), set(), []

        def check(mode, state, page=page, skin=skin, sent=sent_somewhere, absent=absent_somewhere, states=states):
            result = page.evaluate(rows_and_request)
            assert result["mode"] == mode, (skin, mode, state, result["mode"])
            wrong = [(f["arg"], f["shown"], f["sent"]) for f in result["fields"] if f["shown"] != f["sent"]]
            assert not wrong, (skin, mode, state, wrong)
            sent.update(f["arg"] for f in result["fields"] if f["sent"])
            absent.update(f["arg"] for f in result["fields"] if not f["sent"])
            states.append(state)

        for range_ in ("schroeder", "legacy"):
            page.locator("#bf-room-mode-eq").click()
            page.evaluate(set_value, ["bf-room-range", range_])
            check("eq", range_)
            page.locator("#bf-room-mode-tuning").click()
            for limit, stop in limits:
                page.evaluate(set_value, ["bf-room-phase-limit", str(stop)])
                check("tuning", (range_, limit))
            page.locator("#bf-room-mode-tuning2").click()
            for filter_ in ("zero", "mixed", "custom"):
                page.evaluate(set_value, ["bf-room-tuning2-mode", filter_])
                for mimo in (False, True):
                    page.evaluate(tick, ["bf-room-tuning2-mimo", mimo])
                    for high in ("", "300"):
                        page.evaluate(set_value, ["bf-room-tuning2-high", high])
                        check("tuning2", (range_, filter_, mimo, high))
        args = page.evaluate("ROOM_FIELDS.map(field => field.arg)")
        # Every setting was both sent and left out somewhere in the matrix, so each row rule was exercised.
        assert set(args) == sent_somewhere == absent_somewhere, (skin, set(args) ^ sent_somewhere, set(args) ^ absent_somewhere)
        assert not errors, errors
        context.close()
    print(f"Gallery room table checks: {len(args)} settings and {len(tables['rows'])} rows in the card, "
          f"every card row listed, sent exactly when shown in {len(states)} states per skin, both skins OK", flush=True)


def room_file_checks(browser):
    """Room measurements from a REW or Dirac Live file (ADR 0010): the file row
    shows only for the file source, Browse asks for the measurement kind, the
    table starts from the file's automatic assignment, a slot and ear claimed
    twice turns both rows red and keeps the job from starting, the request
    carries the table's map, Dirac's ear positions apply to every speaker, a
    missing or unreadable file says so (the reader's message only under
    Details), and the folder source sends no file. Both skins send the same."""
    def request_brir(page):
        request = brir_request(page)
        if page.locator("#job-modal").is_visible():  # Stable shows the job in its dialog
            page.locator("#job-modal-close").click()
        return request

    for skin in SKINS:
        context, page, errors = open_page(browser, skin, "dark", "en", "idle")
        navigate(page, "processing")
        disclosure(page, "room", True)
        assert not page.locator("#bf-room-file-block").is_visible()
        request = request_brir(page)
        assert "room_measurement_file" not in request, request

        page.locator("#bf-room-source").select_option("file")
        assert page.locator("#bf-room-file-block").is_visible()
        assert page.locator("#bf-room-file-result").inner_text() == "Choose a .mdat or .liveproject file."
        page.locator("#bf-room-file-block .btn-link").click()
        page.wait_for_function("galleryCalls.some(c => c.method === 'select_file' && c.args[0] === 'measurement')")
        rows = page.locator("#bf-room-file-result tbody tr")
        rows.nth(3).wait_for()
        assert rows.count() == 4
        assert page.locator("#bf-room-file-result .room-file-summary").inner_text().endswith("3 measurements with an impulse response, 48000 Hz")

        def slot(i, rows=rows):
            return rows.nth(i).locator('select[data-room-field="slot"]')

        def side(i, rows=rows):
            return rows.nth(i).locator('select[data-room-field="side"]')

        assert [slot(i).input_value() for i in range(4)] == ["FL", "FL", "", ""]
        # A room measurement may stand for a subwoofer too (ADR 0017): LFE and LFE2 follow the slot codes.
        codes = slot(0).locator("option").evaluate_all("nodes => nodes.map(n => n.value)")
        assert codes[-2:] == ["LFE", "LFE2"], codes
        assert [side(i).input_value() for i in range(2)] == ["left", "right"]
        assert rows.nth(2).get_attribute("data-state") == "skipped" and slot(2).is_disabled()
        assert side(3).is_disabled()
        assert page.locator("#bf-room-file-status").inner_text().startswith("Only the measurements assigned here")

        side(1).select_option("left")
        assert rows.nth(0).get_attribute("data-state") == "error" == rows.nth(1).get_attribute("data-state")
        assert "room-file-error" in (page.locator("#bf-room-file-status").get_attribute("class") or "")
        before = page.evaluate("galleryCalls.filter(c => c.method === 'start_brir').length")
        page.locator("#btn-generate-brir").click()
        page.wait_for_timeout(100)
        assert page.evaluate("galleryCalls.filter(c => c.method === 'start_brir').length") == before
        side(1).select_option("right")
        slot(3).select_option("FR")
        assert not side(3).is_disabled()
        request = request_brir(page)
        assert request["room_measurement_file"] == "D:/Measurements/living room.mdat", request
        assert request["room_measurement_map"] == "FL.left=1,FL.right=2,FR=4", request

        # Until the new file's inspection answers, the REW table is gone and
        # Generate starts nothing: it must not send the new path with the old map.
        page.locator("#bf-room-file").fill("D:/Dirac/slow living room.liveproject")
        assert rows.count() == 0
        before = page.evaluate("galleryCalls.filter(c => c.method === 'start_brir').length")
        page.locator("#btn-generate-brir").click()
        page.wait_for_timeout(300)
        assert page.evaluate("galleryCalls.filter(c => c.method === 'start_brir').length") == before
        page.locator("#bf-room-file-result .room-file-positions select").first.wait_for()
        assert rows.count() == 6
        assert [slot(i).input_value() for i in range(6)] == ["FL", "FR", "SL", "SR", "LFE", "LFE2"]
        assert "Subwoofer" in rows.nth(4).inner_text()
        assert rows.nth(4).locator(".room-map-note").inner_text() == catalog("en")["room_file_subwoofer"]
        assert "calibration" in page.locator("#bf-room-file-result").inner_text()
        page.locator('#bf-room-file-result .room-file-positions select[data-room-field="right"]').select_option("2")
        request = request_brir(page)
        assert request["room_measurement_map"] == ("FL.left=1@1,FL.right=1@2,FR.left=2@1,FR.right=2@2,"
                                                   "SL.left=3@1,SL.right=3@2,SR.left=4@1,SR.right=4@2,"
                                                   "LFE.left=5@1,LFE.right=5@2,LFE2.left=6@1,LFE2.right=6@2"), request
        # Back to one position: the subwoofer rows go out in the room form, both ears from one measurement.
        page.locator('#bf-room-file-result .room-file-positions select[data-room-field="right"]').select_option("1")
        assert request_brir(page)["room_measurement_map"].endswith(",LFE=5@1,LFE2=6@1")

        page.locator("#bf-room-file").fill("D:/Dirac/partial living room.liveproject")
        page.wait_for_function("document.querySelector('#bf-room-file-status')?.textContent === t('hint_room_file')")
        page.locator('#bf-room-file-result .room-file-positions select[data-room-field="right"]').select_option("2")
        assert page.locator("#bf-room-file-status").inner_text() == page.evaluate(
            "fmt(t('room_file_not_measured'), {speakers: 'FR'})")
        assert _blocked(page)

        page.locator("#bf-room-file").fill("D:/Dirac/missing.liveproject")
        page.locator("#bf-room-file-result .room-file-error", has_text="The file does not exist.").wait_for()
        page.locator("#bf-room-file").fill("D:/Dirac/broken.mdat")
        page.locator("#bf-room-file-result .room-file-details").wait_for()
        assert "not a REW measurement file" not in page.locator("#bf-room-file-result .room-file-error").inner_text()
        assert not page.locator("#bf-room-file-result .room-file-details code").is_visible()

        page.locator("#bf-room-source").select_option("folder")
        assert not page.locator("#bf-room-file-block").is_visible()
        request = request_brir(page)
        assert "room_measurement_file" not in request and "room_measurement_map" not in request, request
        assert not errors, errors
        context.close()
    print("Gallery room file checks: source toggle, Browse kind, automatic table, duplicate block, REW and Dirac maps, missing/unreadable files, folder source OK", flush=True)


def _starts(page, method):
    return page.evaluate(f"galleryCalls.filter(c => c.method === '{method}').length")


def _blocked(page):
    """Generate starts no job while a measurement file's screen has a problem."""
    before = _starts(page, "start_brir")
    page.locator("#btn-generate-brir").click()
    page.wait_for_timeout(100)
    return _starts(page, "start_brir") == before


def brir_file_checks(browser):
    """BRIR measurements from a REW or Dirac Live file (ADR 0011): the row sits
    in Input Files and shows the file block only for the file source; the
    inspection asks for the brir purpose; a REW measurement is one ear (no
    "both"), a speaker with one ear or a missing FL keeps the job from
    starting; Dirac's two ears start at positions 1 and 2, one position for
    both ears or a one-position project blocks; the project's calibration is
    not offered; the folder source sends no file. Both skins send the same."""
    def request_brir(page):
        request = brir_request(page)
        if page.locator("#job-modal").is_visible():
            page.locator("#job-modal-close").click()
        return request

    for skin in SKINS:
        context, page, errors = open_page(browser, skin, "dark", "en", "idle")
        navigate(page, "processing")
        assert page.locator("#bf-brir-source-row").is_visible()
        assert not page.locator("#bf-brir-file-block").is_visible()
        request = request_brir(page)
        assert "brir_measurement_file" not in request and "brir_measurement_map" not in request, request

        page.locator("#bf-brir-source").select_option("file")
        assert page.locator("#bf-brir-file-block").is_visible()
        assert page.locator("#bf-brir-file-result").inner_text() == page.evaluate("t('room_file_choose')")
        assert _blocked(page)
        page.locator("#bf-brir-file-block .btn-link").click()
        rows = page.locator("#bf-brir-file-result tbody tr")
        rows.nth(3).wait_for()
        assert page.evaluate("galleryCalls.some(c => c.method === 'inspect_room_measurements' && c.args[0].purpose === 'brir')")
        # A BRIR measurement may stand for a subwoofer: LFE and LFE2 follow the slot codes.
        codes = rows.first.locator('select[data-room-field="slot"] option').evaluate_all("nodes => nodes.map(n => n.value)")
        assert codes[-2:] == ["LFE", "LFE2"], codes
        status = page.locator("#bf-brir-file-status")

        def slot(i, rows=rows):
            return rows.nth(i).locator('select[data-room-field="slot"]')

        def side(i, rows=rows):
            return rows.nth(i).locator('select[data-room-field="side"]')

        assert [slot(i).input_value() for i in range(4)] == ["FL", "FL", "", ""]
        assert [side(i).input_value() for i in range(2)] == ["left", "right"]
        assert side(0).locator("option").count() == 2, "a BRIR measurement is one ear"
        assert status.inner_text() == page.evaluate("t('hint_brir_file')")

        slot(3).select_option("FR")
        assert side(3).input_value() == "left"
        assert status.inner_text() == page.evaluate("fmt(t('brir_file_incomplete'), {speakers: 'FR'})")
        assert rows.nth(3).get_attribute("data-state") == "error"
        assert _blocked(page)
        slot(3).select_option("")
        slot(0).select_option("FR")
        slot(1).select_option("FR")
        assert status.inner_text() == page.evaluate("t('brir_file_needs_fl')")
        assert _blocked(page)
        slot(0).select_option("FL")
        slot(1).select_option("FL")
        side(1).select_option("left")
        assert status.inner_text() == page.evaluate("t('room_file_duplicate')")
        side(1).select_option("right")
        request = request_brir(page)
        assert request["brir_measurement_file"] == "D:/Measurements/living room.mdat", request
        assert request["brir_measurement_map"] == "FL.left=1,FL.right=2", request

        page.locator("#bf-brir-file").fill("D:/Dirac/living room.liveproject")
        positions = page.locator("#bf-brir-file-result .room-file-positions select")
        positions.first.wait_for()
        assert [positions.nth(i).input_value() for i in range(2)] == ["1", "2"]
        text = " ".join(page.locator("#bf-brir-file-result").inner_text().split())  # rendered spaces collapse
        assert page.evaluate("t('hint_brir_file_dirac')") in text
        assert " ".join(page.evaluate("fmt(t('room_file_microphone'), {name: 'Umik-1  Gain: 18dB'})").split()) in text
        assert page.evaluate("t('room_file_microphone_calibrated').split('.')[1].trim()") not in text
        request = request_brir(page)
        assert request["brir_measurement_map"] == ("FL.left=1@1,FL.right=1@2,FR.left=2@1,FR.right=2@2,"
                                                   "SL.left=3@1,SL.right=3@2,SR.left=4@1,SR.right=4@2,"
                                                   "LFE.left=5@1,LFE.right=5@2,LFE2.left=6@1,LFE2.right=6@2"), request
        assert rows.nth(4).locator(".room-map-note").inner_text() == catalog("en")["brir_file_subwoofer"]
        slot(4).select_option("")
        slot(5).select_option("")
        assert "LFE" not in request_brir(page)["brir_measurement_map"]
        slot(4).select_option("LFE")
        slot(5).select_option("LFE2")
        request = request_brir(page)
        assert request["brir_measurement_map"].endswith("LFE.left=5@1,LFE.right=5@2,LFE2.left=6@1,LFE2.right=6@2"), request
        positions.nth(1).select_option("1")
        assert status.inner_text() == page.evaluate("t('brir_file_same_position')")
        assert _blocked(page)

        # A speaker missing at a chosen position is named before the job starts (the
        # automatic map leaves FR with its left ear only).
        page.locator("#bf-brir-file").fill("D:/Dirac/partial living room.liveproject")
        page.wait_for_function("document.querySelector('#bf-brir-file-status')?.textContent === "
                               "fmt(t('room_file_not_measured'), {speakers: 'FR'})")
        assert page.locator("#bf-brir-file-result tbody tr").nth(1).get_attribute("data-state") == "error"
        assert _blocked(page)
        page.locator("#bf-brir-file-result tbody tr").nth(1).locator('select[data-room-field="slot"]').select_option("")
        assert page.locator("#bf-brir-file-status").inner_text() == page.evaluate("t('hint_brir_file')")

        page.locator("#bf-brir-file").fill("D:/Dirac/single position.liveproject")
        page.locator("#bf-brir-file-result .room-file-positions select").first.wait_for()
        page.wait_for_function("document.querySelector('#bf-brir-file-status')?.textContent === t('brir_file_one_position')")
        assert _blocked(page)

        # ADR 0016: one recording file is the third source; it is not the measurement file mode.
        page.locator("#bf-brir-source").select_option("recording")
        assert page.locator("#bf-brir-recording-block").is_visible() and not page.locator("#bf-brir-file-block").is_visible()
        assert page.evaluate("mfileMode('brir')") is False
        assert page.locator("#bf-brir-recording-status").is_visible()
        assert page.locator("#bf-brir-recording-status").inner_text() == catalog("en")["brir_recording_choose"]
        assert not page.locator("#bf-brir-recording-sweep-row").is_visible()
        page.locator("#dis-recording-sweep .disclosure-head").click()
        assert page.locator("#bf-brir-recording-sweep-row").is_visible()
        page.locator("#dis-recording-sweep .disclosure-head").click()
        assert not page.locator("#bf-brir-recording-sweep-row").is_visible()
        page.locator("#bf-brir-source").select_option("file")
        assert not page.locator("#bf-brir-recording-block").is_visible() and page.locator("#bf-brir-file-block").is_visible()

        page.locator("#bf-brir-source").select_option("folder")
        assert not page.locator("#bf-brir-file-block").is_visible()
        assert not page.locator("#bf-brir-recording-block").is_visible()
        request = request_brir(page)
        assert "brir_measurement_file" not in request and "brir_measurement_map" not in request, request
        assert not errors, errors
        context.close()
    print("Gallery BRIR file checks: source row, brir purpose, one ear per REW measurement, incomplete/FL/duplicate "
          "blocks, Dirac ear positions, one-position block, no calibration line, folder source OK", flush=True)


def brir_recording_checks(browser):
    """ADR 0016: list validation, start gate, language refresh and source-scoped
    requests for one recording, with or without another program's sweep."""
    recording_keys = {"brir_recording_file", "brir_recording_speakers", "brir_recording_sweep"}
    for skin, language in itertools.product(SKINS, LANGUAGES):
        context, page, errors = open_page(browser, skin, "dark", language, "idle")
        navigate(page, "processing")
        page.evaluate(ANDROID_HELPERS)
        source = page.locator("#bf-brir-source")
        path = page.locator("#bf-brir-recording-file")
        speakers = page.locator("#bf-brir-recording-speakers")
        sweep_switch = page.locator("#dis-recording-sweep .disclosure-head")
        sweeps = page.locator("#bf-brir-recording-sweeps")
        ts_block = page.locator("#bf-ts-block")
        ts_scope = page.locator("#bf-ts-scope")
        sweep = page.locator("#bf-brir-recording-sweep")
        status = page.locator("#bf-brir-recording-status")
        generate = page.locator("#btn-generate-brir")
        source.select_option("recording")
        assert page.locator("#bf-brir-recording-block").is_visible()
        assert status.get_attribute("data-state") == "ok" and status.inner_text() == catalog(language)["brir_recording_choose"]
        assert generate.is_disabled() and generate.get_attribute("title") == catalog(language)["brir_recording_choose"]
        path.fill("D:/Measurements/ears.wav")
        assert generate.is_disabled()
        valid = " FL , FR, LFE, LFE2, X, X "
        speakers.fill(valid)
        assert status.get_attribute("data-state") == "ok"
        expected = catalog(language)["brir_recording_status"].format(speakers=2, lfe=2, skipped=2)
        assert status.inner_text() == expected and generate.is_enabled(), (skin, language, status.inner_text())
        parsed = page.evaluate("text => parseRecordingSpeakers(text)", valid)
        assert parsed == {"entries": ["FL", "FR", "LFE", "LFE2", "X", "X"], "speakers": 2,
                          "lfe": 2, "skipped": 2, "problem": None}, parsed
        # Every canonical slot is accepted; FL is still required if only LFE is listed.
        all_slots = page.evaluate("parseRecordingSpeakers(mfileSlotCodes().join(','))")
        assert all_slots["speakers"] == len(SPEAKER_NAMES) and all_slots["problem"] is None, all_slots
        for text, key, entry in (("FL,,FR", "empty", None), (",FL", "empty", None), ("FL,", "empty", None),
                                 ("FL,fl", "unknown", "fl"), ("FL,LFE3", "unknown", "LFE3"),
                                 ("FL,FR,FR", "duplicate", "FR"), ("FL,LFE,LFE", "duplicate", "LFE"),
                                 ("FL,LFE2,LFE2", "duplicate", "LFE2"), ("FR,LFE,X", "needs_fl", None),
                                 ("FR,unknown,FR", "unknown", "unknown")):
            speakers.fill(text)
            expected = catalog(language)["brir_recording_error_" + key].format(entry=entry)
            assert status.get_attribute("data-state") == "error" and status.inner_text() == expected, text
            assert generate.is_disabled() and generate.get_attribute("title") == expected, text
            before = _starts(page, "start_brir")
            # A synthetic click also exercises the handler's guard, not just the disabled button.
            generate.dispatch_event("click")
            assert _starts(page, "start_brir") == before, text
        speakers.fill("   ")
        assert status.get_attribute("data-state") == "ok" and generate.is_disabled()
        assert status.inner_text() == catalog(language)["brir_recording_choose"]
        speakers.fill(valid)
        path.fill("")
        assert status.get_attribute("data-state") == "ok" and generate.is_disabled()
        assert status.inner_text() == catalog(language)["brir_recording_choose"]
        speakers.fill("FL,FL")
        assert status.get_attribute("data-state") == "error"
        assert status.inner_text() == catalog(language)["brir_recording_error_duplicate"].format(entry="FL")
        speakers.fill(valid)
        path.fill("D:/Measurements/ears.wav")
        # Impulcifer's sweep: the inspection reads the recording with the test signal, and the
        # count it finds is a guide next to the summary, not a block.
        page.wait_for_function("galleryCalls.some(c => c.method === 'inspect_brir_recording' && c.args[0].recording_sweep === null)")
        sweeps.locator("select").nth(5).wait_for()
        assert sweeps.locator("select").count() == 6 and ts_block.is_visible() and not ts_scope.is_visible()
        assert sweeps.locator("select").evaluate_all("nodes => nodes.map(n => n.value)") == ["FL", "FR", "LFE", "LFE2", "X", "X"]
        sweep_switch.click()
        assert page.locator("#bf-brir-recording-sweep-row").is_visible() and generate.is_disabled()
        assert generate.get_attribute("title") == catalog(language)["brir_recording_choose_sweep"]
        assert status.get_attribute("data-state") == "ok"
        assert status.inner_text() == catalog(language)["brir_recording_choose_sweep"]
        sweep.fill("  D:/Sweeps/reference.wav  ")
        page.wait_for_function("galleryCalls.some(c => c.method === 'inspect_brir_recording' && c.args[0].recording_sweep)")
        assert generate.is_enabled() and generate.get_attribute("title") == ""
        # The headphone group reads the folder's headphones.wav with the test signal, so its rows
        # stay with a note; with no folder recording to read they go, and the job gets auto.
        page.evaluate("h.open('dis-headphone'); h.set('bf-hp-source','folder')")
        assert ts_block.is_visible() and ts_scope.is_visible()
        page.evaluate("h.open('dis-headphone', false); h.open('dis-room', false)")
        assert not ts_block.is_visible()
        page.evaluate("h.set('bf-test-signal-source','manual')")
        assert brir_request(page)["test_signal"] == "auto"
        page.wait_for_function("state.jobId === null")
        if page.locator("#job-modal").is_visible():
            page.locator("#job-modal-close").click()
        page.evaluate("h.set('bf-test-signal-source','auto'); h.open('dis-headphone')")
        assert ts_block.is_visible()
        # A sweep picked in the list rewrites the order; a count that differs from the one
        # found blocks the job while the recording has its own sweep.
        sweeps.locator("select").nth(5).select_option("SL")
        assert speakers.input_value() == "FL,FR,LFE,LFE2,X,SL" and generate.is_enabled()
        sweeps.locator("select").nth(5).select_option("")
        sweeps.locator("select").nth(4).select_option("")
        assert speakers.input_value() == "FL,FR,LFE,LFE2"
        mismatch = catalog(language)["brir_recording_count_mismatch"].format(found=6, listed=4)
        assert status.inner_text() == mismatch and status.get_attribute("data-state") == "error" and generate.is_disabled()
        speakers.fill(valid)
        assert generate.is_enabled()

        def request():
            sent = brir_request(page)
            page.wait_for_function("state.jobId === null")
            if page.locator("#job-modal").is_visible():
                page.locator("#job-modal-close").click()
            return sent

        sent = request()
        assert {key: sent[key] for key in recording_keys} == {
            "brir_recording_file": "D:/Measurements/ears.wav", "brir_recording_speakers": "FL,FR,LFE,LFE2,X,X",
            "brir_recording_sweep": "D:/Sweeps/reference.wav"}, sent
        assert not {"brir_measurement_file", "brir_measurement_map"} & sent.keys(), sent
        sweep_switch.click()
        assert "brir_recording_sweep" not in request()
        # Source changes retain the fields but never send an inactive source's settings.
        for mode in ("folder", "file"):
            source.select_option(mode)
            assert status.get_attribute("data-state") == "empty" and status.text_content() == ""
            if mode == "file":
                page.locator("#bf-brir-file").fill("D:/Measurements/living room.mdat")
                page.locator("#bf-brir-file-result tbody tr").first.wait_for()
            assert not recording_keys & request().keys(), mode
        source.select_option("recording")
        assert speakers.input_value() == valid and path.input_value() == "D:/Measurements/ears.wav"
        assert sweep.input_value().strip() == "D:/Sweeps/reference.wav"
        # A job refresh cannot re-enable Generate after an edit makes the list invalid.
        page.evaluate("window.galleryBrirStatus = 'running'")
        generate.click()
        page.wait_for_function("state.jobId !== null")
        assert generate.is_disabled()
        speakers.fill("FL,FL")
        page.evaluate("window.galleryBrirStatus = 'succeeded'")
        page.wait_for_function("state.jobId === null")
        assert generate.is_disabled()
        if page.locator("#job-modal").is_visible():
            page.locator("#job-modal-close").click()
        other = "ko" if language == "en" else "en"
        navigate(page, "settings")
        page.locator("#sf-language").select_option(other)
        page.wait_for_function(f"document.documentElement.lang === '{other}'")
        expected = catalog(other)["brir_recording_error_duplicate"].format(entry="FL")
        assert status.text_content() == expected and generate.get_attribute("title") == expected
        navigate(page, "processing")
        speakers.fill(valid)
        assert status.inner_text() == catalog(other)["brir_recording_status"].format(speakers=2, lfe=2, skipped=2)
        assert generate.is_enabled()
        assert not errors, errors
        context.close()
    print("Gallery single-recording checks: exact slot rules, counts, empty/error/ok, missing-file gates, "
          "requests with optional sweep, source isolation, retained fields, job refresh, language refresh, both skins OK", flush=True)


def brir_recording_error_checks(browser):
    """Fixed IPC messages select page-language text; numbers never come from English prose."""
    cases = [
        ("The recording does not hold the listed number of sweeps.",
         {"found": 5, "listed": 4, "starts_seconds": [0.13, 1.4, 2.75, 4.06, 5.38]},
         "error_brir_recording_count", {"found": 5, "listed": 4, "starts": "0.13, 1.40, 2.75, 4.06, 5.38"}),
        ("The recording does not hold the listed number of sweeps.",
         {"found": 0, "listed": 4, "starts_seconds": []}, "error_brir_recording_none", {}),
        ("The test signal does not match the recording file.",
         {"read": 1, "listed": 2}, "error_brir_recording_test_signal", {"read": 1, "listed": 2}),
        ("The sweep file is not a logarithmic sweep.", {}, "error_brir_recording_sweep_file", {}),
        ("The sweep file and the recording have different sampling rates.",
         {"sweep_fs": 44100, "recording_fs": 8000}, "error_brir_recording_sweep_rate", {"sweep": 44100, "recording": 8000}),
    ]
    for skin, language in itertools.product(SKINS, ALL_LANGUAGES):
        context, page, errors = open_page(browser, skin, "dark", language, "idle")
        navigate(page, "processing")
        for message, details, key, values in cases:
            error = {"code": "INVALID_REQUEST", "message": message,
                     "details": {"path": "D:/Measurements/input.wav", **details}, "retryable": False}
            expected = catalog(language)[key].format(**values)
            assert page.evaluate("error => errorSentence(error)", error) == expected, (language, key)
            # The failure also reaches the visible job log in Studio or the dialog's log in Stable.
            page.evaluate("error => { window.galleryBrirStatus = 'failed'; window.galleryBrirError = error; }", error)
            before = _starts(page, "start_brir")
            page.locator("#btn-generate-brir").click()
            page.wait_for_function(f"galleryCalls.filter(c => c.method === 'start_brir').length > {before} && state.jobId === null")
            page.wait_for_function("text => [...document.querySelectorAll('[data-log]')].some(n => n.textContent.includes(text))", arg=expected)
            assert page.evaluate("state.lastJob.status") == "failed"
            if page.locator("#job-modal").is_visible():
                page.locator("#job-modal-close").click()
        assert not errors, errors
        context.close()
    assert "'" + catalog("ko")["option_brir_recording_sweep_file"] + "'" in catalog("ko")["error_brir_recording_test_signal"]
    print("Gallery single-recording error checks: fixed messages, counts and decimal times, zero sweeps, test signal, "
          "invalid sweep and sample rates, failed-job logs, nine languages, both skins OK", flush=True)


def headphone_file_checks(browser):
    """Headphone measurement from a REW or Dirac Live file (ADR 0011): the file
    source hides the headphone file row and shows two earcup selects that
    start from the file's automatic choice; the request carries left=,right=
    and no headphone_compensation_file; one measurement for both earcups or a
    missing one blocks the job, but only while compensation is on; Dirac
    options name speaker and position. Both skins send the same."""
    def request_brir(page):
        request = brir_request(page)
        if page.locator("#job-modal").is_visible():
            page.locator("#job-modal-close").click()
        return request

    for skin in SKINS:
        context, page, errors = open_page(browser, skin, "dark", "en", "idle")
        navigate(page, "processing")
        disclosure(page, "headphone", True)
        assert page.locator("#bf-hp-folder-row").is_visible() and not page.locator("#bf-hp-file-block").is_visible()
        page.locator("#bf-headphone-file").fill("my headphones.wav")
        request = request_brir(page)
        assert request["headphone_compensation_file"] == "my headphones.wav", request
        assert "headphone_measurement_file" not in request, request

        # Issue #339: two or more recordings go out as headphone_files; one stays the single key.
        remove_first = page.locator("#bf-hp-file-list .hp-file-item").first.locator("[data-hp-remove]")
        assert remove_first.is_disabled(), "the only row cannot be removed"
        page.locator("#bf-hp-file-add").click()
        page.locator("#bf-headphone-file-2").fill("headphones_n.wav")
        page.locator("#bf-hp-file-add").click()
        page.locator("#bf-headphone-file-3").fill("D:/takes/KSC75/headphones.wav")
        assert "3" in page.locator("#bf-hp-files-status").inner_text()
        request = request_brir(page)
        assert request["headphone_files"] == ["my headphones.wav", "headphones_n.wav", "D:/takes/KSC75/headphones.wav"], request
        assert "headphone_compensation_file" not in request, request
        page.locator("#bf-headphone-file-3").fill("headphones_n.wav")
        third = page.locator("#bf-hp-file-list .hp-file-item").nth(2)
        assert third.get_attribute("data-state") == "warn"
        assert third.locator("[data-hp-msg]").inner_text() == page.evaluate("fmt(t('message_headphone_file_duplicate'), {row: '2'})")
        third.locator("[data-hp-remove]").click()
        page.locator("#bf-hp-file-list .hp-file-item").nth(1).locator("[data-hp-remove]").click()
        assert page.locator("#bf-hp-file-list .hp-file-item").count() == 1 and remove_first.is_disabled()
        request = request_brir(page)
        assert request["headphone_compensation_file"] == "my headphones.wav" and "headphone_files" not in request, request
        # An empty first row is the folder's headphones.wav once another row names a file.
        page.locator("#bf-headphone-file").fill("")
        page.locator("#bf-hp-file-add").click()
        page.locator("#bf-headphone-file-2").fill("headphones_n.wav")
        request = request_brir(page)
        assert request["headphone_files"] == ["headphones.wav", "headphones_n.wav"], request
        page.locator("#bf-headphone-file-2").fill("headphones.wav")
        second = page.locator("#bf-hp-file-list .hp-file-item").nth(1)
        assert second.get_attribute("data-state") == "warn", "the empty first row already stands for headphones.wav"
        second.locator("[data-hp-remove]").click()
        assert "headphone_files" not in request_brir(page)

        page.locator("#bf-hp-source").select_option("file")
        assert not page.locator("#bf-hp-folder-row").is_visible() and page.locator("#bf-hp-file-block").is_visible()
        page.locator("#bf-hp-file-block .btn-link").click()
        left = page.locator('#bf-hp-file-result select[data-room-field="hp-left"]')
        right = page.locator('#bf-hp-file-result select[data-room-field="hp-right"]')
        left.wait_for()
        assert page.evaluate("galleryCalls.some(c => c.method === 'inspect_room_measurements' && c.args[0].purpose === 'headphones')")
        status = page.locator("#bf-hp-file-status")
        assert (left.input_value(), right.input_value()) == ("1", "2")
        assert left.locator("option").count() == 4, "a choice prompt and the three measurements with an impulse response"
        assert status.inner_text() == page.evaluate("t('hint_headphone_file')")
        request = request_brir(page)
        assert request["headphone_measurement_file"] == "D:/Measurements/living room.mdat", request
        assert request["headphone_measurement_map"] == "left=1,right=2", request
        assert "headphone_compensation_file" not in request, request

        right.select_option("1")
        assert status.inner_text() == page.evaluate("t('headphone_file_same')")
        assert page.locator('#bf-hp-file-result label[data-room-key="hp-right"]').get_attribute("data-state") == "error"
        assert _blocked(page)
        right.select_option("")
        assert status.inner_text() == page.evaluate("t('headphone_file_incomplete')")
        assert _blocked(page)
        disclosure(page, "headphone", False)
        request = request_brir(page)
        assert "headphone_measurement_file" not in request and request["do_headphone_compensation"] is False, request
        disclosure(page, "headphone", True)
        right.select_option("4")
        request = request_brir(page)
        assert request["headphone_measurement_map"] == "left=1,right=4", request

        page.locator("#bf-hp-file").fill("D:/Dirac/living room.liveproject")
        page.wait_for_function("document.querySelector('#bf-hp-file-result select[data-room-field=\"hp-left\"]')?.value === '1@1'")
        assert right.input_value() == "2@2"
        assert left.locator("option[value='1@1']").inner_text() == page.evaluate(
            "fmt(t('option_measurement_at_position'), {name: 'Left', n: 1})")
        request = request_brir(page)
        assert request["headphone_measurement_map"] == "left=1@1,right=2@2", request

        page.locator("#bf-hp-source").select_option("folder")
        assert page.locator("#bf-hp-folder-row").is_visible()
        request = request_brir(page)
        assert "headphone_measurement_file" not in request and "headphone_measurement_map" not in request, request
        assert not errors, errors
        context.close()
    print("Gallery headphone file checks: source row, earcup selects from the automatic choice, map without the "
          "recording file, same/missing blocks only while on, Dirac option names, folder source OK", flush=True)


def test_signal_take(page):
    """Choose a test signal file the recordings were not made with and return the note."""
    navigate(page, "processing")
    disclosure(page, "headphone", True)
    page.locator("#bf-test-signal-source").select_option("file")
    page.locator("#bf-test-signal").fill("C:/Measurements/Original sweep dirac.wav")
    page.locator("#bf-ts-warning:not([hidden])").wait_for()
    return page.locator("#bf-ts-warning").inner_text()


def frontend_checks(browser):
    """ADR 0024: choosing the next start's screen, and the note after a native start without a window."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "settings")
    page.locator("#sf-frontend").select_option("native")
    page.wait_for_function("galleryCalls.some(c => c.method === 'set_frontend' && c.args[0] === 'native')")
    assert page.locator("#ask-modal").is_hidden()
    page.evaluate("window.__impulciferNativeFailed = true; readySettings({ui: {first_run: false}})")
    assert page.locator("#ask-modal").is_visible() and page.locator("#ask-modal-cancel").is_hidden()
    assert page.locator("#ask-modal-message").inner_text() == page.evaluate("state.strings.message_native_failed")
    page.keyboard.press("Enter")
    assert page.locator("#ask-modal").is_hidden()
    # 2.x saved this for CustomTkinter; it opens this screen.
    page.evaluate("bootSettings({ui: {languages: [], theme: 'dark', skin: 'studio', frontend: 'ctk'}})")
    assert page.locator("#sf-frontend").input_value() == "webview"
    assert not errors, errors
    context.close()


def test_signal_checks(browser):
    """A test signal file the recordings were not made with: the note under the
    file field names the recordings that hold another sweep and their sweep
    length. It asks only about the recordings the job would read (no headphone
    recording while compensation is off or read from a measurement file, no
    speaker recordings while the BRIR measurement is a file), and it goes away
    with a fitting file and with any other test signal source."""
    def last_check(page):
        return page.evaluate("galleryCalls.filter(c => c.method === 'detect_sweep').at(-1).args[1]")

    def wait_check(page, expression):
        page.wait_for_function("(() => { const check = galleryCalls.filter(c => c.method === 'detect_sweep').at(-1).args[1];"
                               f" return check && ({expression}); }})()")

    for language in LANGUAGES:
        context, page, errors = open_page(browser, "studio", "dark", language, "idle")
        note = page.locator("#bf-ts-warning")
        navigate(page, "processing")
        assert note.is_hidden() and _starts(page, "detect_sweep") == 0
        text = test_signal_take(page)
        assert all(part in text for part in ("FL,FR.wav", "FC.wav", "headphones.wav", "6.15", "13.04")), text
        assert "{" not in text and "message_test_signal" not in text, text
        assert last_check(page) == {"test_signal": "C:/Measurements/Original sweep dirac.wav", "speakers": True,
                                    "headphone_file": ""}
        page.locator("#bf-headphone-file").fill("D:/takes/hd600.wav")
        wait_check(page, "check.headphone_file === 'D:/takes/hd600.wav'")
        page.wait_for_function("document.querySelector('#bf-ts-warning').innerText.includes('D:/takes/hd600.wav')")
        disclosure(page, "headphone", False)
        wait_check(page, "check.headphone_file === null")
        page.wait_for_function("!document.querySelector('#bf-ts-warning').innerText.includes('hd600')")
        assert "FL,FR.wav" in note.inner_text()
        page.locator("#bf-brir-source").select_option("file")
        wait_check(page, "check.speakers === false")
        note.wait_for(state="hidden")
        page.locator("#bf-brir-source").select_option("recording")
        wait_check(page, "check.speakers === false")
        note.wait_for(state="hidden")
        disclosure(page, "headphone", True)
        wait_check(page, "check.speakers === false && check.headphone_file === 'D:/takes/hd600.wav'")
        note.wait_for(state="visible")
        text = note.inner_text()
        assert "hd600.wav" in text and "FL,FR.wav" not in text and "FC.wav" not in text, text
        disclosure(page, "headphone", False)
        note.wait_for(state="hidden")
        page.locator("#bf-brir-source").select_option("folder")
        note.wait_for(state="visible")
        page.locator("#bf-test-signal").fill("data/sweep-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav")
        note.wait_for(state="hidden")
        page.locator("#bf-test-signal").fill("C:/Measurements/Original sweep dirac.wav")
        note.wait_for(state="visible")
        before = _starts(page, "detect_sweep")
        page.locator("#bf-test-signal-source").select_option("auto")
        note.wait_for(state="hidden")
        page.wait_for_timeout(400)
        assert _starts(page, "detect_sweep") == before
        assert not errors, errors
        context.close()
    print("Gallery test signal checks: mismatch note with files and lengths, headphone and BRIR source scope, "
          "fitting file and other sources clear it, English/Korean OK", flush=True)


def vbass_checks(browser):
    """Virtual bass crossover modes: Automatic hides the frequency and sends no
    vbass_freq, Manual and Legacy show and send it, the tooltip follows the
    mode, bootstrap defaults apply, and Stable sends the same request. The bass
    target (ADR 0021) is a radio group that starts at Standard, chooses by click
    and arrow keys, sends vbass_target, follows its tooltip and defaults, and
    hides and is not sent with Legacy."""
    context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
    navigate(page, "processing")
    disclosure(page, "vbass", True)
    mode = page.locator("#bf-vbass-mode")
    freq_row = page.locator("#bf-vbass-freq-row")
    tip = page.locator("#bf-vbass-mode-tip")
    assert mode.input_value() == "auto" and not freq_row.is_visible()
    assert tip.text_content() == page.evaluate("t('tooltip_vbass_mode_auto')")
    request = brir_request(page)
    assert request["vbass"] is True and request["vbass_mode"] == "auto" and "vbass_freq" not in request, request
    for name in ("manual", "legacy"):
        mode.select_option(name)
        assert freq_row.is_visible(), name
        assert tip.text_content() == page.evaluate(f"t('tooltip_vbass_mode_{name}')"), name
        page.locator("#bf-vbass-freq").fill("120")
        request = brir_request(page)
        assert request["vbass_mode"] == name and request["vbass_freq"] == 120, request
    mode.select_option("auto")
    assert not freq_row.is_visible()
    page.evaluate("state.brirDefaults = {vbass_mode: 'manual', vbass_freq: 90}; applyVbassDefaults()")
    assert mode.input_value() == "manual" and freq_row.is_visible()
    assert page.locator("#bf-vbass-freq").input_value() == "90"
    page.evaluate("state.brirDefaults = {}; applyVbassDefaults()")
    assert mode.input_value() == "auto" and page.locator("#bf-vbass-freq").input_value() == "250"
    # Bass target: Standard by default, Harman by click, the arrows move the choice.
    target_row = page.locator("#bf-vbass-target-row")
    standard = page.locator("#bf-vbass-target-standard")
    harman = page.locator("#bf-vbass-target-harman")
    target_tip = page.locator("#bf-vbass-target-tip")
    assert target_row.is_visible()
    assert standard.get_attribute("aria-checked") == "true" and harman.get_attribute("aria-checked") == "false"
    assert target_tip.text_content() == page.evaluate("t('tooltip_vbass_target_standard')")
    assert brir_request(page)["vbass_target"] == "standard"
    harman.click()
    assert harman.get_attribute("aria-checked") == "true" and standard.get_attribute("aria-checked") == "false"
    assert harman.get_attribute("tabindex") == "0" and standard.get_attribute("tabindex") == "-1"
    assert target_tip.text_content() == page.evaluate("t('tooltip_vbass_target_harman')")
    assert brir_request(page)["vbass_target"] == "harman"
    harman.focus()
    page.keyboard.press("ArrowLeft")
    assert standard.get_attribute("aria-checked") == "true"
    assert page.evaluate("document.activeElement.id") == "bf-vbass-target-standard"
    page.keyboard.press("End")
    assert harman.get_attribute("aria-checked") == "true"
    mode.select_option("manual")
    assert target_row.is_visible() and brir_request(page)["vbass_target"] == "harman"
    mode.select_option("legacy")
    assert not target_row.is_visible()
    assert "vbass_target" not in brir_request(page)
    mode.select_option("auto")
    page.evaluate("state.brirDefaults = {vbass_target: 'harman'}; applyVbassDefaults()")
    assert harman.get_attribute("aria-checked") == "true"
    page.evaluate("state.brirDefaults = {vbass_target: 'flat'}; applyVbassDefaults()")
    assert standard.get_attribute("aria-checked") == "true"
    navigate(page, "settings")
    page.locator("#sf-skin").select_option("stable")
    page.wait_for_function("document.documentElement.dataset.skin === 'stable'")
    if page.locator("#job-modal").is_visible():  # Stable shows the finished job in its dialog
        page.locator("#job-modal-close").click()
    navigate(page, "processing")
    assert mode.is_visible() and not freq_row.is_visible()
    mode.select_option("manual")
    assert target_row.is_visible()
    harman.click()
    request = page.evaluate("gatherBrirPayload()")
    assert request["vbass_mode"] == "manual" and request["vbass_freq"] == 250, request
    assert request["vbass_target"] == "harman", request
    assert not errors, errors
    context.close()
    print("Gallery virtual bass checks: modes, frequency row, bass target, tooltips, requests, defaults, Stable OK",
          flush=True)


def tooltip_checks(browser):
    """Every info tooltip in Room Correction and Virtual Bass, in both skins and
    both room modes: the control and the button name the bubble, keyboard focus
    opens it inside the window, Escape closes it and keeps the focus; hover
    opens it, a click pins it and a click elsewhere closes it."""
    for skin in SKINS:
        context, page, errors = open_page(browser, skin, "dark", "en", "idle")
        navigate(page, "processing")
        disclosure(page, "room", True)
        disclosure(page, "vbass", True)
        page.locator("#bf-vbass-mode").select_option("manual")  # shows the crossover frequency and its tooltip
        seen = set()
        for mode in ("eq", "tuning", "tuning2"):
            page.locator(f"#bf-room-mode-{mode}").click()
            if mode == "tuning2":
                page.locator("#bf-room-tuning2-mimo").check()  # shows MIMO's tooltip
            for button in page.locator("#dis-room button.info-tip, #dis-vbass button.info-tip").all():
                if not button.is_visible():
                    continue
                tip = button.get_attribute("aria-describedby")
                seen.add(tip)
                bubble = page.locator(f"#{tip}")
                assert bubble.get_attribute("role") == "tooltip", tip
                assert page.locator(f'[aria-describedby~="{tip}"]:not(.info-tip)').count() == 1, tip
                button.scroll_into_view_if_needed()
                button.focus()  # reach it by Tab so :focus-visible applies, as for a keyboard user
                page.keyboard.press("Shift+Tab")
                page.keyboard.press("Tab")
                page.wait_for_function(f"document.getElementById('{tip}').hasAttribute('data-open')")
                inside = page.evaluate(f"""() => {{ const r = document.getElementById('{tip}').getBoundingClientRect();
                    return r.left >= 8 && r.right <= innerWidth - 8 && r.width > 0 && r.width <= 320; }}""")
                assert inside, (skin, tip)
                page.keyboard.press("Escape")
                assert bubble.get_attribute("data-open") is None, (skin, tip)
                assert page.evaluate("document.activeElement.getAttribute('aria-describedby')") == tip, (skin, tip)
        expected = {"bf-room-mode-tip", "bf-room-range-tip", "bf-room-tuning-curtain-tip", "bf-room-tuning-level-match-tip",
                    "bf-room-tuning2-mode-tip", "bf-room-tuning2-high-tip", "bf-room-tuning2-mimo-tip",
                    "bf-room-tuning2-mimo-early-tip", "bf-room-tuning2-mimo-ear-guard-tip",
                    "bf-room-tuning2-bands-tip", "bf-room-tuning2-dip-limit-tip", "bf-room-tuning2-low-protect-tip",
                    "bf-room-tuning2-mode-decay-tip", "bf-room-tuning2-lf-align-tip", "bf-room-tuning2-hf-phase-tip",
                    "bf-room-tuning2-high-basis-tip", "bf-room-tuning2-high-transition-tip", "bf-room-tuning2-input-hp-tip",
                    "bf-vbass-mode-tip", "bf-vbass-freq-tip", "bf-vbass-target-tip",
                    "bf-room-phase-limit-tip" if skin == "studio" else "bf-room-phase-schroeder-tip"}
        assert seen == expected, (skin, seen)
        # Hover opens, a click pins it past the pointer leaving, a click elsewhere closes it.
        button = page.locator('button.info-tip[aria-describedby="bf-room-tuning-level-match-tip"]')
        bubble = page.locator("#bf-room-tuning-level-match-tip")
        button.hover()
        page.wait_for_function("document.getElementById('bf-room-tuning-level-match-tip').hasAttribute('data-open')")
        button.click()
        page.mouse.move(2, 2)
        page.wait_for_timeout(300)
        assert bubble.get_attribute("data-open") is not None
        page.mouse.click(2, 2)
        assert bubble.get_attribute("data-open") is None
        assert not errors, errors
        context.close()
    print("Gallery tooltip checks: every Room Correction and Virtual Bass tooltip opens on focus inside the window, "
          "closes on Escape; hover, click pin and outside click OK", flush=True)


def shell_checks(browser):
    """Only #content scrolls, never the window: every view in both skins, with
    every Processing card open and each advanced tab shown, keeps the document
    exactly the window's size from the default window down to a small one. An
    absolutely positioned element that escapes the scroller (a .sr-only label
    did on Studio's Processing view) gives the window a second scrollbar and
    an empty band below the app."""
    size = "() => { const d = document.documentElement; return [d.scrollWidth, d.scrollHeight, d.clientWidth, d.clientHeight]; }"

    def window_fixed(page, where):
        for width, height in ((1180, 820), (960, 640), (760, 560)):
            page.set_viewport_size({"width": width, "height": height})
            doc_w, doc_h, view_w, view_h = page.evaluate(size)
            assert doc_w <= view_w and doc_h <= view_h, (where, (width, height), (doc_w, doc_h))
        page.set_viewport_size({"width": 1280, "height": 860})

    for skin in SKINS:
        context, page, errors = open_page(browser, skin, "dark", "ko", "idle")
        for view in ("recorder", "processing", "recovery", "settings", "info"):
            navigate(page, view)
            window_fixed(page, (skin, view))
        navigate(page, "processing")
        for name in ("room", "headphone", "eq", "advanced", "vbass"):
            if page.locator(f"#dis-{name} > .disclosure-head").is_visible():
                disclosure(page, name, True)
        window_fixed(page, (skin, "processing", "open"))
        for tab in ("tone", "time", "output", "correction"):
            if page.locator(f"#adv-tab-{tab}").is_visible():
                page.locator(f"#adv-tab-{tab}").click()
                window_fixed(page, (skin, "processing", tab))
        assert not errors, errors
        context.close()
    print("Gallery shell checks: the window never scrolls, only the content does, in every view of both skins OK", flush=True)


def open_eq(page):
    head = page.locator("#dis-eq > .disclosure-head")
    if "open" not in (page.locator("#dis-eq").get_attribute("class") or ""):
        head.click()
    page.locator("#bf-eq-slots .eq-slot").first.wait_for()


# ------------------------------------------------------------------ Android page (ADR 0020)
# android.html loads the desktop's feature scripts and its own (chrome, storage, chooser, sheet,
# tipsheet). Its scenarios open it as a phone (412×915 at 2x, touch) with the desktop mock plus a
# second init script: the Android bootstrap and system information, a small shared storage for
# list_directory, the storage access state, a BRIR job with stages, the APK update result and a
# counting stand-in for Tauri's back-button API.

ANDROID_DIR = "/storage/emulated/0/Impulcifer/measurements"
ANDROID_LONG_DIR = ("/storage/emulated/0/Impulcifer/2026-11-14 Living room 7.1.4 Atmos session with the new"
                    " binaural microphones")
# The language list as the service gives it (the desktop mock offers two).
ANDROID_LANGUAGES = "window.galleryLanguages = " + json.dumps([
    {"code": code, "name": name} for code, name in (
        ("en", "English"), ("ko", "한국어"), ("fr", "Français"), ("de", "Deutsch"), ("es", "Español"),
        ("ja", "日本語"), ("zh_CN", "简体中文"), ("zh_TW", "繁體中文"), ("ru", "Русский"))], ensure_ascii=False) + ";"
ANDROID_MOCK = r"""
(() => {
  const original = window.pywebview.api;
  const calls = window.galleryCalls;
  const ok = data => Promise.resolve({ok: true, data});
  const fail = (code, message, details = {}) => Promise.resolve({ok: false, error: {code, message, details, retryable: false}});
  window.galleryStorage = window.galleryStorage || "granted";
  window.galleryStorageAsks = 0;
  window.galleryListDelay = 0;
  window.galleryBackRegistered = 0;
  window.galleryBackUnregistered = 0;
  window.galleryBackActive = 0;
  window.galleryOpenPathFails = false;
  const back = [];
  window.__TAURI__ = {core: {invoke: () => Promise.reject(new Error("no invoke in the gallery"))}, app: {
    onBackButtonPress(handler) {
      window.galleryBackRegistered += 1; window.galleryBackActive += 1; back.push(handler);
      return Promise.resolve({unregister() { window.galleryBackUnregistered += 1; window.galleryBackActive -= 1;
        back.splice(back.indexOf(handler), 1); return Promise.resolve(); }});
    }}};
  window.galleryPressBack = () => { const handler = back[back.length - 1]; if (handler) handler({canGoBack: false}); return Boolean(handler); };
  const ROOTS = [{path: "/storage/emulated/0", label: "Internal storage", removable: false},
                 {path: "/storage/1A2B-3C4D", label: "SD card", removable: true}];
  const LONG = "2026-11-14 Living room 7.1.4 Atmos session with the new binaural microphones";
  const tree = {
    "/storage/emulated/0": ["Android/", "Download/", "Empty/", "Impulcifer/", "Music/", "Documents/", "notes.txt:2048", "voice memo.m4a:1830000"],
    "/storage/emulated/0/Download": ["dirac-sweep.wav:2621440", "living room.mdat:880000", "HD800S left.csv:4100", "Impulcifer-3.22.0-aarch64.apk:41000000"],
    "/storage/emulated/0/Empty": [],
    "/storage/emulated/0/Impulcifer": ["measurements/", LONG + "/", "presets/"],
    "/storage/emulated/0/Impulcifer/measurements": ["FL,FR.wav:6340000", "FC.wav:3170000", "headphones.wav:3170000", "room-FL.wav:3170000", "eq.csv:5200", "README.txt:900"],
    ["/storage/emulated/0/Impulcifer/" + LONG]: ["Hangloose/", "FL,FR.wav:6340000", "SL,SR.wav:6340000", "hesuvi.wav:1600000", "hrir.wav:1700000"],
    "/storage/emulated/0/Impulcifer/presets": ["harman.csv:3000", "flat.txt:200"],
    "/storage/emulated/0/Documents": ["calibration.txt:12000"],
    "/storage/1A2B-3C4D": ["Measurements/", "backup.liveproject:5400000"],
    "/storage/1A2B-3C4D/Measurements": ["kitchen/"],
    "/storage/1A2B-3C4D/Measurements/kitchen": ["FL,FR.wav:6340000"],
  };
  // More entries than the service lists: the answer says it was cut short.
  tree["/storage/emulated/0/Music"] = Array.from({length: 60}, (_, i) => `Track ${String(i + 1).padStart(2, "0")}.wav:${4000000 + i * 1000}`);
  const EXT = {audio: /\.(wav|flac|w64|rf64|mlp|thd)$/i, wav: /\.wav$/i, text: /\.(csv|txt)$/i, measurement: /\.(mdat|liveproject)$/i};
  const parentOf = path => ROOTS.some(root => root.path === path) ? null : path.slice(0, path.lastIndexOf("/")) || null;
  const list = async request => {
    request = request || {};
    if (window.galleryListDelay) await new Promise(resolve => setTimeout(resolve, window.galleryListDelay));
    const path = (request.path || ROOTS[0].path).replace(/\/$/, "");
    const kind = request.kind || "dir";
    if (window.galleryStorage === "denied" || path === "/storage/emulated/0/Android")
      return fail("INVALID_REQUEST", "The folder cannot be read.", {kind: "access_denied", path});
    if (!(path in tree)) return fail("FILE_NOT_FOUND", "Folder does not exist.", {path});
    const entries = tree[path].map(item => item.endsWith("/")
      ? {name: item.slice(0, -1), path: `${path}/${item.slice(0, -1)}`, dir: true, size: null, modified_ms: 0}
      : {name: item.split(":")[0], path: `${path}/${item.split(":")[0]}`, dir: false, size: Number(item.split(":")[1]), modified_ms: 0})
      .filter(entry => entry.dir || kind === "dir" || EXT[kind].test(entry.name))
      .sort((a, b) => (b.dir - a.dir) || a.name.localeCompare(b.name));
    const truncated = path.endsWith("/Music");
    return ok({path, parent: parentOf(path), roots: window.galleryOneRoot ? ROOTS.slice(0, 1) : ROOTS,
      entries: truncated ? entries.slice(0, 40) : entries, truncated});
  };
  // A BRIR job with stages when galleryBrirSteps is set: one stage per poll, held running while
  // galleryBrirHold is true, then the desktop mock's outcome (galleryBrirStatus, galleryBrirError).
  let brir = null;
  let apk = false;
  const STAGES = ["cli_opening_measurements", "cli_cropping_responses", "cli_running_room_correction",
    "cli_running_headphone_compensation", "cli_equalizing", "cli_correcting_deviation"];
  const extra = {
    bootstrap: async () => {
      const response = await original.bootstrap();
      const data = response.data;
      data.platform = "android"; data.install_kind = "apk"; data.webview_backend = "android";
      data.capabilities = {...data.capabilities, recording: false, recording_cancel: false, share_modes: ["auto"]};
      if (window.galleryFirstRun) data.ui = {...data.ui, first_run: true};
      if (window.galleryLanguages) data.ui = {...data.ui, languages: window.galleryLanguages};
      return response;
    },
    get_system_info: () => ok({version: "3.22.0", install_kind: "apk", os: "Android 17 (API 37)", device: "Samsung SM-S948N",
      cpu_count: 8, runtime: {language: "Rust", toolchain: "rustc 1.99.0", audio_backend: "none", shell: "Tauri 2.11.5",
        webview: "Android System WebView 152.0.7012.40"},
      paths: {data_dir: "/data/user/0/dev.impulcifer.app/files/data",
        settings_path: "/data/user/0/dev.impulcifer.app/files/.impulcifer/settings.json"}, update_channel: "stable"}),
    list_directory: list,
    get_storage_access: () => ok({state: window.galleryStorage}),
    request_storage_access: () => { window.galleryStorageAsks += 1; return ok({opened: true}); },
    open_path: path => window.galleryOpenPathFails ? fail("INVALID_REQUEST", "No app can open the folder.", {path}) : ok({path}),
    set_language: code => window.galleryCatalogs?.[code] ? ok({language: code, strings: window.galleryCatalogs[code],
      skin: "studio", theme: "dark", frontend: "webview", first_run: false, languages: []}) : original.set_language(code),
    check_for_updates: async () => {
      const response = await original.check_for_updates();
      if (response.data.update_available) response.data.download_url =
        "https://github.com/115dkk/Impulcifer-pip313/releases/download/v3.22.0/Impulcifer-3.22.0-aarch64.apk";
      return response;
    },
    start_update: () => { apk = true; return ok({job: {job_id: "update", kind: "update", status: "running", cancellable: false, result: null, error: null}}); },
    start_brir: async request => {
      const started = await original.start_brir(request);
      if (window.galleryBrirSteps === undefined) return started;
      brir = {step: 0};
      return ok({job: {job_id: `brir-${Date.now()}`, kind: "brir", status: "running", cancellable: true, result: null, error: null}});
    },
    poll_job: async (id, seq) => {
      if (apk) {
        apk = false;
        return ok({job: {job_id: "update", kind: "update", status: "succeeded", cancellable: false, error: null,
          result: {progress: 1, status_key: "update_apk_status", status_default: "Opening the download...",
            title_key: "update_apk_title", title_default: "Download opened", message_key: "update_apk_message",
            message_default: "The new version is downloading in your browser. Open the file when it finishes to install it.",
            requires_restart: false}}, events: [], next_seq: seq + 1});
      }
      if (brir && id.startsWith("brir-")) {
        if (brir.step < window.galleryBrirSteps) {
          const key = STAGES[brir.step];
          brir.step += 1;
          return ok({job: {job_id: id, kind: "brir", status: "running", cancellable: true, result: null, error: null},
            events: [{seq: seq + 1, timestamp_ms: 0, type: "progress", payload: {progress: brir.step / 10, message: key, key}},
                     {seq: seq + 2, timestamp_ms: 0, type: "log", payload: {level: "info", message: `stage ${key}`}}], next_seq: seq + 2});
        }
        if (window.galleryBrirHold) return ok({job: {job_id: id, kind: "brir", status: "running", cancellable: true, result: null, error: null}, events: [], next_seq: seq});
        brir = null;
        const response = await original.poll_job("gallery", seq);
        response.data.job.job_id = id;
        return response;
      }
      return original.poll_job(id, seq);
    },
  };
  window.pywebview = {api: new Proxy({}, {get(_, method) {
    if (method in extra) return (...args) => { calls.push({method, args}); return extra[method](...args); };
    return original[method];
  }})};
})();
"""

# Studio's form, driven the same way on both pages (same-request check).
ANDROID_HELPERS = r"""
window.h = {
  set(id, v) { const n = document.getElementById(id); n.value = v; n.dispatchEvent(new Event('input', {bubbles: true})); n.dispatchEvent(new Event('change', {bubbles: true})); },
  check(id, on) { const n = document.getElementById(id); if (n.checked !== on) { n.checked = on; n.dispatchEvent(new Event('input', {bubbles: true})); n.dispatchEvent(new Event('change', {bubbles: true})); } },
  open(id, on = true) { if (document.getElementById(id).classList.contains('open') !== on) document.querySelector(`#${id} .disclosure-head`).click(); },
  adv(tab) { document.getElementById(`adv-tab-${tab}`).click(); if (document.getElementById(`adv-on-${tab}`).getAttribute('aria-checked') !== 'true') document.getElementById(`adv-on-${tab}`).click(); },
  payload() { const sort = v => Array.isArray(v) ? v.map(sort) : v && typeof v === 'object' ? Object.fromEntries(Object.keys(v).sort().map(k => [k, sort(v[k])])) : v; return JSON.stringify(sort(gatherBrirPayload())); },
};
"""

ANDROID_REQUEST_STATES = {
    "defaults": "",
    "room EQ": "h.open('dis-room'); h.set('bf-room-range','modes'); h.set('bf-room-max-boost','9'); h.set('bf-room-volume','80'); h.set('bf-schroeder-freq','150'); h.set('bf-fr-combination','conservative'); h.set('bf-room-target','/t/target.csv'); h.set('bf-mic-calibration','/t/mic.txt');",
    "room EQ legacy": "h.open('dis-room'); h.set('bf-room-range','legacy'); h.set('bf-specific-limit','500'); h.set('bf-generic-limit','250');",
    "room tuning": "h.open('dis-room'); setRoomMode('tuning'); h.set('bf-room-phase-limit','1'); h.set('bf-room-volume','60'); h.check('bf-room-tuning-delay-auto', true); h.set('bf-room-tuning-max-boost','4'); h.set('bf-room-tuning-curtain','500'); h.check('bf-room-tuning-level-match', false);",
    "room tuning 2": "h.open('dis-room'); setRoomMode('tuning2'); h.set('bf-room-tuning2-mode','custom'); h.set('bf-room-tuning2-latency','90'); h.set('bf-room-tuning2-max-boost','8'); h.set('bf-room-tuning2-low','25'); h.set('bf-room-tuning2-high-basis','lenient'); h.set('bf-room-tuning2-high-transition','2'); h.set('bf-room-volume','95'); h.set('bf-room-tuning2-input-hp','20'); h.set('bf-room-tuning2-bands','1000-3000'); ['dip-limit','low-protect','mode-decay','lf-align','hf-phase','mimo'].forEach(x => h.check('bf-room-tuning2-'+x, true)); h.set('bf-room-tuning2-fsiso','120'); h.set('bf-room-tuning2-mimo-low','30'); h.set('bf-room-tuning2-mimo-early','30'); h.check('bf-room-tuning2-mimo-ear-guard', true);",
    "room measurement file": "h.open('dis-room'); h.set('bf-room-source','file'); h.set('bf-room-file','D:/Measurements/living room.mdat');",
    "headphone measurement file": "h.open('dis-headphone'); h.set('bf-hp-source','file'); h.set('bf-hp-file','D:/Measurements/headphones.mdat');",
    "headphone file": "h.open('dis-headphone'); h.set('bf-headphone-file','/x/headphones-2.wav');",
    "headphone files": "h.open('dis-headphone'); h.set('bf-headphone-file','/x/headphones.wav'); document.getElementById('bf-hp-file-add').click(); h.set('bf-headphone-file-2','/x/headphones_n.wav');",
    "custom EQ": "h.open('dis-eq'); setEqChoice('both', {mode: 'off'}); setEqChoice('left', {mode: 'file', path: '/x/HD800S left.csv'});",
    "virtual bass manual": "h.open('dis-vbass'); h.set('bf-vbass-mode','manual'); h.set('bf-vbass-freq','120'); h.set('bf-vbass-hp','20'); h.set('bf-vbass-polarity','invert');",
    "virtual bass Harman": "h.open('dis-vbass'); document.getElementById('bf-vbass-target-harman').click();",
    "advanced tone": "h.open('dis-headphone'); h.adv('tone'); h.set('ba-bass-gain','3'); h.set('ba-bass-fc','90'); h.set('ba-bass-q','0.9'); h.set('ba-tilt','-0.5'); h.set('ba-target-level','-3'); h.set('ba-balance','number'); h.set('ba-balance-db','2');",
    "advanced timing per channel": "h.adv('time'); h.set('ba-head-ms','2'); h.set('ba-itd-mode','model'); h.set('ba-head-radius','9'); h.set('ba-decay','200'); h.check('ba-decay-per-channel', true); h.set('ba-decay-FL','300'); h.set('ba-decay-TBR','250');",
    "advanced timing one decay": "h.adv('time'); h.set('ba-head-ms','0.5'); h.set('ba-itd-mode','symmetric'); h.set('ba-decay','180');",
    "advanced output": "h.open('dis-headphone'); h.adv('output'); h.check('ba-resample', true); h.set('ba-fs','96000'); ['jamesdsp','hangloose','truehd','sofa','remove-silent-channels'].forEach(x => h.check('ba-'+x, true)); h.check('ba-sofa-split', true); h.set('ba-layout-files','listed'); h.check('ba-layout-force-1', true); h.check('ba-layout-force-4', true); h.set('ba-missing-speakers','neighbor'); h.set('ba-lfe-mode','all');",
    "advanced correction": "h.adv('correction'); h.check('ba-mic-deviation', true); h.set('ba-mic-strength','0.5'); h.check('ba-mic-debug', true); h.check('ba-interactive-plots', true);",
    "BRIR measurement file": "h.set('bf-brir-source','file'); h.set('bf-brir-file','/storage/1A2B-3C4D/backup.liveproject');",
    "BRIR from one recording": "h.set('bf-brir-source','recording'); h.set('bf-brir-recording-file','/x/recording.wav'); h.set('bf-brir-recording-speakers','FL,FC,FR,SR,BR,BL,SL,LFE,X'); h.open('dis-recording-sweep'); h.set('bf-brir-recording-sweep','/x/dirac.wav');",
    "test signal parameters": "h.set('bf-test-signal-source','manual'); h.set('bf-ts-duration','13.04'); h.set('bf-ts-fs','44100');",
    "test signal file": "h.set('bf-test-signal-source','file'); h.set('bf-test-signal','/x/sweep.wav'); h.check('bf-plot', true);",
}

ANDROID_UNDERSIZED = """() => { const out = [];
  document.querySelectorAll('button, input, select, summary, .switch, .nav-item, [role=radio], [role=tab]').forEach(e => {
    if (e.closest('[hidden]') || e.classList.contains('sr-only')) return;
    const r = e.getBoundingClientRect(); const cs = getComputedStyle(e);
    if (!r.width || !r.height || cs.visibility === 'hidden' || cs.display === 'none') return;
    if (r.width < 47.5 || r.height < 47.5) out.push(`${e.tagName.toLowerCase()}${e.id ? '#' + e.id : ''}.${[...e.classList].join('.')} ${Math.round(r.width)}x${Math.round(r.height)} "${(e.textContent || '').trim().slice(0, 30)}"`);
  }); return out; }"""
ANDROID_OVERFLOW = """() => { const c = document.querySelector('#content'); const bad = [];
  if (document.documentElement.scrollWidth > innerWidth) bad.push('the page is ' + document.documentElement.scrollWidth + ' px wide');
  if (c.scrollWidth > c.clientWidth) bad.push('the content is ' + c.scrollWidth + ' px wide in ' + c.clientWidth);
  document.querySelectorAll('.sheet-body, .chooser-body').forEach(s => { if (s.offsetParent && s.scrollWidth > s.clientWidth) bad.push(s.className + ' is ' + s.scrollWidth + ' px wide'); });
  return bad; }"""
ANDROID_RAW_KEYS = """keys => { const set = new Set(keys); const bad = [];
  const raw = s => set.has(s) || /^[a-z]+(_[a-z0-9]+)+$/.test(s);
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) { const s = n.textContent.trim(); if (raw(s) && !n.parentElement.closest('script')) bad.push(s); }
  document.querySelectorAll('[aria-label],[placeholder],[title]').forEach(e => ['aria-label', 'placeholder', 'title'].forEach(a => {
    const v = e.getAttribute(a); if (v && raw(v)) bad.push(`${a}="${v}"`); }));
  return [...new Set(bad)]; }"""


def open_android(browser, theme="dark", language="en", scenario="idle", width=412, height=915, before=""):
    context = browser.new_context(viewport={"width": width, "height": height}, device_scale_factor=2,
                                  has_touch=True, is_mobile=True)
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("console", lambda message: errors.append(message.text) if message.type == "error" else None)
    page.on("requestfailed", lambda request: errors.append(f"{request.url}: {request.failure}"))
    page.add_init_script(script=mock_script("studio", theme, language, scenario))
    page.add_init_script(script=before + ANDROID_MOCK)
    page.goto((ROOT / "apps/impulcifer-app/ui/android.html").as_uri())
    page.wait_for_function("document.documentElement.dataset.booted === 'true'")
    page.evaluate("document.fonts.ready")
    assert page.evaluate("document.documentElement.dataset.page") == "android", "android.html lost data-page=\"android\""
    assert not errors, f"the Android page reported errors while starting: {errors}"
    return context, page, errors


def shoot_android(page, output, name, errors, full=False):
    size = page.viewport_size
    if full:
        height = page.evaluate("document.querySelector('#content').scrollHeight + 200")
        page.set_viewport_size({"width": size["width"], "height": max(size["height"], min(6000, height))})
    page.wait_for_timeout(250)
    path = output / f"{name}.png"
    page.screenshot(path=str(path))
    if full:
        page.set_viewport_size(size)
    assert not errors, f"{name}: the Android page reported errors: {errors}"
    print(path.as_posix(), flush=True)
    return path


def android_fill(page, selector, value):
    page.evaluate("([s, v]) => { const n = document.querySelector(s); n.value = v;"
                  " n.dispatchEvent(new Event('input')); n.dispatchEvent(new Event('change')); }", [selector, value])


def android_browse(page, target, kind="dir"):
    page.locator(f'[data-browse="{kind}"][data-target="{target}"]').click()
    page.wait_for_function("document.querySelector('#chooser').dataset.state !== 'loading'")


def android_request_checks(browser):
    recorded = set()
    for state, script in ANDROID_REQUEST_STATES.items():
        payloads = {}
        for which in ("desktop", "android"):
            if which == "desktop":
                context, page, errors = open_page(browser, "studio", "dark", "en", "idle")
            else:
                context, page, errors = open_android(browser)
            page.evaluate(ANDROID_HELPERS)
            page.evaluate(f"h.set('bf-dir-path', {json.dumps(ANDROID_DIR)}); {script}")
            page.wait_for_timeout(900)  # measurement file inspections answer after 250 ms
            if which == "desktop":
                recorded.update(page.evaluate("""() => { const seen = new Set(); const get = document.getElementById.bind(document);
                  document.getElementById = id => { seen.add(id); return get(id); }; gatherBrirPayload();
                  document.getElementById = get; return [...seen]; }"""))
            try:
                payloads[which] = page.evaluate("h.payload()")
            except Exception as error:  # a missing field throws inside gatherBrirPayload
                raise AssertionError(f"same request, {state}: {which} page could not build the BRIR request: "
                                     f"{str(error).splitlines()[0]}") from None
            assert not errors, f"same request, {state}: {which} page errors {errors}"
            context.close()
        assert payloads["desktop"] == payloads["android"], (
            f"same request, {state}: android.html sends a different BRIR request than Studio\n"
            f"  Studio:  {payloads['desktop']}\n  Android: {payloads['android']}")
    context, page, errors = open_android(browser)
    # The FEATURES roots are presence checks of a part, not fields of the request.
    recorded -= set(page.evaluate("FEATURES.map(f => f.root).filter(Boolean)"))
    missing = page.evaluate("ids => ids.filter(id => !document.getElementById(id))", sorted(recorded))
    assert not missing, f"android.html lacks elements Studio's request building reads: {missing}"
    context.close()
    return len(recorded)


def android_storage_chooser_checks(browser):
    context, page, errors = open_android(browser, before="window.galleryStorage = 'denied';")
    assert page.locator("#storage-notice").is_visible(), "the storage notice does not show while access is denied"
    # Settings explains the permission and offers the system screen only while access is missing.
    settings_asks = "['sf-storage-hint', 'btn-sf-storage-access'].map((id) => !document.getElementById(id).hidden)"
    assert page.evaluate(settings_asks) == [True, True], \
        "settings does not explain the permission and offer the system screen while access is denied"
    assert page.locator("#sf-data-row, #sf-settings-row").count() == 0, \
        "the Android settings show the app's private folders, which nobody can open"
    page.locator("#btn-storage-access").click()
    page.wait_for_function("galleryStorageAsks === 1")
    android_browse(page, "bf-dir-path")
    assert page.evaluate("document.querySelector('#chooser').dataset.state") == "noaccess", \
        "the chooser does not say that access is missing"
    page.evaluate("galleryStorage = 'granted'; document.dispatchEvent(new Event('visibilitychange'))")
    page.locator("#storage-notice").wait_for(state="hidden")
    page.wait_for_function("document.querySelector('#chooser').dataset.state === 'ready'")
    assert page.evaluate(settings_asks) == [False, False], \
        "settings still offers the system screen although access is granted"
    page.locator("#chooser-close").click()
    path = lambda: page.locator("#chooser-path").inner_text()
    name = lambda: page.locator("#chooser-name").inner_text()
    page.evaluate("window.inputs = 0; document.getElementById('bf-dir-path').addEventListener('input', () => window.inputs++)")
    android_browse(page, "bf-dir-path")
    assert path() == "/storage/emulated/0", f"an empty field opens the chooser at {path()!r}, not at the first volume"
    assert name() == "Internal storage", f"a volume's root is named {name()!r}, not by the volume's label"
    assert page.locator("#chooser-roots .seg-btn").count() == 2, "two volumes do not show as two chips"
    assert page.locator("#chooser-up").is_disabled(), "'up' is not disabled at a volume's root"
    folders = page.locator(".chooser-entry .entry-name").all_inner_texts()
    files = page.locator(".chooser-file .entry-name").all_inner_texts()
    assert folders[:2] == ["Android", "Documents"] and "notes.txt" in files, \
        f"the chooser does not list folders first with files dimmed: {folders} / {files}"
    page.locator('.chooser-entry[data-path="/storage/emulated/0/Impulcifer"]').click()
    page.wait_for_function("document.querySelector('#chooser-path').textContent === '/storage/emulated/0/Impulcifer'")
    assert name() == "Impulcifer", f"the chooser names the folder it shows {name()!r}"
    page.locator("#chooser-up").click()
    page.wait_for_function("document.querySelector('#chooser-path').textContent === '/storage/emulated/0'")
    page.locator("#chooser-roots .seg-btn").nth(1).click()
    page.wait_for_function("document.querySelector('#chooser-path').textContent === '/storage/1A2B-3C4D'")
    page.locator("#chooser-roots .seg-btn").nth(0).click()
    page.locator('.chooser-entry[data-path="/storage/emulated/0/Impulcifer"]').click()
    page.locator(f'.chooser-entry[data-path="{ANDROID_LONG_DIR}"]').click()
    page.wait_for_function(f"document.querySelector('#chooser-path').textContent === {json.dumps(ANDROID_LONG_DIR)}")
    # A path longer than the line loses its start, not its end, and the name loses its end.
    cut = page.evaluate("""() => {
      const text = document.getElementById('chooser-path');
      const box = text.parentElement.getBoundingClientRect();
      const rect = text.getBoundingClientRect();
      const title = document.getElementById('chooser-name');
      return {start: rect.left < box.left - 1, end: rect.right <= box.right + 1,
              name: title.scrollWidth > title.clientWidth,
              page: document.documentElement.scrollWidth > document.documentElement.clientWidth};
    }""")
    assert cut == {"start": True, "end": True, "name": True, "page": False}, \
        f"a long folder is not shown with its path cut at the start and its name at the end: {cut}"
    page.locator("#chooser-up").click()
    page.wait_for_function("document.querySelector('#chooser-path').textContent === '/storage/emulated/0/Impulcifer'")
    page.locator(f'.chooser-entry[data-path="{ANDROID_DIR}"]').click()
    page.wait_for_function(f"document.querySelector('#chooser-path').textContent === {json.dumps(ANDROID_DIR)}")
    assert name() == ANDROID_DIR.rsplit("/", 1)[1], f"the chooser names the folder it shows {name()!r}"
    page.locator("#chooser-select").click()
    page.locator("#chooser").wait_for(state="hidden")
    assert page.input_value("#bf-dir-path") == ANDROID_DIR and page.evaluate("inputs") >= 1, \
        "'use this folder' does not put the folder into the field that opened the chooser with an input event"
    android_browse(page, "bf-dir-path")
    assert path() == ANDROID_DIR, f"the chooser does not open at the folder already in the field ({path()!r})"
    page.locator("#chooser-close").click()
    page.evaluate("document.getElementById('bf-dir-path').value = '/storage/emulated/0/nowhere'")
    android_browse(page, "bf-dir-path")
    assert path() == "/storage/emulated/0", "a field naming a folder that is not there does not open at the first volume"
    page.locator("#chooser-close").click()
    page.locator("#bf-test-signal-source").select_option("file")
    page.evaluate("document.getElementById('bf-test-signal').value = '/storage/emulated/0/Download/x.wav'")
    android_browse(page, "bf-test-signal", "audio")
    assert page.evaluate("document.querySelector('#chooser').dataset.mode") == "file", "an audio browse button opens the chooser in folder mode"
    assert path() == "/storage/emulated/0/Download", "file mode does not open at the file's folder"
    assert page.locator("#chooser-actions").is_hidden(), "file mode offers 'use this folder'"
    files = page.locator(".chooser-entry .entry-name").all_inner_texts()
    assert files == ["dirac-sweep.wav"], f"file mode does not list only the matching files: {files}"
    page.locator(".chooser-entry[data-kind=file]").click()
    page.locator("#chooser").wait_for(state="hidden")
    assert page.input_value("#bf-test-signal") == "/storage/emulated/0/Download/dirac-sweep.wav", "a tap on a file does not choose it"
    for name, start, state in (("empty", "/storage/emulated/0/Empty", "empty"),
                               ("unreadable", "/storage/emulated/0/Android", "unreadable"),
                               ("truncated", "/storage/emulated/0/Music", "ready")):
        page.evaluate(f"document.getElementById('bf-dir-path').value = {json.dumps(start)}")
        android_browse(page, "bf-dir-path")
        shown = page.evaluate("document.querySelector('#chooser').dataset.state")
        assert shown == state, f"the chooser shows {shown!r} for the {name} folder, not {state!r}"
        if name == "truncated":
            assert page.locator("#chooser-truncated").is_visible(), "a cut-short listing does not say so"
        if name == "unreadable":
            assert page.locator("#chooser-up").is_enabled() and page.locator("#chooser-select").is_disabled(), \
                "an unreadable folder must offer 'up' and must not be choosable"
        page.locator("#chooser-close").click()
    page.evaluate("galleryListDelay = 3000")
    page.locator('[data-browse="dir"][data-target="bf-dir-path"]').click()
    assert page.evaluate("document.querySelector('#chooser').dataset.state") == "loading", "the chooser shows no loading state"
    page.locator("#chooser-close").click()
    page.evaluate("galleryListDelay = 0")
    page.evaluate(f"document.getElementById('bf-dir-path').value = '/storage/emulated/0/Download'")
    page.locator("#dis-eq .disclosure-head").click()
    page.locator("#bf-eq-slots .eq-slot").first.locator("button").first.click()
    page.wait_for_function("document.querySelector('#chooser').dataset.state === 'ready'")
    page.locator('.chooser-entry[data-kind=file]').first.click()
    page.wait_for_function("state.eqChoices.both.path === '/storage/emulated/0/Download/HD800S left.csv'")
    assert not errors, f"storage and chooser checks: page errors {errors}"
    context.close()


def android_back_checks(browser):
    context, page, errors = open_android(browser, before="window.galleryBrirSteps = 1;")
    active = lambda: page.evaluate("galleryBackActive")
    page.wait_for_timeout(200)
    assert active() == 0, "a back handler is registered with nothing to go back from (back would not leave the app)"
    assert page.evaluate("handleBack()") is False, "handleBack() reports doing something with nothing open"
    page.evaluate(f"document.getElementById('bf-dir-path').value = {json.dumps(ANDROID_DIR)}")
    page.locator("#btn-generate-brir").click()
    page.locator('#job-sheet[data-status="succeeded"]').wait_for()
    page.evaluate("document.getElementById('nav-settings').click()")
    page.evaluate("showUpdateModal({update_available: true, current_version: '3.21.0', latest_version: '3.22.0',"
                  " download_url: 'x.apk', release_notes: '- a', release_url: null})")
    page.evaluate("window.chosen = 'pending'; void openChooser('dir', '').then(p => window.chosen = p)")
    page.wait_for_function("document.querySelector('#chooser').dataset.state !== 'loading'")
    page.evaluate("window.asked = 'pending'; void confirmDialog('Sure?').then(ok => window.asked = ok)")
    page.evaluate("openTipSheet(document.querySelector('#bf-room-mode-row .info-tip'))")
    page.evaluate("openOptionSheet(document.getElementById('sf-theme'))")
    page.wait_for_function("galleryBackActive === 1")
    for name, probe in (("the options", "#option-sheet"), ("the tip", "#tip-sheet"), ("the ask dialog", "#ask-modal"),
                        ("the chooser", "#chooser"), ("the update dialog", "#update-modal"), ("the job sheet", "#job-sheet")):
        assert page.evaluate("galleryPressBack()"), f"no back handler while {name} is open"
        page.wait_for_timeout(100)
        assert page.locator(probe).is_hidden(), \
            f"back did not close {name} next (order: options, tip, ask, chooser, update, job sheet)"
    assert page.evaluate("asked") is False, "back did not answer the ask dialog as its cancel"
    assert page.evaluate("chosen") is None, "back did not close the chooser without a choice"
    assert page.evaluate("document.documentElement.dataset.view") == "settings", "back left the view before the sheets were closed"
    page.evaluate("galleryPressBack()")
    page.wait_for_function("document.documentElement.dataset.view === 'processing'")
    page.wait_for_function("galleryBackActive === 0")
    assert page.evaluate("handleBack()") is False, "handleBack() reports doing something once everything is closed"
    assert page.evaluate("galleryBackRegistered === galleryBackUnregistered"), "a back handler was registered and never given back"
    context.close()
    # A running job: back never leaves the app (Android ends the process with the activity).
    context, page, errors2 = open_android(browser, before="window.galleryBrirSteps = 2; window.galleryBrirHold = true;")
    page.evaluate(f"document.getElementById('bf-dir-path').value = {json.dumps(ANDROID_DIR)}")
    page.locator("#btn-generate-brir").click()
    page.wait_for_function("document.querySelectorAll('#brir-steps li.done').length === 1")
    assert page.evaluate("handleBack()") is True and page.locator("#job-sheet").is_visible(), \
        "while a job runs, back put the job sheet away (it must stay)"
    page.locator("#job-sheet-close").click()
    page.wait_for_function("galleryBackActive === 1")
    assert page.evaluate("handleBack()") is True and page.locator("#job-sheet").is_visible(), \
        "while a job runs with nothing open on the processing view, back did not bring the sheet back (it would leave the app)"
    page.locator("#job-sheet-close").click()
    page.evaluate("document.getElementById('nav-info').click()")
    page.evaluate("openTipSheet(document.querySelector('#bf-room-mode-row .info-tip'))")
    page.evaluate("handleBack()")
    assert page.locator("#tip-sheet").is_hidden() and page.locator("#job-sheet").is_hidden(), \
        "while a job runs, back must still close an open tip first"
    page.evaluate("handleBack()")
    assert page.locator("#job-sheet").is_visible(), "while a job runs, back on another view did not show the job sheet"
    page.evaluate("galleryBrirHold = false")
    page.wait_for_function("document.documentElement.dataset.jobStatus === 'succeeded'")
    page.evaluate("handleBack()")
    assert page.locator("#job-sheet").is_hidden(), "after the job ended, back did not put the sheet away"
    page.evaluate("handleBack()")
    page.wait_for_function("document.documentElement.dataset.view === 'processing' && galleryBackActive === 0")
    assert not errors and not errors2, f"back checks: page errors {errors} {errors2}"
    context.close()


def android_outside_tap_checks(browser):
    """Android closes a sheet or dialog when the dimmed area around it is tapped, not only by its button."""
    context, page, errors = open_android(browser)
    outside = (206, 140)  # on the page, far above anything that rises from the bottom

    page.locator("#dis-room .disclosure-head").click()
    page.locator("#bf-room-mode-row .info-tip").click()
    page.locator("#tip-sheet:not([hidden])").wait_for()
    box = page.locator("#tip-sheet").bounding_box()
    assert box["y"] > outside[1] + 100, f"the tip sheet reaches the spot the check taps: {box}"
    page.touchscreen.tap(box["x"] + 40, box["y"] + 30)
    assert page.locator("#tip-sheet").is_visible(), "a tap on the tip sheet itself closed it"
    page.touchscreen.tap(*outside)
    page.locator("#tip-sheet").wait_for(state="hidden")
    page.locator("#bf-room-mode-row .info-tip").click()
    page.locator("#tip-sheet:not([hidden])").wait_for()
    page.touchscreen.tap(206, 28)  # the app bar is under the dimmed area too
    page.locator("#tip-sheet").wait_for(state="hidden")

    for call, cancelled in (("confirmDialog('Sure?')", False), ("noticeDialog('Done.')", None)):
        page.evaluate(f"window.asked = 'pending'; void {call}.then(answer => window.asked = answer)")
        page.locator("#ask-modal:not([hidden])").wait_for()
        page.touchscreen.tap(*page.evaluate("""() => {
          const rect = document.getElementById('ask-modal-message').getBoundingClientRect();
          return [rect.left + 8, rect.top + 8];
        }"""))
        assert page.evaluate("asked") == "pending", f"a tap on the text of {call} answered it"
        page.touchscreen.tap(*outside)
        page.locator("#ask-modal").wait_for(state="hidden")
        page.wait_for_function("window.asked !== 'pending'")
        assert page.evaluate("asked") == cancelled, f"a tap outside {call} answered {page.evaluate('asked')!r}"

    # A press that starts inside the dialog and is let go outside is not a tap outside.
    page.evaluate("window.asked = 'pending'; void confirmDialog('Sure?').then(answer => window.asked = answer)")
    page.locator("#ask-modal:not([hidden])").wait_for()
    inside = page.evaluate("""() => {
      const rect = document.getElementById('ask-modal-message').getBoundingClientRect();
      return [rect.left + 8, rect.top + 8];
    }""")
    page.mouse.move(*inside)
    page.mouse.down()
    page.mouse.move(*outside)
    page.mouse.up()
    assert page.evaluate("asked") == "pending", "a press that began inside the ask dialog and ended outside answered it"
    page.locator("#ask-modal-cancel").click()

    page.evaluate("showUpdateModal({update_available: true, current_version: '3.21.0', latest_version: '3.22.0',"
                  " download_url: 'x.apk', release_notes: '- a', release_url: null})")
    page.locator("#update-modal:not([hidden])").wait_for()
    page.touchscreen.tap(*outside)
    page.locator("#update-modal").wait_for(state="hidden")

    assert not errors, f"the Android page reported errors during the outside-tap checks: {errors}"
    context.close()
    # The first-run language choice has no way out but a choice.
    context, page, errors = open_android(browser, before="window.galleryFirstRun = true;")
    page.locator("#language-modal:not([hidden])").wait_for()
    page.touchscreen.tap(*outside)
    page.wait_for_timeout(150)
    assert page.locator("#language-modal").is_visible(), "a tap outside closed the first-run language choice"
    context.close()


# What a select reports (input, change), and whether the web view's own list was ever open. The list opens
# from the press, and it closes again by itself once focus moves into the sheet, so a look after the tap
# would miss it: the listeners look while the finger is still on the select.
ANDROID_SELECT_EVENTS = """() => { window.selectEvents = []; window.selectNative = [];
  for (const type of ['input', 'change']) document.addEventListener(type, e => {
    if (e.target instanceof HTMLSelectElement) selectEvents.push(`${e.target.id || e.target.dataset.roomField}:${type}`); }, true);
  for (const type of ['mouseup', 'click', 'keyup']) window.addEventListener(type, e => {
    const select = e.target instanceof Element ? e.target.closest('select') : null;
    if (select && select.matches(':open')) selectNative.push(`${select.id || select.dataset.roomField}:${type}`); }, true); }"""
ANDROID_OPTION_ROWS = "() => [...document.querySelectorAll('#option-sheet-list .option-row')].map(r => r.textContent)"
# The focused element and whether it wears the keyboard's ring.
ANDROID_FOCUS_RING = """() => { const e = document.activeElement; const style = getComputedStyle(e);
  return {id: e.id, row: e.classList.contains('option-row'), ring: style.outlineStyle !== 'none', offset: style.outlineOffset}; }"""
ANDROID_OPTION_CHOSEN = ("() => [...document.querySelectorAll('#option-sheet-list .option-row[aria-selected=true]')]"
                         ".map(r => r.textContent)")
# Every select of the page, shown or not: its options open as rows under a title, and nothing is wider than the sheet.
ANDROID_OPTION_SHEETS = """() => { const bad = []; let count = 0;
  for (const select of document.querySelectorAll('select')) {
    const name = select.id || select.getAttribute('aria-label') || select.dataset.roomField;
    const was = select.disabled; select.disabled = false;
    openOptionSheet(select);
    const sheet = document.getElementById('option-sheet'); const list = document.getElementById('option-sheet-list');
    const title = document.getElementById('option-sheet-title');
    if (sheet.hidden) bad.push(`${name}: the sheet did not open`);
    else {
      count += 1;
      if (!title.textContent.trim() || title.hidden) bad.push(`${name}: no title`);
      if (/[:：] *$/.test(title.textContent)) bad.push(`${name}: the title ends with a colon: ${title.textContent}`);
      const rows = [...list.querySelectorAll('.option-row')].map(r => r.textContent);
      const options = [...select.options].map(o => o.label);
      if (JSON.stringify(rows) !== JSON.stringify(options)) bad.push(`${name}: rows ${rows} for options ${options}`);
      if (rows.some(r => !r.trim())) bad.push(`${name}: an empty row`);
      if (list.scrollWidth > list.clientWidth || sheet.scrollWidth > sheet.clientWidth) bad.push(`${name}: wider than the sheet`);
      if ([...list.querySelectorAll('.option-row')].some(r => r.getBoundingClientRect().height < 47.5)) bad.push(`${name}: a row under 48 px`);
      if (sheet.getBoundingClientRect().top < innerHeight * 0.2) bad.push(`${name}: the sheet covers the whole screen`);
    }
    closeOptionSheet(); select.disabled = was;
  }
  return {bad, count}; }"""


def android_tap(page, selector):
    """A finger's tap on the middle of an element, as the web view receives one."""
    target = page.locator(selector).first
    target.scroll_into_view_if_needed()
    box = target.bounding_box()
    page.touchscreen.tap(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)


def android_option_sheet_checks(browser):
    """A select opens its options in the page's own sheet, never in the web view's dialog, and a choice
    there is the choice the select reports."""
    catalogs = {code: catalog(code) for code in ("en", "ko")}
    context, page, errors = open_android(browser, before=ANDROID_LANGUAGES + "window.galleryCatalogs = "
                                         + json.dumps(catalogs, ensure_ascii=False) + ";")
    page.evaluate(ANDROID_SELECT_EVENTS)
    sheet = page.locator("#option-sheet")
    native = lambda selector: page.evaluate(
        "s => selectNative.length > 0 || document.querySelector(s).matches(':open')", selector)
    outside = (206, 60)
    assert page.evaluate("CSS.supports('selector(:open)')"), "this browser cannot tell whether a select's own list is open"

    # The language list: a finger's tap opens the sheet and not the web view's list. The view
    # changes by script, so the browser has seen no focus by pointer before the tap: that is when it
    # would draw the keyboard's ring on focus the page moves (the emulator's first screenshot had it).
    page.evaluate("document.getElementById('nav-settings').click()")
    android_tap(page, "#sf-language")
    sheet.wait_for()
    page.wait_for_timeout(300)
    focus = page.evaluate(ANDROID_FOCUS_RING)
    assert focus["row"] and not focus["ring"], f"after a tap the focused row wears the keyboard's ring: {focus}"
    assert not native("#sf-language"), "a tap on a select opened the web view's own list as well"
    assert page.locator("#option-scrim").is_visible(), "the option sheet has no scrim"
    assert page.locator("#option-sheet-title").inner_text() == "Select Language", \
        f"the option sheet is titled {page.locator('#option-sheet-title').inner_text()!r}"
    assert page.evaluate(ANDROID_OPTION_ROWS) == ["English", "한국어", "Français", "Deutsch", "Español", "日本語",
                                                  "简体中文", "繁體中文", "Русский"], "the rows are not the select's options"
    assert page.evaluate(ANDROID_OPTION_CHOSEN) == ["English"], "the chosen option is not the one marked"
    assert page.evaluate("document.activeElement.closest('#option-sheet') !== null"), "focus did not move into the sheet"
    assert page.evaluate("galleryBackActive") == 1, "no back handler while the option sheet is open"
    box = sheet.bounding_box()
    assert box["y"] + box["height"] == 915 and box["y"] > 200, f"the option sheet is not a sheet from the bottom: {box}"
    title = page.locator("#option-sheet-title").bounding_box()
    page.touchscreen.tap(title["x"] + 200, title["y"] + 8)
    assert sheet.is_visible(), "a tap on the sheet's title closed it"
    page.touchscreen.tap(*outside)
    sheet.wait_for(state="hidden")
    assert page.evaluate("selectEvents") == [] and page.evaluate("document.getElementById('sf-language').value") == "en", \
        "closing the sheet without a choice changed the select"
    focus = page.evaluate(ANDROID_FOCUS_RING)
    assert focus["id"] == "sf-language", f"focus did not return to the select: {focus}"
    assert not focus["ring"], "the select wears the keyboard's ring after a sheet closed by a tap"

    # A choice: the select's value, one input and one change event, and what listens to them.
    android_tap(page, "#sf-language")
    sheet.wait_for()
    android_tap(page, '#option-sheet-list .option-row:has-text("한국어")')
    sheet.wait_for(state="hidden")
    page.wait_for_function("document.documentElement.lang === 'ko'")
    assert page.evaluate("selectEvents") == ["sf-language:input", "sf-language:change"], \
        f"a choice sent {page.evaluate('selectEvents')}"
    assert page.evaluate("document.getElementById('sf-language').value") == "ko"
    focus = page.evaluate(ANDROID_FOCUS_RING)
    assert focus["id"] == "sf-language" and not focus["ring"], \
        f"after a choice by a tap the select wears the keyboard's ring: {focus}"
    # The same option again closes the sheet and reports nothing.
    page.evaluate("selectEvents.length = 0")
    android_tap(page, "#sf-language")
    sheet.wait_for()
    assert page.locator("#option-sheet-title").inner_text() == "언어 선택", "the title did not follow the language"
    assert page.evaluate(ANDROID_OPTION_CHOSEN) == ["한국어"]
    android_tap(page, '#option-sheet-list .option-row[aria-selected="true"]')
    sheet.wait_for(state="hidden")
    assert page.evaluate("selectEvents") == [], "choosing the chosen option again reported a change"

    # Back and Escape close it without a choice.
    android_tap(page, "#sf-theme")
    sheet.wait_for()
    assert page.evaluate("handleBack()") is True and sheet.is_hidden(), "back did not close the option sheet"
    assert page.evaluate("document.documentElement.dataset.view") == "settings", "back left the view with the option sheet"
    android_tap(page, "#sf-theme")
    sheet.wait_for()
    page.keyboard.press("Escape")
    sheet.wait_for(state="hidden")
    assert page.evaluate("selectEvents") == []

    # The keyboard: Enter on the select opens the sheet, the arrows walk the rows, Enter chooses.
    page.locator("#sf-theme").focus()
    before = page.evaluate("document.getElementById('sf-theme').selectedIndex")
    page.keyboard.press("Enter")
    sheet.wait_for()
    assert not native("#sf-theme"), "Enter on a select opened the web view's own list"
    focus = page.evaluate(ANDROID_FOCUS_RING)
    assert focus["row"] and focus["ring"] and focus["offset"] == "-2px", \
        f"opened by a key, the focused row has no ring inside the row (the list cuts one outside): {focus}"
    page.keyboard.press("ArrowDown" if before == 0 else "ArrowUp")
    page.keyboard.press("Enter")
    sheet.wait_for(state="hidden")
    focus = page.evaluate(ANDROID_FOCUS_RING)
    assert focus["id"] == "sf-theme" and focus["ring"], f"after a choice by the keyboard the select has no ring: {focus}"
    after = page.evaluate("document.getElementById('sf-theme').selectedIndex")
    assert after == (1 if before == 0 else before - 1), f"the arrow keys chose option {after} from {before}"
    assert page.evaluate("selectEvents") == ["sf-theme:input", "sf-theme:change"]
    page.locator("#sf-theme").focus()
    for key in ("Space", "ArrowDown", "ArrowUp"):
        page.keyboard.press(key)
        sheet.wait_for()
        assert not native("#sf-theme"), f"{key} on a select opened the web view's own list"
        page.keyboard.press("Escape")
        sheet.wait_for(state="hidden")

    # An option that cannot be chosen is a row that cannot be tapped.
    page.evaluate("document.getElementById('sf-theme').options[0].disabled = true; selectEvents.length = 0")
    chosen = page.evaluate("document.getElementById('sf-theme').selectedIndex")
    android_tap(page, "#sf-theme")
    sheet.wait_for()
    assert page.locator("#option-sheet-list .option-row").first.is_disabled(), "a disabled option's row can be chosen"
    android_tap(page, "#option-sheet-list .option-row")
    page.wait_for_timeout(150)
    assert page.evaluate("document.getElementById('sf-theme').selectedIndex") == chosen and page.evaluate("selectEvents") == [], \
        "a tap on a disabled option chose it"
    page.evaluate("closeOptionSheet(); document.getElementById('sf-theme').options[0].disabled = false")

    # The processing view: a choice in the sheet does what the select's listeners do, and a
    # select that is off opens nothing.
    page.locator("#nav-processing").click()
    page.locator("#dis-room .disclosure-head").click()
    assert page.locator("#bf-specific-limit-row").is_hidden()
    android_tap(page, "#bf-room-range")
    sheet.wait_for()
    assert not native("#bf-room-range")
    android_tap(page, "#option-sheet-list .option-row >> nth=-1")
    sheet.wait_for(state="hidden")
    assert page.evaluate("document.getElementById('bf-room-range').value") == "legacy"
    assert page.locator("#bf-specific-limit-row").is_visible(), "the room range chosen in the sheet did not show its rows"
    assert page.evaluate("gatherBrirPayload().room_range") == "legacy", "the request does not carry the sheet's choice"
    page.evaluate("document.getElementById('adv-tab-output').click()")
    assert page.locator("#ba-fs").is_disabled()
    android_tap(page, "#ba-fs")
    page.wait_for_timeout(200)
    assert sheet.is_hidden() and not native("#ba-fs"), "a disabled select opened a list"

    # A select made after the page was wired (the measurement table) opens the sheet too, titled
    # with the words it gives a screen reader.
    page.evaluate(ANDROID_HELPERS)
    page.evaluate("h.set('bf-room-source','file'); h.set('bf-room-file','D:/Measurements/living room.mdat'); selectEvents.length = 0")
    slot = '#bf-room-file-result select[data-room-field="slot"]'
    page.locator(slot).first.wait_for()
    label = page.locator(slot).first.get_attribute("aria-label")
    was = page.locator(slot).first.input_value()
    android_tap(page, slot)
    sheet.wait_for()
    assert not native(slot), "a tap on a measurement table's select opened the web view's own list"
    assert page.locator("#option-sheet-title").inner_text() == label, \
        f"the table select's sheet is titled {page.locator('#option-sheet-title').inner_text()!r}, not {label!r}"
    row = page.locator('#option-sheet-list .option-row[aria-selected="false"]').first
    picked = row.inner_text()
    row.scroll_into_view_if_needed()
    android_tap(page, f'#option-sheet-list .option-row[aria-selected="false"]')
    sheet.wait_for(state="hidden")
    assert page.evaluate("selectEvents") == ["slot:input", "slot:change"], f"the table select sent {page.evaluate('selectEvents')}"
    assert page.locator(f'{slot} option:checked').first.inner_text() == picked != was

    # A long list scrolls inside the sheet with the chosen option in sight.
    page.evaluate("""() => { const select = document.querySelector('#bf-room-file-result select[data-room-field="slot"]');
      select.selectedIndex = select.options.length - 3; openOptionSheet(select); }""")
    fits = page.evaluate("""() => { const list = document.getElementById('option-sheet-list');
      const row = list.querySelector('[aria-selected=true]').getBoundingClientRect(); const box = list.getBoundingClientRect();
      return {scrolls: list.scrollHeight > list.clientHeight, inside: row.top >= box.top && row.bottom <= box.bottom,
              sheet: document.getElementById('option-sheet').getBoundingClientRect().top}; }""")
    assert fits["scrolls"] and fits["inside"] and fits["sheet"] > 200, f"a long option list: {fits}"
    page.evaluate("closeOptionSheet()")

    assert page.evaluate("selectNative") == [], f"the web view's own list opened: {page.evaluate('selectNative')}"
    # Every select of the page, in both languages the screenshots use.
    for code in ("en", "ko"):
        page.evaluate(f"changeLanguage('{code}')")
        page.wait_for_function(f"document.documentElement.lang === '{code}'")
        result = page.evaluate(ANDROID_OPTION_SHEETS)
        assert not result["bad"] and result["count"] >= 20, f"{code}: option sheets: {result}"
    assert not errors, f"the Android page reported errors during the option sheet checks: {errors}"
    context.close()


def android_job_checks(browser):
    context, page, errors = open_android(browser, before="window.galleryBrirSteps = 3; window.galleryBrirHold = true;")
    root = lambda key: page.evaluate(f"document.documentElement.dataset.{key}")
    assert root("jobStatus") == "idle" and root("jobKind") is None, "the root does not report an idle job (data-job-status)"
    page.evaluate(f"document.getElementById('bf-dir-path').value = {json.dumps(ANDROID_DIR)}")
    page.locator("#btn-generate-brir").click()
    page.wait_for_function("document.querySelectorAll('#brir-steps li.done').length === 2")
    assert page.locator("#job-sheet").is_visible(), "starting a BRIR job did not open the job sheet"
    assert root("jobKind") == "brir" and root("jobStatus") == "running", "the root does not report the running BRIR job"
    assert page.locator("#brir-steps li.current").count() == 1, "the job sheet does not mark the stage in flight"
    assert page.locator(".job-log").get_attribute("open") is None, "the job log is not folded by default"
    page.locator("#job-sheet-close").click()
    assert page.locator("#job-bar").is_visible(), "a put-away job shows no bar"
    assert page.locator("#job-bar-title").inner_text() == page.evaluate("t('cli_running_room_correction')"), \
        "the bar does not name the stage in flight"
    page.locator("#job-bar").click()
    assert page.locator("#job-sheet").is_visible(), "the bar does not bring the job sheet back"
    page.evaluate("galleryBrirHold = false")
    page.locator('#job-sheet[data-status="succeeded"]').wait_for()
    assert page.locator("#job-sheet-output").inner_text() == ANDROID_DIR, "the finished job does not show the output folder"
    assert page.locator("#brir-alignment").is_visible(), "the finished job does not show the alignment report"
    page.evaluate("galleryOpenPathFails = true")
    page.locator("#btn-open-output").click()
    page.locator("#brir-open-failed").wait_for()
    assert ANDROID_DIR in page.locator("#brir-open-failed").inner_text(), \
        "a failed 'open output folder' does not show the folder's path"
    page.locator("#job-sheet-done").click()
    assert page.locator("#job-bar").is_hidden(), "the bar stays after the outcome was seen"
    assert not errors, f"BRIR job: page errors {errors}"
    context.close()
    context, page, errors = open_android(browser, before="window.galleryBrirStatus = 'failed'; window.galleryBrirError = "
        "{code: 'INVALID_REQUEST', message: 'No HRIR recordings found in the directory.', details: {}, retryable: false};"
        " window.galleryBrirSteps = 1;")
    page.evaluate(f"document.getElementById('bf-dir-path').value = {json.dumps(ANDROID_DIR)}")
    page.locator("#btn-generate-brir").click()
    page.locator('#job-sheet[data-status="failed"]').wait_for()
    assert page.locator("#job-sheet-error").inner_text() == page.evaluate("t('error_no_hrir_recordings')"), \
        "a failed job does not show the failure sentence"
    assert not errors, f"failed BRIR job: page errors {errors}"
    context.close()
    for scenario, expected in (("idle", "empty"), ("planning", "planning"), ("idle", "ready"), ("nothing", "nothing"),
                               ("error", "error")):
        context, page, errors = open_android(browser, scenario=scenario)
        page.locator("#nav-recovery").click()
        if expected != "empty":
            android_fill(page, "#recovery-dir-path", ANDROID_DIR)
        page.locator(f'#recovery-inventory[data-state="{expected}"]').wait_for()
        assert page.locator("#btn-start-recovery").is_enabled() == (expected == "ready"), \
            f"the restore button is {'off' if expected == 'ready' else 'on'} in the {expected} state"
        if expected == "ready":
            page.locator("#btn-start-recovery").click()
            page.locator('.recovery-result[data-status="succeeded"]').wait_for()
            assert page.locator('.recovery-ledger-row[data-status="created"]').count() == 1, \
                "the recovery run does not mark the created file"
            assert page.evaluate("document.documentElement.dataset.jobKind") == "output_recovery", \
                "the root does not report the recovery job"
        assert not errors, f"recovery {expected}: page errors {errors}"
        context.close()
    context, page, errors = open_android(browser, scenario="update")
    page.locator("#update-modal:not([hidden])").wait_for()
    assert page.locator("#update-now").inner_text() == page.evaluate("t('update_button_download')"), \
        "the Android update dialog does not offer a download"
    page.locator("#update-now").click()
    page.locator("#update-result:not([hidden])").wait_for()
    assert page.locator("#update-result").inner_text() == page.evaluate("t('update_apk_message')") \
        and page.locator("#update-close").is_visible() and page.locator("#update-restart").is_hidden(), \
        "the APK update does not end with the browser sentence and a Close button"
    assert not errors, f"APK update: page errors {errors}"
    context.close()


# Navigation labels and buttons whose text is wider than their box (cut off with an ellipsis).
ANDROID_CUT_LABELS = """() => [...document.querySelectorAll('.nav-label, .btn, .seg-btn')]
  .filter(node => node.getClientRects().length && node.scrollWidth > node.clientWidth + 1)
  .map(node => `"${(node.textContent || '').trim().slice(0, 40)}" ${node.scrollWidth} > ${node.clientWidth}`)"""


def android_language_checks(browser):
    catalogs = {code: catalog(code) for code in ALL_LANGUAGES}
    keys = sorted(catalogs["en"])
    # The narrowest phone: a label that fits here fits everywhere.
    context, page, errors = open_android(browser, width=360, height=740, before="window.galleryCatalogs = "
                                         + json.dumps(catalogs, ensure_ascii=False) + ";")
    for code in ALL_LANGUAGES:
        page.evaluate(f"changeLanguage('{code}')")
        page.wait_for_function(f"document.documentElement.lang === '{code}'")
        # Every view once, the sheets and dialogs with their words in place.
        for view in ("recovery", "settings", "info", "processing"):
            page.locator(f"#nav-{view}").click()
            cut = page.evaluate(ANDROID_CUT_LABELS)
            assert not cut, f"{code}, {view}: labels cut off at 360 px: {cut}"
        page.evaluate("void openChooser('dir', '')")
        page.wait_for_function("document.querySelector('#chooser').dataset.state !== 'loading'")
        page.evaluate("closeChooser(null); openTipSheet(document.querySelector('#bf-room-mode-row .info-tip'))")
        found = page.evaluate(ANDROID_RAW_KEYS, keys)
        page.evaluate("closeTipSheet()")
        assert not found, f"{code}: raw catalog keys on the Android page: {found[:8]}"
        sheets = page.evaluate(ANDROID_OPTION_SHEETS)
        assert not sheets["bad"], f"{code}: option sheets at 360 px: {sheets['bad']}"
        page.evaluate("openOptionSheet(document.getElementById('bf-room-range'))")
        found = page.evaluate(ANDROID_RAW_KEYS, keys)
        page.evaluate("closeOptionSheet()")
        assert not found, f"{code}: raw catalog keys in the option sheet: {found[:8]}"
    page.evaluate("changeTheme('light')")
    assert page.evaluate("document.documentElement.dataset.theme") == "light", "the theme change did not apply"
    assert not errors, f"languages: page errors {errors}"
    context.close()


def android_size_checks(browser):
    for language in ("en", "ko", "de"):
        before = "window.galleryBrirSteps = 2; window.galleryBrirHold = true;"
        if language == "de":
            before += "window.galleryCatalogs = " + json.dumps({"de": catalog("de")}, ensure_ascii=False) + ";"
        context, page, errors = open_android(browser, language="ko" if language == "ko" else "en", width=360, height=740,
                                             before=before)
        page.evaluate(ANDROID_HELPERS)
        if language == "de":
            page.evaluate("changeLanguage('de')")
            page.wait_for_function("document.documentElement.lang === 'de'")
        page.evaluate(f"h.set('bf-dir-path', {json.dumps(ANDROID_DIR)})")

        def measure(where):
            page.wait_for_timeout(150)
            small = page.evaluate(ANDROID_UNDERSIZED)
            assert not small, f"{language}, {where}: controls smaller than 48 px: {small}"
            wide = page.evaluate(ANDROID_OVERFLOW)
            assert not wide, f"{language}, {where}: horizontal scroll at 360 px: {wide}"

        measure("processing")
        for group in ("dis-room", "dis-headphone", "dis-eq", "dis-vbass"):
            page.evaluate(f"h.open('{group}')")
        measure("processing with every group open")
        for mode in ("tuning", "tuning2"):
            page.evaluate(f"setRoomMode('{mode}'); h.check('bf-room-tuning2-mimo', true)")
            measure(f"room correction, {mode}")
        page.evaluate("h.set('bf-room-source','file'); h.set('bf-room-file','D:/m/living room.mdat');"
                      " h.set('bf-hp-source','file'); h.set('bf-hp-file','D:/m/hp.mdat');"
                      " h.set('bf-brir-source','file'); h.set('bf-brir-file','/s/backup.liveproject')")
        page.wait_for_timeout(700)
        measure("measurement file tables")
        page.evaluate("h.set('bf-brir-source','recording'); h.open('dis-recording-sweep');"
                      " h.set('bf-test-signal-source','manual')")
        measure("one recording file and test signal parameters")
        for tab in ADV_TABS:
            page.evaluate(f"h.adv('{tab}')")
            if tab == "time":
                page.evaluate("h.check('ba-decay-per-channel', true)")
            if tab == "output":
                page.evaluate("h.set('ba-layout-files','listed')")
            measure(f"advanced options, {tab}")
        for view in ("recovery", "settings", "info"):
            page.locator(f"#nav-{view}").click()
            if view == "recovery":
                android_fill(page, "#recovery-dir-path", ANDROID_DIR)
                page.locator('#recovery-inventory[data-state="ready"]').wait_for()
            measure(view)
        page.locator("#nav-processing").click()
        page.evaluate("h.set('bf-brir-source','folder')")
        page.locator("#btn-generate-brir").click()
        page.wait_for_function("document.querySelectorAll('#brir-steps li.done').length === 1")
        page.locator(".job-log summary").click()
        measure("the job sheet")
        page.locator("#job-sheet-close").click()
        measure("the job bar")
        page.evaluate("void openChooser('dir', '')")
        page.wait_for_function("document.querySelector('#chooser').dataset.state !== 'loading'")
        measure("the chooser")
        page.evaluate("closeChooser(null); openTipSheet(document.querySelector('#bf-room-mode-row .info-tip'))")
        measure("a tip sheet")
        page.evaluate("closeTipSheet(); void confirmDialog('x')")
        measure("the ask dialog")
        page.evaluate("closeAsk(false); showUpdateModal({update_available: true, current_version: '3.21.0',"
                      " latest_version: '3.22.0', download_url: 'x.apk', release_notes: '- a', release_url: null})")
        measure("the update dialog")
        assert not errors, f"sizes, {language}: page errors {errors}"
        context.close()


def android_checks(browser):
    ids = android_request_checks(browser)
    android_storage_chooser_checks(browser)
    android_back_checks(browser)
    android_outside_tap_checks(browser)
    android_option_sheet_checks(browser)
    android_job_checks(browser)
    android_language_checks(browser)
    android_size_checks(browser)
    print(f"Gallery Android checks: same request in {len(ANDROID_REQUEST_STATES)} states and {ids} request ids,"
          " storage access, chooser, back with a running job, taps outside sheets and dialogs, option sheets for every select,"
          " job sheet, recovery, APK update, nine languages,"
          " 360 px and 48 px OK")




def android_shots(browser, output):
    shots = []
    for theme, language in itertools.product(THEMES, LANGUAGES):
        context, page, errors = open_android(browser, theme, language)
        android_fill(page, "#bf-dir-path", ANDROID_DIR)
        page.wait_for_timeout(300)
        shots.append(shoot_android(page, output, f"android-processing-{language}-{theme}", errors))
        for group in ("room", "headphone", "eq", "vbass"):
            page.locator(f"#dis-{group} .disclosure-head").click()
        page.locator("#bf-eq-preview polyline").first.wait_for()
        shots.append(shoot_android(page, output, f"android-processing-open-{language}-{theme}", errors, full=True))
        page.locator("#nav-recovery").click()
        android_fill(page, "#recovery-dir-path", ANDROID_LONG_DIR)
        page.locator('#recovery-inventory[data-state="ready"]').wait_for()
        shots.append(shoot_android(page, output, f"android-recovery-{language}-{theme}", errors, full=True))
        for view in ("settings", "info"):
            page.locator(f"#nav-{view}").click()
            shots.append(shoot_android(page, output, f"android-{view}-{language}-{theme}", errors, full=True))
        context.close()
    for language in LANGUAGES:
        tag = f"{language}-dark"
        context, page, errors = open_android(browser, "dark", language, before="window.galleryStorage = 'denied';")
        shots.append(shoot_android(page, output, f"android-storage-notice-{tag}", errors))
        android_browse(page, "bf-dir-path")
        shots.append(shoot_android(page, output, f"android-chooser-no-access-{tag}", errors))
        context.close()
        context, page, errors = open_android(browser, "dark", language,
                                             before="window.galleryBrirSteps = 3; window.galleryBrirHold = true;")
        android_fill(page, "#bf-dir-path", ANDROID_LONG_DIR)
        android_browse(page, "bf-dir-path")
        shots.append(shoot_android(page, output, f"android-chooser-folder-{tag}", errors))
        page.locator("#chooser-close").click()
        page.locator("#bf-test-signal-source").select_option("file")
        page.evaluate("document.getElementById('bf-test-signal').value = '/storage/emulated/0/Download/x.wav'")
        android_browse(page, "bf-test-signal", "audio")
        shots.append(shoot_android(page, output, f"android-chooser-file-{tag}", errors))
        page.locator("#chooser-close").click()
        page.locator("#bf-test-signal-source").select_option("auto")
        page.locator("#dis-room .disclosure-head").click()
        page.locator("#bf-room-mode-row .info-tip").click()
        page.locator("#tip-sheet:not([hidden])").wait_for()
        shots.append(shoot_android(page, output, f"android-tip-{tag}", errors))
        page.locator("#tip-sheet-close").click()
        page.locator("#dis-room .disclosure-head").click()
        # Issue #339: the headphone recordings list on the phone, two files and a duplicate.
        page.locator("#dis-headphone .disclosure-head").click()
        page.locator("#bf-headphone-file").fill("headphones.wav")
        page.locator("#bf-hp-file-add").click()
        page.locator("#bf-headphone-file-2").fill("headphones_n.wav")
        page.locator("#bf-hp-file-add").click()
        page.locator("#bf-headphone-file-3").fill("headphones_n.wav")
        page.locator("#dis-headphone").scroll_into_view_if_needed()
        shots.append(shoot_android(page, output, f"android-headphone-files-{tag}", errors))
        page.locator("#dis-headphone .disclosure-head").click()
        page.evaluate("void confirmDialog(t('message_headphones_mono_warning'))")
        page.locator("#ask-modal:not([hidden])").wait_for()
        shots.append(shoot_android(page, output, f"android-ask-{tag}", errors))
        page.locator("#ask-modal-cancel").click()
        page.locator("#btn-generate-brir").click()
        page.wait_for_function("document.querySelectorAll('#brir-steps li.done').length === 2")
        shots.append(shoot_android(page, output, f"android-job-running-{tag}", errors))
        page.locator("#job-sheet-close").click()
        shots.append(shoot_android(page, output, f"android-job-bar-{tag}", errors))
        page.evaluate("galleryBrirHold = false")
        page.locator('#job-bar[data-status="succeeded"]').wait_for()
        page.locator("#job-bar").click()
        shots.append(shoot_android(page, output, f"android-job-succeeded-{tag}", errors))
        context.close()
        context, page, errors = open_android(browser, "dark", language, before=(
            "window.galleryBrirStatus = 'failed'; window.galleryBrirError = {code: 'INVALID_REQUEST',"
            " message: 'No HRIR recordings found in the directory.', details: {}, retryable: false};"
            " window.galleryBrirSteps = 2;"))
        android_fill(page, "#bf-dir-path", ANDROID_DIR)
        page.locator("#btn-generate-brir").click()
        page.locator('#job-sheet[data-status="failed"]').wait_for()
        shots.append(shoot_android(page, output, f"android-job-failed-{tag}", errors))
        context.close()
        context, page, errors = open_android(browser, "dark", language, before=ANDROID_LANGUAGES)
        page.locator("#nav-settings").click()
        android_tap(page, "#sf-language")
        page.locator("#option-sheet:not([hidden])").wait_for()
        shots.append(shoot_android(page, output, f"android-options-{tag}", errors))
        context.close()
        context, page, errors = open_android(browser, "dark", language, scenario="update")
        page.locator("#update-modal:not([hidden])").wait_for()
        shots.append(shoot_android(page, output, f"android-update-{tag}", errors))
        context.close()
        context, page, errors = open_android(browser, "dark", language, before="window.galleryFirstRun = true;")
        page.locator("#language-modal:not([hidden])").wait_for()
        shots.append(shoot_android(page, output, f"android-first-run-{tag}", errors))
        context.close()
    assert len(shots) == ANDROID_SHOTS, f"expected {ANDROID_SHOTS} Android PNGs, got {len(shots)}"
    return shots


def render_gallery(output):
    from playwright.sync_api import sync_playwright

    output.mkdir(parents=True, exist_ok=True)
    shots = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        # The Android page first: it is the newest, and a break there fails within minutes.
        android_checks(browser)
        behavior_checks(browser)
        dialog_checks(browser)
        job_run_checks(browser)
        channel_order_checks(browser)
        short_output_checks(browser)
        recording_cancel_checks(browser)
        fill_lfe_checks(browser)
        sofa_checks(browser)
        itd_checks(browser)
        advanced_checks(browser)
        layout_checks(browser)
        guided_checks(browser)
        polarity_checks(browser)
        room_phase_checks(browser)
        room_tuning2_checks(browser)
        room_table_checks(browser)
        room_file_checks(browser)
        brir_file_checks(browser)
        brir_recording_checks(browser)
        brir_recording_error_checks(browser)
        headphone_file_checks(browser)
        frontend_checks(browser)
        vbass_checks(browser)
        test_signal_checks(browser)
        tooltip_checks(browser)
        shell_checks(browser)
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "idle")
            for view in VIEWS:
                navigate(page, view)
                shots.append(shoot(page, output, f"{view}-{skin}-{language}-{theme}", errors))
            context.close()
        for theme, language in itertools.product(THEMES, LANGUAGES):
            context, page, errors = open_page(browser, "studio", theme, language, "idle")
            navigate(page, "processing")
            page.locator("#btn-generate-brir").click()
            page.locator("#brir-alignment:not([hidden])").wait_for()
            assert page.locator("#brir-alignment-rows tr").count() == 7
            assert page.locator("#brir-alignment .align-flag.warn").count() == 3
            shots.append(shoot(page, output, f"processing-itd-report-studio-{language}-{theme}", errors))
            context.close()
        for theme, language, scenario in itertools.product(THEMES, LANGUAGES, RECOVERY_STATES):
            context, page, errors = open_page(browser, "studio", theme, language, scenario)
            navigate(page, "recovery")
            if scenario != "empty":
                page.locator("#recovery-include-hangloose").check()
                page.locator("#recovery-dir-path").fill("C:/Impulcifer/output")
                expected = "ready" if scenario == "succeeded" else scenario
                page.locator(f'#recovery-inventory[data-state="{expected}"]').wait_for()
                if scenario == "succeeded":
                    page.locator("#btn-start-recovery").click()
                    page.locator('.recovery-result[data-status="succeeded"]').wait_for()
                    assert page.locator('#recovery-ledger [data-file="hrir.wav"]').get_attribute("data-status") == "created"
                    assert page.locator("#btn-open-recovery-output").is_visible()
                elif scenario == "ready":
                    assert page.locator('#recovery-ledger [data-file="Hangloose/FL.wav"]').count() == 1
            assert page.locator("#btn-start-recovery").is_enabled() == (scenario == "ready")
            shots.append(shoot(page, output, f"recovery-studio-{language}-{theme}-{scenario}", errors))
            context.close()
        for skin, theme, language, scenario in itertools.product(SKINS, THEMES, LANGUAGES, ("disabled", "refused")):
            context, page, errors = open_page(browser, skin, theme, language, scenario)
            if scenario == "disabled":
                assert page.locator("#rf-share-mode").is_disabled()
                assert page.locator("#rf-share-mode-hint").is_visible()
            else:
                page.locator("#rf-share-mode").select_option("exclusive")
                page.locator("#btn-record-headphones").click()
                answer(page)
                page.wait_for_function("document.querySelector('[data-rec-detail]').textContent.includes('AUDCLNT_E_DEVICE_IN_USE')")
                if skin == "stable":
                    # Stable runs jobs in a dialog, so the refusal is also told in a notice.
                    page.locator("#ask-modal:not([hidden])").wait_for()
                    assert "AUDCLNT_E_DEVICE_IN_USE" in page.locator("#ask-modal-message").inner_text()
                    assert page.locator("#ask-modal-cancel").is_hidden()
                assert native_dialogs(page) == 0
            shots.append(shoot(page, output, f"recorder-{skin}-{language}-{theme}-{scenario}", errors))
            context.close()
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "idle")
            navigate(page, "recorder")
            page.locator("#rf-sweep-layout").select_option("22.2")
            page.locator("#rf-layout-use-all").click()
            page.locator("#rf-layout-row").scroll_into_view_if_needed()
            shots.append(shoot(page, output, f"recorder-{skin}-{language}-{theme}-layout-22.2", errors))
            context.close()
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "darwin")
            navigate(page, "recorder")
            page.locator("#rf-sweep-layout").select_option("7.1")
            page.locator("#rf-channel-order-row").scroll_into_view_if_needed()
            shots.append(shoot(page, output, f"recorder-{skin}-{language}-{theme}-hdmi-order", errors))
            page.locator("#btn-start-recording").click()
            page.locator("#ask-modal:not([hidden])").wait_for()
            shots.append(shoot(page, output, f"recorder-{skin}-{language}-{theme}-confirm", errors))
            context.close()
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "darwin")
            navigate(page, "recorder")
            page.locator("#rf-sweep-layout").select_option("7.1.4")
            page.locator("#rf-channel-shortage").scroll_into_view_if_needed()
            shots.append(shoot(page, output, f"recorder-{skin}-{language}-{theme}-short-output", errors))
            context.close()
        for skin, theme, language, scenario in itertools.product(SKINS, THEMES, LANGUAGES, EQ_SCENARIOS):
            context, page, errors = open_page(browser, skin, theme, language, scenario)
            navigate(page, "processing")
            open_eq(page)
            page.wait_for_function("galleryCalls.some(c => c.method === 'inspect_eq')")
            if scenario == "eq-mixed":
                page.locator("#bf-eq-slots .eq-slot").nth(1).locator(".btn-link").first.click()
                page.locator('#bf-eq-slots .eq-slot[data-state="error"]').wait_for()
                page.locator("#bf-eq-slots .eq-slot").nth(2).locator(".btn-link").last.click()
                page.wait_for_function("galleryCalls.filter(c => c.method === 'inspect_eq').at(-1).args[0].eq_right_file === false")
                page.locator("#bf-eq-preview-label.eq-error").wait_for()
                assert page.locator("#bf-eq-preview").get_attribute("hidden") is not None
            else:
                page.locator("#bf-eq-preview polyline").first.wait_for()
            page.wait_for_timeout(50)
            shots.append(shoot(page, output, f"processing-eq-{skin}-{language}-{theme}-{scenario}", errors))
            context.close()
        for theme, language in itertools.product(THEMES, LANGUAGES):
            context, page, errors = open_page(browser, "studio", theme, language, "idle")
            navigate(page, "processing")
            disclosure(page, "headphone", True)
            adv_switch(page, "tone", True)
            page.locator("#ba-bass-gain").fill("4")
            page.locator("#ba-balance").select_option("mids")
            adv_switch(page, "time", True)
            page.locator("#ba-decay-per-channel").check()
            for channel, value in (("FL", "300"), ("FR", "300"), ("FC", "250")):
                page.locator(f"#ba-decay-{channel}").fill(value)
            adv_switch(page, "output", True)
            page.locator("#ba-jamesdsp").check()
            page.locator("#ba-resample").check()
            page.locator("#adv-tab-output").click()
            page.locator("#adv-studio").scroll_into_view_if_needed()
            shots.append(shoot(page, output, f"processing-advanced-studio-{language}-{theme}-output-auto", errors))
            page.locator("#ba-layout-files").select_option("listed")
            page.locator("#ba-layout-force-2").check()
            for tab in ADV_TABS:
                page.locator(f"#adv-tab-{tab}").click()
                page.locator("#adv-studio").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-advanced-studio-{language}-{theme}-{tab}", errors))
            context.close()
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "idle")
            navigate(page, "processing")
            disclosure(page, "room", True)
            page.locator("#bf-room-mode-tuning2").click()
            page.locator("#bf-room-tuning2-mimo").check()
            shots.append(shoot(page, output, f"processing-room-tuning2-{skin}-{language}-{theme}", errors))
            if skin == "studio":
                page.locator("#bf-room-tuning2-mimo").uncheck()
                page.locator("#bf-room-tuning2-bands").fill("1000-3000, 6000-9000")
                page.locator("#bf-room-tuning2-dip-limit").check()
                page.locator("#bf-room-tuning2-low-protect").check()
                page.locator("#bf-room-tuning2-bands-row").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-tuning2-bundle1-studio-{language}-{theme}", errors))
                for option in ("mode-decay", "lf-align", "hf-phase"):
                    page.locator(f"#bf-room-tuning2-{option}").check()
                page.locator("#bf-room-tuning2-mode-row").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-tuning2-bundle2-studio-{language}-{theme}", errors))
                page.locator("#bf-room-tuning2-mode").select_option("zero")
                page.locator("#bf-room-tuning2-fir-hint").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-tuning2-bundle2-zero-studio-{language}-{theme}", errors))
                page.locator("#bf-room-tuning2-mode").select_option("mixed")
                page.locator("#bf-room-tuning2-high-basis").select_option("lenient")
                page.locator("#bf-room-tuning2-high-transition").select_option("2")
                page.locator("#bf-room-tuning2-input-hp").fill("25")
                assert page.locator("#bf-room-tuning2-high-volume-hint").is_visible()
                page.locator("#bf-room-tuning2-high-basis-row").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-tuning2-bundle3-studio-{language}-{theme}", errors))
                page.locator("#bf-room-tuning2-mimo").check()
                page.locator("#bf-room-tuning2-mimo-early").fill("20")
                page.locator("#bf-room-tuning2-mimo-ear-guard").check()
                page.locator("#bf-room-tuning2-mimo-ear-guard-row").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-tuning2-bundle4-studio-{language}-{theme}", errors))
            context.close()
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "idle")
            navigate(page, "processing")
            disclosure(page, "room", True)
            page.locator("#bf-room-source").select_option("file")
            for kind, path, rows in (("rew", "D:/Measurements/living room.mdat", 4),
                                     ("dirac", "D:/Dirac/living room.liveproject", 6)):
                page.locator("#bf-room-file").fill(path)
                page.locator("#bf-room-file-result tbody tr").nth(rows - 1).wait_for()
                if kind == "rew":
                    page.locator("#bf-room-file-result tbody tr").nth(3).locator('select[data-room-field="slot"]').select_option("FR")
                page.locator("#bf-room-file-block").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-room-file-{skin}-{language}-{theme}-{kind}", errors))
            context.close()
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "idle")
            navigate(page, "processing")
            page.locator("#bf-brir-source").select_option("file")
            for kind, path, rows in (("rew", "D:/Measurements/living room.mdat", 4),
                                     ("dirac", "D:/Dirac/living room.liveproject", 6)):
                page.locator("#bf-brir-file").fill(path)
                page.locator("#bf-brir-file-result tbody tr").nth(rows - 1).wait_for()
                if kind == "rew":  # a speaker with one ear, as the screen reports it
                    page.locator("#bf-brir-file-result tbody tr").nth(3).locator('select[data-room-field="slot"]').select_option("FR")
                page.locator("#bf-brir-file-block").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-brir-file-{skin}-{language}-{theme}-{kind}", errors))
            context.close()
        # Issue #339: the headphone recordings list (WAV files) in its states, and the result
        # block of a job that averaged three recordings.
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "idle")
            navigate(page, "processing")
            disclosure(page, "headphone", True)
            page.locator("#dis-headphone").scroll_into_view_if_needed()
            shots.append(shoot(page, output, f"processing-headphone-wav-{skin}-{language}-{theme}-default", errors))
            page.locator("#bf-headphone-file").fill("headphones.wav")
            page.locator("#bf-hp-file-add").click()
            page.locator("#bf-headphone-file-2").fill("headphones_n.wav")
            page.locator("#bf-hp-file-add").click()
            page.locator("#bf-headphone-file-3").fill("D:/takes/KSC75/headphones.wav")
            page.locator("#dis-headphone").scroll_into_view_if_needed()
            shots.append(shoot(page, output, f"processing-headphone-wav-{skin}-{language}-{theme}-average", errors))
            page.locator("#bf-headphone-file-3").fill("headphones_n.wav")
            page.locator("#bf-hp-file-add").click()
            page.locator("#bf-headphone-file-4").fill("headphones_nn.wav")
            # The test signal check's verdict for one row, as the service reports it.
            page.evaluate("setHeadphoneSweepMismatches([{file: 'headphones_nn.wav', duration_seconds: 5.13}], 6.15)")
            assert page.locator('#bf-hp-file-list .hp-file-item[data-state="error"]').count() == 1
            assert page.locator("#bf-hp-files-status.hp-files-average").count() == 0, "a failing row takes the average promise away"
            page.locator("#dis-headphone").scroll_into_view_if_needed()
            shots.append(shoot(page, output, f"processing-headphone-wav-{skin}-{language}-{theme}-problems", errors))
            if skin == "studio":  # Stable shows a job in its dialog, without the result reports
                page.locator("#btn-generate-brir").click()
                page.locator("#brir-hp-average:not([hidden])").wait_for()
                page.locator("#brir-hp-average").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-headphone-average-{skin}-{language}-{theme}", errors))
            context.close()
        for skin, theme, language in itertools.product(SKINS, THEMES, LANGUAGES):
            context, page, errors = open_page(browser, skin, theme, language, "idle")
            navigate(page, "processing")
            disclosure(page, "headphone", True)
            page.locator("#bf-hp-source").select_option("file")
            for kind, path, value in (("rew", "D:/Measurements/living room.mdat", "1"),
                                      ("dirac", "D:/Dirac/living room.liveproject", "1@1")):
                page.locator("#bf-hp-file").fill(path)
                page.wait_for_function(f"document.querySelector('#bf-hp-file-result select[data-room-field=\"hp-left\"]')?.value === '{value}'")
                page.locator("#bf-hp-file-block").scroll_into_view_if_needed()
                shots.append(shoot(page, output, f"processing-headphone-file-{skin}-{language}-{theme}-{kind}", errors))
            context.close()
        for theme, language in itertools.product(THEMES, LANGUAGES):
            context, page, errors = open_page(browser, "studio", theme, language, "update")
            navigate(page, "info")
            page.locator("#btn-check-updates").click()
            page.locator("#update-modal:not([hidden])").wait_for()
            notes = page.locator("#update-notes")
            assert notes.locator(".notes-heading").count() > 0 and notes.locator("li").count() > 0
            assert notes.locator("strong").count() > 0
            assert "**" not in notes.inner_text() and "## " not in notes.inner_text()
            shots.append(shoot(page, output, f"update-studio-{language}-{theme}", errors))
            context.close()
        for theme, language in itertools.product(THEMES, LANGUAGES):
            context, page, errors = open_page(browser, "studio", theme, language, "idle")
            navigate(page, "recorder")
            page.locator("#gd-setup").select_option("stereo")
            page.locator("#gd-steps .gd-step").nth(3).click()
            shots.append(shoot(page, output, f"recorder-guided-{language}-{theme}", errors))
            context.close()
        for language in LANGUAGES:
            context, page, errors = open_page(browser, "studio", "dark", language, "polarity")
            polarity_take(page)
            shots.append(shoot(page, output, f"recorder-polarity-studio-{language}-dark", errors))
            context.close()
        for language in LANGUAGES:
            context, page, errors = open_page(browser, "studio", "dark", language, "idle")
            test_signal_take(page)
            shots.append(shoot(page, output, f"processing-test-signal-studio-{language}-dark", errors))
            context.close()
        assert len(shots) == DESKTOP_SHOTS, f"expected {DESKTOP_SHOTS} desktop PNGs, got {len(shots)}"
        shots.extend(android_shots(browser, output))
        browser.close()
    assert len(shots) == EXPECTED_SHOTS, f"expected {EXPECTED_SHOTS}, got {len(shots)}"
    assert len(set(shots)) == EXPECTED_SHOTS
    assert all(path.is_file() and path.stat().st_size for path in shots)
    print(f"Gallery wrote {len(shots)} PNGs ({DESKTOP_SHOTS} desktop, {ANDROID_SHOTS} Android) to {output.as_posix()}")
    return shots


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "target/ui-gallery")
    args = parser.parse_args()
    render_gallery(args.out.resolve())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
