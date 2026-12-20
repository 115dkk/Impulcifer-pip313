// @ts-check
/* Issue #339: the headphone recordings of the compensation. The list starts
   with one row (#bf-headphone-file, empty means the folder's headphones.wav);
   more rows can be added from any folder and removed down to one. One named
   file is sent as headphone_compensation_file, as before; two or more as
   headphone_files, which the service averages. The rows note a duplicate and,
   after the test signal check, a recording whose sweep does not fit. */

/** @returns {HTMLElement[]} */
function headphoneFileItems() {
  return /** @type {HTMLElement[]} */ ([...$("bf-hp-file-list").querySelectorAll(".hp-file-item")]);
}

/** @param {HTMLElement} item */
function headphoneFileInput(item) {
  return /** @type {HTMLInputElement} */ (item.querySelector("input"));
}

/* The paths each row stands for, in row order. An empty first row is the
   folder's headphones.wav, as its placeholder says, once another row names a
   file (alone it sends nothing and the service picks the default itself);
   other empty rows stand for nothing. */
/** @returns {string[]} */
function headphoneRowValues() {
  const values = headphoneFileItems().map((item) => headphoneFileInput(item).value.trim());
  if (!values[0] && values.slice(1).some(Boolean)) values[0] = "headphones.wav";
  return values;
}

/* The named paths in row order, empty rows left out. */
/** @returns {string[]} */
function headphoneFileValues() {
  return headphoneRowValues().filter(Boolean);
}

/* The request's headphone recording keys while the folder source is chosen. */
/** @param {ProcessingRequest} args */
function addHeadphoneFileArgs(args) {
  const files = headphoneFileValues();
  if (files.length === 1) args.headphone_compensation_file = files[0];
  else if (files.length > 1) args.headphone_files = files;
}

/* The same path, however its separators are written. Windows paths compare
   without case; a relative and an absolute spelling of one file are left to
   the service, which counts them once too. */
/** @param {string} path */
function headphonePathKey(path) {
  const slashed = path.trim().replace(/\\/g, "/");
  return /^[a-z]:\//i.test(slashed) || slashed.startsWith("//") ? slashed.toLowerCase() : slashed;
}

/* Test signal mismatches from the last check, by file name (the service
   reports names without the folder). */
/** @type {Map<string, number>} */
let headphoneSweepMismatches = new Map();
let headphoneSignalSeconds = 0;

/** @param {{ file: string, duration_seconds: number }[]} mismatches @param {number} signal */
function setHeadphoneSweepMismatches(mismatches, signal) {
  headphoneSweepMismatches = new Map(mismatches.map((m) => [m.file, m.duration_seconds]));
  headphoneSignalSeconds = signal;
  renderHeadphoneFiles();
}

/** @param {string} path */
function headphoneFileName(path) {
  const parts = path.replace(/\\/g, "/").split("/");
  return parts[parts.length - 1];
}

/* Row labels, remove buttons, notes and the status line. */
function renderHeadphoneFiles() {
  const items = headphoneFileItems();
  /** @type {Map<string, number>} */
  const seen = new Map();
  let blocked = false;
  const values = headphoneRowValues();
  items.forEach((item, index) => {
    const input = headphoneFileInput(item);
    input.setAttribute("aria-label", fmt(t("aria_headphone_file_n"), { n: String(index + 1) }));
    const remove = /** @type {HTMLButtonElement} */ (item.querySelector("[data-hp-remove]"));
    remove.disabled = items.length === 1;
    remove.setAttribute("aria-label", t("aria_headphone_file_remove"));
    const note = /** @type {HTMLElement} */ (item.querySelector("[data-hp-msg]"));
    const value = values[index];
    const key = value ? headphonePathKey(value) : "";
    const first = key ? seen.get(key) : undefined;
    const mismatch = value ? headphoneSweepMismatches.get(headphoneFileName(value)) : undefined;
    let state = "";
    if (mismatch !== undefined) {
      state = "error";
      blocked = true;
      note.textContent = fmt(t("message_headphone_file_mismatch"), {
        file: headphoneFileName(value),
        duration: mismatch.toFixed(2),
        signal: headphoneSignalSeconds.toFixed(2),
      });
    } else if (first !== undefined) {
      state = "warn";
      note.textContent = fmt(t("message_headphone_file_duplicate"), { row: String(first + 1) });
    }
    if (key && first === undefined) seen.set(key, index);
    note.hidden = !state;
    item.dataset.state = state;
    if (state) input.setAttribute("aria-invalid", "true");
    else input.removeAttribute("aria-invalid");
    input.setAttribute("aria-describedby", state ? note.id : "");
  });
  // A row the job would fail on takes away the promise of an average.
  const average = seen.size > 1 && !blocked;
  const status = $("bf-hp-files-status");
  status.classList.toggle("hp-files-average", average);
  status.textContent = average ? fmt(t("status_headphone_files_average"), { count: String(seen.size) }) : t("hint_headphone_files");
}

/* A browse button picks a WAV file into its own row. */
/** @param {HTMLElement} item */
function wireHeadphoneFileItem(item) {
  const input = headphoneFileInput(item);
  input.addEventListener("input", () => {
    renderHeadphoneFiles();
    scheduleTestSignalCheck();
  });
  const remove = /** @type {HTMLButtonElement} */ (item.querySelector("[data-hp-remove]"));
  remove.addEventListener("click", () => {
    if (headphoneFileItems().length === 1) return;
    const items = headphoneFileItems();
    const next = items[items.indexOf(item) + 1] ?? items[items.indexOf(item) - 1];
    item.remove();
    renumberHeadphoneFileIds();
    renderHeadphoneFiles();
    scheduleTestSignalCheck();
    headphoneFileInput(next).focus();
  });
}

/* The first row keeps the id other parts and the tests use; the rest follow it. */
function renumberHeadphoneFileIds() {
  headphoneFileItems().forEach((item, index) => {
    const input = headphoneFileInput(item);
    input.id = index === 0 ? "bf-headphone-file" : `bf-headphone-file-${index + 1}`;
    const browse = /** @type {HTMLElement | null} */ (item.querySelector("[data-browse]"));
    if (browse) browse.dataset.target = input.id;
    const note = /** @type {HTMLElement} */ (item.querySelector("[data-hp-msg]"));
    note.id = `${input.id}-msg`;
  });
}

/* A new empty row, made from the first so it matches this page's controls. */
function addHeadphoneFileRow() {
  const list = $("bf-hp-file-list");
  const template = headphoneFileItems()[0];
  const item = /** @type {HTMLElement} */ (template.cloneNode(true));
  const input = headphoneFileInput(item);
  input.value = "";
  input.placeholder = "";
  list.append(item);
  renumberHeadphoneFileIds();
  const browse = /** @type {HTMLElement | null} */ (item.querySelector("[data-browse]"));
  browse?.addEventListener("click", async () => {
    const path = await pickPath("wav", input.value);
    if (path) {
      input.value = path;
      input.dispatchEvent(new Event("input"));
    }
  });
  wireHeadphoneFileItem(item);
  renderHeadphoneFiles();
  input.focus();
}

function wireHeadphoneFiles() {
  renumberHeadphoneFileIds();
  wireHeadphoneFileItem(headphoneFileItems()[0]);
  el("bf-hp-file-add", HTMLButtonElement).addEventListener("click", addHeadphoneFileRow);
}

/* The result block of a finished BRIR job that averaged two or more recordings. */
/** @param {HeadphoneAverageReport | null} report */
function renderHeadphoneAverage(report) {
  const block = document.getElementById("brir-hp-average");
  if (!block) return;
  if (!report || !Array.isArray(report.files) || report.files.length < 2) {
    block.hidden = true;
    return;
  }
  $("brir-hp-average-title").textContent = fmt(t("label_headphone_average_title"), { count: String(report.files.length) });
  const files = $("brir-hp-average-files");
  files.replaceChildren(...report.files.map((file) => {
    const li = document.createElement("li");
    li.textContent = file;
    return li;
  }));
  const rows = $("brir-hp-average-rows");
  rows.replaceChildren();
  /** @param {number} hz */
  const freq = (hz) => (hz >= 1000 ? `${Number((hz / 1000).toFixed(1))} kHz` : `${Math.round(hz)} Hz`);
  for (const band of report.spread) {
    const tr = document.createElement("tr");
    const name = document.createElement("th");
    name.scope = "row";
    name.textContent = `${freq(band.lo_hz)}–${freq(band.hi_hz)}`;
    tr.append(name);
    for (const value of [band.left_db, band.right_db]) {
      const td = document.createElement("td");
      td.className = "num mono";
      td.textContent = value.toFixed(1);
      if (value >= 6) {
        td.classList.add("hp-spread-wide");
        td.append(" ⚠");
      }
      tr.append(td);
    }
    rows.append(tr);
  }
  block.hidden = false;
}
