/* 3.x wire contract. Keep method names and positional arguments in sync with
 * impulcifer-service and IpcMethod; declarations do not add runtime imports. */
type JsonValue = null | boolean | number | string | JsonValue[] | { [key: string]: JsonValue };
type Envelope<T> = { ok: true; data: T } | { ok: false; error: IpcError };
interface IpcError { code: string; message: string; details: Record<string, JsonValue>; retryable: boolean }
type SharePreference = "auto" | "exclusive" | "shared";
type ShareMode = "exclusive" | "shared_auto_convert";
interface RecordingShare { requested: SharePreference; output: ShareMode; input: ShareMode }
interface Language { code: string; name: string }
interface UiSettings {
  language: string; theme: string; skin: string; frontend: string;
  first_run: boolean; languages: Language[]; strings: Record<string, string>;
}
/* ADR 0007: a format whose BRIR is also written in its own channel order. Each channel reads one
   Impulcifer speaker code (slot); LFE channels read "LFE"/"LFE2", measured or synthesized (ADR 0016). */
interface ImmersiveLayoutInfo { id: string; name: string; file_name: string; channels: { label: string; slot: string }[] }
interface SweepDefaults {
  layouts: string[]; default_fs: number; default_duration: number; speaker_names: string[];
  /* Every speaker a full measurement with each layout sweeps, in device-channel order without LFE. */
  layout_speakers: Record<string, string[]>;
  /* Device channel slots of each layout with a fixed order, and of the layouts with an
     HDMI order the slots an HDMI or DisplayPort output on macOS takes (ADR 0012). */
  track_orders: Record<string, string[]>;
  hdmi_orders: Record<string, string[]>;
  immersive: ImmersiveLayoutInfo[];
  /* Head-turn measurement plans by setup ("mono", "stereo"), then by target layout. */
  guided: Record<string, GuidedSetupInfo>;
}
/* ITU angles in degrees, positive to the listener's left. outputs: where each output's
   speaker stands in the room; yaw: the turn for the step, positive left; a source plays
   speaker code `speaker` from output `output`, heard at `azimuth` after the turn. */
interface GuidedSource { speaker: string; azimuth: number; output: number }
interface GuidedTake { speakers: string[]; tracks: string; yaw: number; sources: GuidedSource[] }
interface GuidedSetupInfo { outputs: number[]; plans: Record<string, GuidedTake[]> }
interface Bootstrap {
  version: string; platform: string; install_kind: string; webview_backend: string;
  brir_defaults: BrirDefaults; sweep: SweepDefaults; ui: UiSettings; active_job: Job | null;
  capabilities: { recording: boolean; brir: boolean; output_recovery: boolean;
    recording_cancel: boolean; brir_cancel: boolean; output_recovery_cancel: boolean; share_modes: SharePreference[] };
}
/* device is the machine's name where the shell reports one (Android: "Samsung SM-S948N"). */
interface SystemInfo {
  version: string; install_kind: string; os: string; device?: string; cpu_count: number | null;
  runtime: { language: string; toolchain: string; audio_backend: string; shell?: string; webview?: string };
  paths: { data_dir: string; settings_path: string }; update_channel: "prerelease" | "stable";
}
/* hdmi: an HDMI or DisplayPort output on macOS (always false elsewhere). */
interface AudioDevice { index: number; name: string; host_api: string; max_input_channels: number; max_output_channels: number; hdmi?: boolean }
type ChannelOrder = "auto" | "standard" | "hdmi";
type MissingSpeakers = "silent" | "neighbor";
type LfeMode = "none" | "center" | "all";
type ItdMode = "off" | "symmetric" | "model";
/* Issue #338: what to do when the head crop removes low frequencies that arrive before the peak. */
type HeadMode = "warn" | "extend";
interface LowEndEar { db: number; hz: number }
interface LowEndSpeaker { speaker: string; left: LowEndEar; right: LowEndEar }
interface LowEndReport {
  mode: HeadMode; requested_head_ms: number; effective_head_ms: number; threshold_db: number;
  speakers: LowEndSpeaker[]; worst_db: number; exceeded: boolean;
  suggested_head_ms: number | null; residual_db: number;
}

/** ADR 0014: the interaural alignment report of a BRIR job (docs/rust/ALIGNMENT.md).
    Microseconds are integers, dB and degrees have one decimal; null when not measurable. */
interface AlignmentSpeaker {
  speaker: string;
  measured_us: number | null;
  model_us: number | null;
  target_us: number | null;
  after_us: number | null;
  applied_us: number | null;
  lf_ild_db: number | null;
  skipped: boolean;
}
interface AlignmentPair { left: string; right: string; sum_us: number | null; yaw_deg: number | null }
interface AlignmentReport {
  mode: ItdMode;
  head_radius_cm: number | null;
  head_radius_source: "given" | "estimated" | "default" | null;
  yaw_deg: number | null;
  common_offset_us: number | null;
  input_balance_db: number | null;
  hf_asymmetry_db: number | null;
  headphone_balance_db: number | null;
  predicted_balance_db: number | null;
  speakers: AlignmentSpeaker[];
  pairs: AlignmentPair[];
}
interface AudioDevices { host_apis: string[]; devices: AudioDevice[]; default_input_index: number; default_output_index: number }
interface SweepRequest { mode: string; speakers: string; tracks: string; fs?: number; duration?: number }
interface RecordingRequest {
  mode: "speakers" | "headphones"; record_dir: string; play_path?: string; sweep?: SweepRequest;
  input_device: string | null; output_device: string | null; host_api: string | null;
  share_mode?: SharePreference | null; force_channels?: boolean; channels?: number;
  /* Device channel order of a 5.1, 7.1, 7.1.x or 9.1.x sweep; auto uses HDMI for an HDMI output on macOS. */
  channel_order?: ChannelOrder;
  append?: boolean; debug_plots?: boolean; confirm_warnings?: boolean;
  /* The azimuth each speaker should be heard at (ITU degrees); enables the turn-angle checks. */
  expected_azimuths?: Record<string, number>;
  /* Earlier speaker takes in the same folder; direct carries their two direct-sound windows for polarity checks. */
  reference_measurements?: { speaker: string; itd_us: number | null; lf_db: number | null; azimuth: number | null; lf_ild_db?: number | null; direct?: DirectSound | null }[];
}
/* A finding of the post-recording checks; `key` is a catalog key, `values` its placeholders. */
interface RecordingCheck { key: string; speaker: string; severity: "error" | "warning"; values: Record<string, number | string> }
/* The two direct-sound windows at the take's sample rate, for speaker polarity checks. */
interface DirectSound { fs: number; left: number[]; right: number[] }
interface RecordingMeasurement {
  speaker: string; peak_db: number; snr_db: number; itd_us: number | null;
  lf_db?: number | null; azimuth?: number | null; lf_ild_db?: number | null;
  /* Present only when a speaker take qualifies for the polarity check. */
  direct?: DirectSound | null;
}
interface RecordingResult {
  /* record_dir is the folder as requested; record_path may be in a subfolder of it
     (n, nn…) when the folder already held an earlier recording. */
  record_path: string; record_dir?: string; summary: { sample_rate: number; channels: number; duration: number; peak_db: number; active_channels: number } | null;
  mode: "speakers" | "headphones"; sweep: string | null; sidecar_path: string | null;
  share: RecordingShare; warnings?: string[];
  checks?: RecordingCheck[]; measurements?: RecordingMeasurement[];
  /* The order the sweep was played in, when its layout has an HDMI order. */
  channel_order?: "standard" | "hdmi";
  /* The output had fewer channels than the playback; `missing` names the swept speakers that did not play. */
  output_channels?: { available: number; required: number; missing: string[] };
}
interface ProcessingRequest {
  dir_path?: string | null; test_signal?: string | null; fs?: number | null;
  room_target?: string | null; room_mic_calibration?: string | null; headphone_compensation_file?: string | null;
  /* Issue #339: two or more headphone recordings averaged into one compensation. */
  headphone_files?: string[];
  /* 3.x only (ADR 0010). Room measurements from a REW .mdat or Dirac Live .liveproject file instead of the
     folder's room-*.wav files; the map assigns its measurement ids to slots and ear positions
     ("FL.left=1,FL.right=2", "FL=1@1"); null or "auto" assigns them from the names. */
  room_measurement_file?: string | null; room_measurement_map?: string | null;
  /* 3.x only (ADR 0011). The same files instead of the folder's speaker recordings ("FL.left=1,FL.right=2",
     one ear per entry) and instead of headphones.wav ("left=1,right=2"). */
  brir_measurement_file?: string | null; brir_measurement_map?: string | null;
  /* ADR 0016: one stereo recording, comma-separated slots/LFE/LFE2/X in playback order,
     and optionally the logarithmic sweep WAV it was recorded with (omitted: the job's test signal). */
  brir_recording_file?: string | null; brir_recording_speakers?: string | null; brir_recording_sweep?: string | null;
  headphone_measurement_file?: string | null; headphone_measurement_map?: string | null;
  /* Custom EQ slots: omitted/null follows the folder, false is off, a path is read in place. */
  eq_file?: string | false | null; eq_left_file?: string | false | null; eq_right_file?: string | false | null;
  plot?: boolean; interactive_plots?: boolean; channel_balance?: string | number | null;
  decay?: number | Record<string, number> | null; target_level?: number | null;
  fr_combination_method?: string; specific_limit?: number; generic_limit?: number;
  bass_boost_gain?: number; bass_boost_fc?: number; bass_boost_q?: number; tilt?: number;
  do_room_correction?: boolean; do_headphone_compensation?: boolean; do_equalization?: boolean;
  remove_silent_channels?: boolean; head_ms?: number; jamesdsp?: boolean; hangloose?: boolean;
  microphone_deviation_correction?: boolean; mic_deviation_strength?: number; mic_deviation_debug_plots?: boolean;
  output_truehd_layouts?: boolean; vbass?: boolean; vbass_freq?: number; vbass_hp?: number; vbass_polarity?: string;
  /* 3.x only. specific_limit and generic_limit apply to the legacy range alone.
     A null room_volume (m³) means 50 m³ is assumed; a null schroeder_freq (Hz) is estimated. */
  room_range?: RoomRange; room_volume?: number | null; schroeder_freq?: number | null; room_max_boost?: number;
  /* 3.x only. "tuning" (ADR 0005) is a separate mode with its own settings and ignores room_range,
     room_max_boost and fr_combination_method; the room_tuning_* fields are read in tuning mode alone.
     room_tuning_phase_limit is how far up timing is corrected ("off", "schroeder", "full" or Hz,
     300–20000); room_volume and schroeder_freq apply to tuning only at "schroeder". room_tuning_delay
     is "auto" or ms (2–20) and is not read when the limit is "off". room_tuning_max_boost is in dB,
     room_tuning_curtain (Hz) is where the detailed correction stops. */
  room_mode?: RoomMode; room_tuning_phase_limit?: RoomPhaseLimit; room_tuning_delay?: "auto" | number;
  room_tuning_max_boost?: number; room_tuning_curtain?: number; room_tuning_level_match?: boolean;
  /* 3.x only. "tuning2" (ADR 0008) is SECS 2's channel correction with optional MIMO supports; it
     reads the room_tuning2_* fields and room_tuning_level_match, and ignores the other room_tuning_*
     fields and the Room EQ fields. room_tuning2_mode is "zero", "mixed", "linear", "long" or a
     latency in ms (30–200). room_tuning2_high is "auto" or Hz (100–20000); room_volume and
     schroeder_freq apply only when it is "auto". room_tuning2_fsiso (50–150 Hz),
     room_tuning2_mimo_low ("auto" or 15–150 Hz), room_tuning2_mimo_early (5–60 ms) and
     room_tuning2_mimo_ear_guard are read only with room_tuning2_mimo. */
  room_tuning2_mode?: Exclude<Tuning2Filter, "custom"> | number; room_tuning2_max_boost?: number;
  room_tuning2_low?: number; room_tuning2_high?: "auto" | number; room_tuning2_mimo?: boolean;
  room_tuning2_fsiso?: number; room_tuning2_mimo_low?: "auto" | number;
  room_tuning2_mimo_early?: number; room_tuning2_mimo_ear_guard?: boolean;
  /* 3.13.0 (ADR 0015). Dip limiting and low-end protection are optional; extra bands are a
     comma-separated string of up to four lo-hi pairs in Hz (20–20000), empty for none. */
  room_tuning2_dip_limit?: boolean; room_tuning2_low_protect?: boolean; room_tuning2_bands?: string;
  /* 3.14.0 (ADR 0015). Optional bass arrival alignment, mode-decay cuts and treble phase correction.
     Arrival alignment and treble phase correction require FIR; the screen sends false in "zero". */
  room_tuning2_lf_align?: boolean; room_tuning2_mode_decay?: boolean; room_tuning2_hf_phase?: boolean;
  /* 3.15.0 (ADR 0015). Basis and multiplier apply only to the automatic upper limit.
     The common input high-pass is "off" or 10–50 Hz and works with every tuning 2 filter. */
  room_tuning2_high_basis?: "strict" | "lenient"; room_tuning2_high_transition?: 1 | 2 | 4;
  room_tuning2_input_hp?: number | "off";
  /* 3.x only (ADR 0006). "auto" finds the crossover in the measurements and ignores vbass_freq;
     "manual" uses vbass_freq; "legacy" is the 2.x method. Without vbass_mode, a given vbass_freq
     means "manual". */
  vbass_mode?: VbassMode;
  /* 3.24.0 (ADR 0021). "standard" (default) is the virtual bass above; "harman" puts the Harman
     in-room loudspeaker bass shelf on the response below 300 Hz in place of the room target's bass.
     Not with vbass_mode "legacy". */
  vbass_target?: VbassTarget;
  /* 3.x only (ADR 0007). "auto" writes a format's channel-order file when all its speakers are
     measured, "none" writes none, and a comma-separated list of format ids ("22.2,30.2") also
     writes those formats with missing speakers silent. */
  layout_files?: string;
  /* ADR 0013: what output files carry for unmeasured speakers and for the LFE channel. */
  missing_speakers?: MissingSpeakers; lfe_mode?: LfeMode;
  /** ADR 0019: brir.sofa, and with the split also brir-no-headphone-eq.sofa and headphone-eq.wav. */
  sofa?: boolean; sofa_split_headphone_eq?: boolean;
  itd_mode?: ItdMode; head_radius?: number | null; head_mode?: HeadMode;
  confirm_warnings?: boolean;
}
type VbassMode = "auto" | "manual" | "legacy";
type VbassTarget = "standard" | "harman";
type RoomRange = "legacy" | "modes" | "schroeder" | "extreme";
type RoomMode = "eq" | "tuning" | "tuning2";
/* Tuning 2's filter choice in the form; "custom" is sent as its latency in ms. */
type Tuning2Filter = "zero" | "mixed" | "linear" | "long" | "custom";
type RoomPhaseLimit = "off" | "schroeder" | "full" | number;
/* bootstrap's defaults carry the CLI spec for the tuning delay and limit, e.g. "10" or "auto",
   and for tuning 2's filter, band end, support floor and high-pass, e.g. "mixed", "60", "auto" or "off". */
type BrirDefaults = Omit<ProcessingRequest, "room_tuning_delay" | "room_tuning_phase_limit" | "room_tuning2_mode"
  | "room_tuning2_high" | "room_tuning2_mimo_low" | "room_tuning2_input_hp"> &
  { room_tuning_delay?: string | number; room_tuning_phase_limit?: string | number | null;
    room_tuning2_mode?: string | number; room_tuning2_high?: string | number; room_tuning2_mimo_low?: string | number;
    room_tuning2_input_hp?: string | number };
type EqSlotName = "both" | "left" | "right";
type EqChoice = { mode: "folder" } | { mode: "off" } | { mode: "file"; path: string };
interface EqRequest extends Pick<ProcessingRequest, "eq_file" | "eq_left_file" | "eq_right_file"> { dir_path: string }
interface EqSlotInfo {
  slot: EqSlotName; source: "folder" | "file" | "off"; path: string | null; name: string | null;
  folder_default: string; ignored: string[]; format: "csv" | "eqapo" | null; channels: "both" | "split" | null;
  error: string | null; eqapo?: { preamp_db: [number, number]; applied: number; bypassed: number; skipped: number };
}
interface EqEarSource { slot: EqSlotName; channel: "left" | "right" | "both" }
interface EqInspection {
  slots: EqSlotInfo[]; blocked: boolean; ears: { left: EqEarSource | null; right: EqEarSource | null };
  curves: { frequency: number[]; left: number[] | null; right: number[] | null };
}
/* inspect_room_measurements (ADR 0010, 0011): what a REW or Dirac Live file holds and how its measurements
   are assigned for a purpose (room when omitted). REW measurements have no speaker or position; Dirac ids are
   "<speaker>@<position>". A headphone assignment is FL left (left earcup) and FR right (right earcup). */
type MeasurementPurpose = "room" | "brir" | "headphones";
interface RoomFileRequest { path: string; map?: string | null; purpose?: MeasurementPurpose | null }
interface RoomFileMeasurement {
  id: string; name: string; speaker: number | null; position: number | null; samples: number;
  skipped: "no_impulse_response" | null;
}
interface RoomFileSpeaker { index: number; name: string; subwoofer: boolean; slot: string | null }
interface RoomFileAssignment { slot: string; side: "left" | "right"; id: string }
interface RoomFileInspection {
  format: "rew" | "dirac"; path: string; title: string | null; sample_rate: number; microphone: string | null;
  mic_calibration: boolean; positions: number[]; speakers: RoomFileSpeaker[];
  measurements: RoomFileMeasurement[]; mapping: RoomFileAssignment[]; map: string; auto: boolean;
  purpose?: MeasurementPurpose;
}
/* inspect_brir_recording: sweep starts in one two-ear recording before the playback-order
   speaker list is assigned. Empty optional strings are treated as absent. */
interface BrirRecordingInspectionRequest {
  recording_file: string; recording_sweep?: string | null; test_signal?: string | null; dir_path?: string | null;
}
interface BrirRecordingInspection {
  found: number; starts_seconds: number[]; sweep_seconds: number; fs: number; reference: "file" | "test_signal";
}
/* The screen's choice per REW measurement id or Dirac speaker index (as a string): a slot code or "",
   and for REW the ear position; Dirac's two ear positions apply to every speaker. Headphones use only
   hpLeft and hpRight, the measurement ids of the two earcups ("" while none is chosen). */
interface RoomFileChoices {
  path: string; rows: Record<string, { slot: string; side: "both" | "left" | "right" }>;
  left: number; right: number; hpLeft: string; hpRight: string;
}
/* One purpose's file on the screen; input is the field's text the current inspection answered for
   ("" while none has). */
interface MeasurementFileState {
  data: RoomFileInspection | null; error: IpcError | null; choices: RoomFileChoices | null;
  input: string; revision: number; timer: number | undefined;
}
interface RecoveryRequest { dir_path: string; include_hangloose?: boolean; remove_silent_channels?: boolean; confirm_warnings?: boolean }
type RecoverySource = "hrir" | "hesuvi" | "hrir+hesuvi" | "hangloose" | "layout";
interface RecoveryMetadata {
  source_kind: RecoverySource; source_path: string; output_dir: string; sample_rate: number;
  sample_count: number; speakers: string[]; existing_files: string[];
}
interface RecoveryPlan extends RecoveryMetadata {
  planned_files: { path: string; kind: "hrir" | "hesuvi" | "hangloose" | "layout"; channels: number; speaker: string | null }[];
  hangloose_dir: string | null;
}
interface RecoveryResult extends RecoveryMetadata { created_files: string[] }
/* ADR 0020: one folder, for the Android page's own folder and file chooser. `kind` is what the
   chooser is for: "dir" lists the folders and every file (the files only tell folders apart), and
   the others list the folders and the files a field of that kind takes (the extensions of the
   desktop's file dialogs). Entries are sorted folders first, then by name; names starting with a
   dot are left out. `parent` is null at a storage root. `roots` are the volumes the shell reports
   (Android's shared storage, the device's own first); empty on the desktop, where a request without
   a path starts in the home folder. `truncated` says the folder holds more than the 2000 entries
   listed. */
type BrowseKind = "dir" | "audio" | "text" | "wav" | "measurement";
interface DirectoryRequest { path?: string | null; kind?: BrowseKind | null }
interface StorageRoot { path: string; label: string; removable: boolean }
interface DirectoryEntry { name: string; path: string; dir: boolean; size: number | null; modified_ms: number | null }
interface DirectoryListing {
  path: string; parent: string | null; roots: StorageRoot[]; entries: DirectoryEntry[]; truncated: boolean;
}
/* Whether the app may read and write the folders measurements are kept in. The desktop needs no
   grant ("not_required"); Android's all-files access is "granted" or "denied", and the person
   grants it on the system screen request_storage_access opens (`opened` is false where there is
   no such screen). The state can change while the app is in the background, so ask again when the
   page becomes visible. */
interface StorageAccess { state: "granted" | "denied" | "not_required" }
interface UpdateInfo {
  update_available: boolean; current_version: string; latest_version: string | null;
  download_url: string | null; release_notes: string | null; release_url: string | null;
}
interface UpdateRequest { download_url: string | null; latest_version: string | null }
interface UpdateResult { progress: number; status_key: string; status_default: string;
  title_key: string; title_default: string; message_key: string; message_default: string; requires_restart: boolean }
interface JobResults { recording: RecordingResult; brir: { output_path: string; alignment?: AlignmentReport | null; low_end?: LowEndReport | null; headphones?: HeadphoneAverageReport | null }; output_recovery: RecoveryResult; update: UpdateResult }
type JobKind = keyof JobResults;
type JobStatus = "running" | "cancel_requested" | "succeeded" | "failed" | "cancelled";
type JobOf<K extends JobKind> = { job_id: string; kind: K; status: JobStatus; cancellable: boolean; result: JobResults[K] | null; error: IpcError | null };
type Job = { [K in JobKind]: JobOf<K> }[JobKind];
interface ProgressPayload {
  progress?: number; message?: string; key?: string; phase?: string; elapsed?: number; duration?: number;
  speakers?: string[]; speaker?: string | null; segment_index?: number | null; segment_total?: number;
  segment_progress?: number | null;
}
type JobEvent = { seq: number; timestamp_ms: number } & (
  { type: "progress"; payload: ProgressPayload } |
  { type: "log"; payload: { level: string; message: string; key?: string; share?: RecordingShare; channels?: string;
    /* recording_output_channels_short */
    device?: string; available?: number; first?: number; last?: number; missing?: string } } |
  { type: "status"; payload: { status: JobStatus } }
);
interface JobPoll { job: Job; events: JobEvent[]; next_seq: number }
/* Asks detect_sweep whether a test signal file fits the recordings a job would
   read: the folder's speaker recordings unless `speakers` is false, and the
   headphone recording when `headphone_file` is a string (empty for the folder's
   own headphones.wav). */
interface TestSignalCheck { test_signal: string; speakers?: boolean; headphone_file?: string | null; headphone_files?: string[] | null }
/* Issue #339: the files a BRIR job averaged and how much each band varied between them. */
interface HeadphoneSpreadBand { lo_hz: number; hi_hz: number; left_db: number; right_db: number }
interface HeadphoneAverageReport { files: string[]; spread: HeadphoneSpreadBand[] }
/* `mismatches` lists the recordings that hold sweeps of another length, with
   that length; a test signal that is not a readable WAV gets no verdict. */
interface TestSignalReport { readable: boolean; fs?: number; duration_seconds?: number;
  mismatches: { file: string; duration_seconds: number }[] }
type SweepDetection = ({ found: false; sidecar: boolean } | { found: true; sidecar: boolean; confidence: string;
  fs: number; duration_seconds: number; n_segments: number; source_files: string[];
  speakers: string[]; is_default: boolean; generate_spec: string }) & { test_signal?: TestSignalReport };
interface IpcApi {
  bootstrap(): Promise<Envelope<Bootstrap>>;
  list_audio_devices(host_api?: string | null): Promise<Envelope<AudioDevices>>;
  start_recording(request: RecordingRequest): Promise<Envelope<{ job: JobOf<"recording"> }>>;
  start_brir(request: ProcessingRequest): Promise<Envelope<{ job: JobOf<"brir"> }>>;
  start_output_recovery(request: RecoveryRequest): Promise<Envelope<{ job: JobOf<"output_recovery"> }>>;
  plan_output_recovery(request: RecoveryRequest): Promise<Envelope<RecoveryPlan>>;
  inspect_eq(request: EqRequest): Promise<Envelope<EqInspection>>;
  inspect_room_measurements(request: RoomFileRequest): Promise<Envelope<RoomFileInspection>>;
  inspect_brir_recording(request: BrirRecordingInspectionRequest): Promise<Envelope<BrirRecordingInspection>>;
  poll_job(job_id: string, after_seq?: number): Promise<Envelope<JobPoll>>;
  cancel_job(job_id: string): Promise<Envelope<{ job: Job }>>;
  get_ui_settings(): Promise<Envelope<UiSettings>>;
  set_language(code: string): Promise<Envelope<UiSettings>>;
  set_theme(theme: string): Promise<Envelope<{ theme: string }>>;
  set_skin(skin: string): Promise<Envelope<{ skin: string }>>;
  set_frontend(frontend: string): Promise<Envelope<{ frontend: string }>>;
  get_system_info(): Promise<Envelope<SystemInfo>>;
  resolve_recording_paths(record_dir: string, play_path?: string | null, mode?: string, sweep?: SweepRequest | null, append?: boolean): Promise<Envelope<{ record_path: string }>>;
  detect_sweep(dir_path: string, check?: TestSignalCheck | null): Promise<Envelope<SweepDetection>>;
  generate_sweep_set(dir_path: string): Promise<Envelope<{ files: string[]; play_path: string | null }>>;
  open_path(path?: string | null): Promise<Envelope<{ path: string }>>;
  check_for_updates(): Promise<Envelope<UpdateInfo>>;
  start_update(request: UpdateRequest): Promise<Envelope<{ job: JobOf<"update"> }>>;
  apply_pending_update(): Promise<Envelope<{ restarting: boolean }>>;
  select_file(kind?: string | null): Promise<Envelope<{ path: string | null }>>;
  select_directory(): Promise<Envelope<{ path: string | null }>>;
  list_directory(request?: DirectoryRequest | null): Promise<Envelope<DirectoryListing>>;
  get_storage_access(): Promise<Envelope<StorageAccess>>;
  request_storage_access(): Promise<Envelope<{ opened: boolean }>>;
  open_url(name: string): Promise<Envelope<{ url: string }>>;
}
type IpcMethod = keyof IpcApi;
type IpcResponse<M extends IpcMethod> = Awaited<ReturnType<IpcApi[M]>>;
interface AppState {
  booted: boolean; version: string; platform: string; strings: Record<string, string>; brirDefaults: BrirDefaults;
  sweepDefaults?: Partial<SweepDefaults>; language: string; skin: string;
  jobId: string | null; jobKind: JobKind | null; lastJob: Job | null; lastRecoveryJob: JobOf<"output_recovery"> | null;
  startPending: boolean; nextSeq: number; pollTimer: number | undefined;
  /* Head-turn measurement: the step shown, each step's outcome by "setup|target|index",
     the step being recorded, and the countdown before it starts. */
  guided: { index: number; results: Record<string, { status: string; checks: RecordingCheck[] }>;
    pending: string | null; timer: number | undefined; remaining: number };
  /* Each recording folder's latest measurement per speaker in this session. */
  takeMeasurements: Record<string, RecordingMeasurement[]>;
  lastOutputDir: string | null; lastRecoveryOutputDir: string | null; systemThemeQuery: MediaQueryList | null;
  stageIndex: number; stageAbort: string | null; modalDismissed: boolean; recPhase: string | null;
  recDoneSpeakers: Set<string>; shareModes: SharePreference[]; systemInfo: SystemInfo | null;
  audioDevices: AudioDevice[]; defaultOutputIndex: number;
  recoveryPlan: RecoveryPlan | null; recoveryPlanError: IpcError | null;
  recoveryState: "empty" | "planning" | "ready" | "nothing" | "error";
  recoveryTimer: number | undefined; recoveryRevision: number; recoveryCreated: Set<string>;
  recoveryRunRevision: number; recoveryRequestKey: string;
  eqChoices: Record<EqSlotName, EqChoice>; eqInspection: EqInspection | null; eqError: IpcError | null;
  eqRevision: number; eqTimer: number | undefined;
  testSignalRevision: number; testSignalTimer: number | undefined;
  recordingInspection: { result: BrirRecordingInspection | null; error: Envelope<unknown> | null; key: string; revision: number;
    timer: number | undefined };
  mfiles: Record<MeasurementPurpose, MeasurementFileState>;
}
interface Window {
  pywebview?: { api: IpcApi };
  /* Set by the desktop shell when the last native start showed no window (ADR 0023). */
  __impulciferNativeFailed?: boolean;
  /* app.onBackButtonPress exists on Android: while a handler is registered the system's own
     back action (leave the app) does not run; unregister gives it back. */
  __TAURI__?: {
    core: { invoke<T = unknown>(command: string, payload?: Record<string, unknown>, options?: unknown): Promise<T> };
    app?: { onBackButtonPress?(handler: (payload: { canGoBack: boolean }) => void): Promise<{ unregister(): Promise<void> }> };
  };
  __impulciferSmoke?: SmokeObserver;
  __impulciferSmokeParams?: SmokeParams;
}
interface SmokeParams { demo: string; recovery: string; recording: string; hardware: boolean; en: Record<string, string>; labels: Record<string, string> }
type SmokeIpcResponse = { [M in IpcMethod]: { kind: "ipc-response"; method: M; response: IpcResponse<M>; time: number; step: string } }[IpcMethod];
type SmokeEvent = SmokeIpcResponse | { kind: "ipc-request" | "console" | "pageerror" | "resource-error"; time: number; step: string;
  method?: string; args?: unknown; level?: string; text?: string; failed?: boolean; stack?: string; filename?: string; line?: number };
interface SmokeObserver { events: SmokeEvent[]; startedAt: number; currentStep?: string }
interface SmokeStep { step: string; status: string; details?: Record<string, unknown>; error?: string; stack?: string;
  duration_seconds?: number; ui_log?: string; evidence_error?: string }
