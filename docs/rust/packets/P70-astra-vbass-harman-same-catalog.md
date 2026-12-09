# P70 (ASTRA): one more job log line for the Harman bass target (ADR 0021)

Repository `/home/user/Impulcifer-pip313`, branch `claude/elegant-euler-ovxbck`. Work only in
`crates/impulcifer-service/locales/*.json` (the nine 3.x overlay catalogs). Another worker edits Rust crates
in this tree at the same time, so touch nothing else, and do not commit, stash, reset or check out anything.

This follows P69 (`docs/rust/packets/P69-astra-vbass-target-catalog.md`), which added the virtual bass target
keys. Read P69 for the option, the register and the per-language rules; they all apply here. Read the keys
P69 added in each catalog (`label_vbass_target` … `tooltip_vbass_target_harman`, `cli_vbass_harman`,
`cli_vbass_harman_room`) so the new line uses the same words for "Harman curve", "room target" and the
"Standard" option in each language.

## The new line

When the user picks Harman with room correction on, and the room target's bass below 300 Hz already follows
the Harman curve (within 0.5 dB), Harman changes almost nothing. The job log then says so, instead of
`cli_vbass_harman_room`, so the user is not left wondering why the bass sounds the same. "Standard" in the
sentence is the name of the other option (`option_vbass_target_standard`); write it exactly as that key
reads in each language.

| key | English draft | Korean draft |
|---|---|---|
| `cli_vbass_harman_same` | `The room target already follows the Harman curve below 300 Hz, so the bass is nearly the same as with Standard` | `룸 목표 곡선이 300 Hz 아래에서 이미 하만 곡선을 따르므로 저음은 일반을 골랐을 때와 거의 같습니다` |

Insert it right after `cli_vbass_harman_room` in all nine files. It has no placeholder.

Settle the English as a native writer of UI text would. Write the Korean the way a Korean writes it, in the
catalog's 합니다체 like its neighbours, with no translationese, em-dash, emoji or decorated wording. Translate
the other seven from the settled English. Keep "Hz" and the number.

Keep the key set identical in all nine files, the files' existing order and formatting (two-space indent,
one key per line, UTF-8, final newline), and touch no other key.

## Verification (run in the foreground, report the output)

Do **not** run cargo. Write a script outside the repository (for example under `/tmp`) that loads the nine
files with a JSON parser and reports: every file parses; all nine have exactly the same key set as before
plus this one; it sits right after `cli_vbass_harman_room` in each file; no value contains `{` or `}`; and
in each language the new line contains the exact text of that language's `option_vbass_target_standard`.
Run `git diff --stat -- crates/impulcifer-service/locales` and confirm only the nine catalogs changed in your
work. Do not end your turn before the script has run and you have written the report.

## Report

1. The settled English and Korean, and the line in each other language.
2. The script's output.
3. Anything you changed from the drafts and why, in a sentence each.
