`bokehjs/src/lib/models/widgets/date_picker.ts:L82-83`: 🔴 bug: this fixes UTC+ but breaks UTC-, moving the off-by-one to users west of Greenwich.

`_unlocal_date` gets two kinds of input. After a click, `model.value` is a `toDateString()` string, which `new Date()` parses as **local** midnight, so subtracting the offset is correct. From Python, `value`/`min_date`/`max_date` arrive as **UTC** epoch ms (`convert_datetime_type`), which are already right in UTC, so subtracting the offset shifts them. I ran old and new versions of the function in node:

| input | TZ | before PR | this PR |
| --- | --- | --- | --- |
| epoch for `date(2019, 9, 20)` | America/Los_Angeles | Sep 20 | **Sep 19** |
| epoch for `date(2019, 9, 20)` | Europe/Paris | Sep 20 | Sep 20 |
| epoch for `datetime(2019, 9, 20, 23)` | Europe/Paris | Sep 20 | **Sep 21** |
| `"Mon Sep 16 2019"` (after click) | Europe/Paris | **Sep 15** | Sep 16 |

In the Americas, the initial date shows one day early, `max_date` itself can't be picked, and the day before `min_date` can. It is easy to miss by hand because the display is correct after the first click.

Fix: branch on the raw model value before wrapping it in `Date`. For a number, build the local date from `getUTCFullYear()/getUTCMonth()/getUTCDate()`. For a string, use `getFullYear()/getMonth()/getDate()`. No offset arithmetic is needed; this gave the right day for every row above.

`tests/integration/widgets/test_datepicker.py:L42-50`: 🟡 risk: no test catches #9129 or the UTC- regression. `test_basic` never checks the displayed date, and nothing sets a timezone; on a UTC machine the offset is 0, so old and new code behave the same. Assert `.foo input` value is `'Fri Sep 20 2019'` on load, and run the file with the browser under `TZ=America/Los_Angeles` and `TZ=Europe/Paris`.

`bokehjs/src/lib/models/widgets/date_picker.ts:L83`: 🔵 nit: `date.setTime()` mutates the caller's `Date`. Harmless today (callers pass fresh objects), but build a new `Date` instead. Goes away with the fix above.
