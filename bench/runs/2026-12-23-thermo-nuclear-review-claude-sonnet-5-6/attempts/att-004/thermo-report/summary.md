# Thermo nuclear review: `ccb4bcb4c..36549bca3` (DatePicker time zone fix)

There is one actionable finding. The change fixes dates picked in the browser for UTC+ users, but it breaks dates supplied from Python for users west of UTC.

## [P1] The offset shift also applies to numeric dates from Python, so the picker shows the wrong day

**File:** `bokehjs/src/lib/models/widgets/date_picker.ts`, lines 78-88 (the new shift is on lines 82-83). It is used for `value`, `min_date` and `max_date` on lines 68-71.

`_unlocal_date` receives two different kinds of input, and the new code treats them the same way:

- **After a pick in the browser**, `_on_select` stores `date.toDateString()`, for example `"Fri Sep 20 2019"`. `new Date(...)` reads this as *local* midnight. Shifting by the offset is correct here, and this is the case the PR fixes.
- **From Python** (initial `value`, `min_date`, `max_date`, and any later server-side update), the value is a number. `convert_datetime_type` in `bokeh/util/serialization.py` encodes a `date` as milliseconds at *UTC* midnight. The old code read the UTC calendar date from this and got the right day. The new code first moves the instant by the browser's offset.

As a result, anyone in a negative UTC offset (for example, all of the continental Americas) now sees every Python-supplied date one day early. I ran the merge-base and head function bodies under Node with different `TZ` values:

| `TZ` | Input | Merge-base | Head |
| --- | --- | --- | --- |
| `America/Los_Angeles`, `America/New_York`, `America/Sao_Paulo` | `date(2019,9,20)` | Sep 20 | **Sep 19** |
| `America/Chicago` | `min_date=date(2019,9,1)` | Sep 1 | **Aug 31** |
| `America/Chicago` | `max_date=date(2019,9,30)` | Sep 30 | **Sep 29** |

What breaks:

- `DatePicker(value=date(2019, 9, 20))` opens showing Sep 19, while the model and Python still hold Sep 20.
- The selectable range moves back a day. Users can pick the day before `min_date`, which sends an out-of-range value to callbacks, and they cannot pick `max_date` itself (often "today").

The same shift causes a second error east of UTC when a `datetime` with a time of day is passed. The `Date` property lets these through, because `datetime` is a subclass of `date`. `datetime(2019,9,20,23,0)` showed Sep 20 at the merge-base and shows Sep 21 at head under `Europe/Paris` and `Pacific/Auckland`. The new tests themselves pass `max_date=datetime.utcnow()`, so in UTC+ zones late in the UTC day, tomorrow becomes selectable.

**Direction for a fix:** handle the two input types separately. For numeric timestamps, take the calendar date from the UTC fields, as the old code did. For `toDateString()` strings, take it from the local fields.

**Why the new tests would not catch this:** `tests/integration/widgets/test_datepicker.py` never checks what the input shows before a date is picked, or where the `min_date`/`max_date` limits fall. It only checks the value after a click, which goes through the string path. It also does not set a time zone, and in UTC the old and new functions give the same result.

## What was and was not run

I ran only scratch JavaScript copies of the two `_unlocal_date` bodies under Node. I did not run the project build, the Selenium tests or a browser, and I did not run Pikaday or the Python serializer. The Python-to-number step comes from reading the source.
