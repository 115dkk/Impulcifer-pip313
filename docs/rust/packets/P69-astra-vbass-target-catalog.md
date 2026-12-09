# P69 (ASTRA): the words of the virtual bass target in nine languages (ADR 0021)

Repository `/home/user/Impulcifer-pip313`, branch `claude/elegant-euler-ovxbck`. Work only in
`crates/impulcifer-service/locales/*.json` (the nine 3.x overlay catalogs). Two other workers edit this tree
at the same time (Rust crates and the screen), so touch nothing else, and do not commit, stash, reset or
check out anything.

Read first: `docs/adr/0021-virtual-bass-harman-target.md` (what the option does), the CLAUDE.md bullet
"3.x 문자열은 오버레이 카탈로그에 쓴다", and the existing virtual bass keys in `en.json`/`ko.json`
(`label_vbass_mode` … `tooltip_vbass_mode_legacy`, `cli_vbass_auto` … `cli_vbass_room_target`) and the room
mode keys (`label_room_mode`, `option_room_mode_*`, `tooltip_room_mode_*`) for register and terms.

## The option

Virtual bass gets a two-way choice shown as a segmented control (the same control as "Correction mode:" with
Room EQ / Virtual room tuning / Virtual room tuning 2). The label sits on the left of the row; on the
Android page (360 px wide) the label sits above two buttons that share one line. The tooltip under the
info button changes with the choice.

- **Standard** (default, today's behaviour): the synthesized bass is matched to the level of the response
  above the crossover. With room correction on and a room target, it follows the room target's bass shape.
  It is not called "flat" because of that.
- **Harman**: the bass below 300 Hz follows the Harman in-room loudspeaker target, which rises toward the
  low end: about +7 dB at 20–60 Hz relative to 300 Hz. This target is the in-room response that listeners
  preferred for loudspeakers in Harman's listening tests (Olive et al.). With room correction on, it
  replaces the room target's bass shape below 300 Hz, so if the room target already has this bass
  (the demo's does), the result barely changes. It cannot be combined with the Legacy (2.x) crossover; the
  screen hides the choice then.

## Keys to add (all nine files)

Insert the first five right after `tooltip_vbass_mode_legacy`, the last two right after
`cli_vbass_room_target`, in this order. The English and Korean below are drafts; settle them.

| key | where | English draft | Korean draft |
|---|---|---|---|
| `label_vbass_target` | row label | `Bass target:` | `저음 목표:` |
| `option_vbass_target_standard` | segment button | `Standard` | `일반` |
| `option_vbass_target_harman` | segment button | `Harman` | `하만` |
| `tooltip_vbass_target_standard` | tooltip | `Matches the synthesized bass to the level of the response above the crossover. With room correction, it follows the bass of the room target.` | `합성 저음을 크로스오버 위 응답과 같은 레벨로 맞춥니다. 룸 보정을 켜면 룸 목표 곡선의 저음 형태를 따릅니다.` |
| `tooltip_vbass_target_harman` | tooltip | `Raises the bass below 300 Hz along the Harman in-room target, by about 7 dB at 20–60 Hz. Listeners preferred loudspeakers with this in-room response in Harman's tests. With room correction, it replaces the bass of the room target.` | `300 Hz 아래 저음을 하만 인룸 목표 곡선을 따라 키웁니다. 20~60 Hz에서는 약 7 dB 높아집니다. 하만의 청취 실험에서 사람들이 선호한, 방 안에서 잰 스피커 응답입니다. 룸 보정을 켜면 룸 목표 곡선의 저음 대신 이 곡선을 적용합니다.` |
| `cli_vbass_harman` | job log | `Virtual bass: the bass below 300 Hz follows the Harman in-room target` | `가상 베이스: 300 Hz 아래 저음을 하만 인룸 목표 곡선에 맞췄습니다` |
| `cli_vbass_harman_room` | job log | `Below 300 Hz the Harman curve replaced the bass shape of the room target` | `300 Hz 아래에서는 룸 목표 곡선의 저음 형태 대신 하만 곡선을 적용했습니다` |

## What to do

1. **English (`en.json`)**: review the seven texts as a native writer of UI text would and change only what
   is wrong or awkward. They are the source for the other languages.
2. **Korean (`ko.json`)**: rewrite the drafts so they read as Korean written by a Korean, in the register of
   the existing catalog (합니다체 for sentences, noun phrases for labels and buttons, the job logs in the same
   past tense as `cli_vbass_match`). No translationese: no sentence that maps word for word onto the English,
   no "~하는 것", no needless "~에 대한", no passive where Korean uses the active, no em-dash, no emoji, and
   no decorated or emotional wording. Keep the catalog's terms: "룸 목표 곡선", "합성 저음", "크로스오버".
3. **The other seven** (`de`, `es`, `fr`, `ja`, `ru`, `zh_CN`, `zh_TW`): translate from the settled English
   in the register and terms each catalog already uses for the neighbouring virtual bass and room keys.
   "Harman" is a company name: write it the way that language's audio press writes the Harman target
   (e.g. Japanese ハーマン, Chinese 哈曼, or the Latin name where that is the norm). The two button labels
   must be one or two short words: two of them share one line of a 360 px phone next to nothing else, and
   the row label must fit in the same space as `label_room_mode`. Keep "Hz", "dB" and the numbers.
4. Keep the key set identical in all nine files, the files' existing order and formatting (two-space indent,
   one key per line, UTF-8, final newline), and touch no other key. None of the seven keys has a placeholder.

## Verification (run in the foreground, report the output)

Do **not** run cargo: the Rust worker is in the middle of editing crates that `impulcifer-service` builds
from, so a build now can fail for reasons that are not yours. Instead write a script outside the repository
(for example under `/tmp`) that loads the nine files with a JSON parser and reports: every file parses; all
nine have exactly the same key set as before plus these seven; the seven keys sit in the stated places in
each file; no value contains `{` or `}`; the byte length of `option_vbass_target_standard`,
`option_vbass_target_harman` and `label_vbass_target` per language. Run `git diff --stat` and confirm only
the nine catalogs changed. Do not end your turn before the script has run and you have written the report.

## Report

1. The settled English and Korean for the seven keys, and one line per other language with its two button
   labels and row label.
2. The script's output.
3. Anything you changed from the drafts and why, in a sentence each.
