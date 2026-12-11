# Thermo Nuclear Review — `bokeh/bokeh#9232`

Audit of committed changes in `ccb4bcb4c2b841d89b0e88303a97bf4604a5795f..36549bca3a63d581f7b68d08054a7813c1e6a499` (`bokehjs/src/lib/models/widgets/date_picker.ts` and `tests/integration/widgets/test_datepicker.py`).

## Findings

### 1. `_unlocal_date` breaks Python-supplied `value`, `min_date`, and `max_date` in all UTC- timezones and shifts non-midnight `datetime` values in both UTC+ and UTC- timezones

- **Priority:** High
- **Location:** `bokehjs/src/lib/models/widgets/date_picker.ts`, lines 78–88 (changed lines 82–83)
- **Evidence:**
  1. Python's `Date` property (`bokeh/core/property/datetime.py:51-76`) used by `DatePicker.value`, `DatePicker.min_date`, and `DatePicker.max_date` (`bokeh/models/widgets/inputs.py:248-263`) stores `datetime.date` or `datetime.datetime` objects (converting strings via `dateutil.parser.parse(value).date()` and timestamps via `datetime.date.fromtimestamp(...)`, while leaving `datetime.datetime` instances intact with their time-of-day component because `datetime` subclasses `date`).
  2. `BokehJSONEncoder.transform_python_types` (`bokeh/core/json_encoder.py:185-186`) serializes these values via `convert_datetime_type` (`bokeh/util/serialization.py:178-184`) as UTC epoch milliseconds: `datetime.date(2019, 9, 20)` and `datetime.datetime(2019, 9, 20)` serialize to `1568937600000.0` (`2019-09-20T00:00:00.000Z`), and `datetime.datetime(2019, 9, 20, 23, 0)` serializes to `1569020400000.0` (`2019-09-20T23:00:00.000Z`). Similarly, in BokehJS directly, ISO-8601 date-only strings like `"2019-09-20"` are parsed by `new Date("2019-09-20")` as UTC midnight (`2019-09-20T00:00:00.000Z`).
  3. By contrast, `DatePickerView._on_select` (`date_picker.ts:90-97`) overwrites `this.model.value` with `date.toDateString()` (e.g. `"Mon Sep 16 2019"`), and `DatePicker.init_DatePicker` (`date_picker.ts:124`) uses `new Date().toDateString()` as the JS default. JavaScript parses `toDateString()` values as **local** midnight (`2019-09-16 00:00:00` local time).
  4. `DatePickerView.render()` (`date_picker.ts:66-73`) wraps all three properties in `new Date(...)` before passing them to `_unlocal_date(date)`:
     - Pre-PR `_unlocal_date` (originally introduced in commit `475828e2` / #9062 specifically to fix UTC- off-by-one display of UTC timestamps from Python) extracted the UTC calendar date via `date.toISOString().substr(0, 10)` and constructed local midnight `new Date(y, m - 1, d)`. That worked in all timezones for UTC timestamps from Python, but broke in UTC+ timezones after clicking a date because `_on_select` replaced `this.model.value` with a local-time `toDateString()`, whose UTC representation falls on the previous day in UTC+.
     - This PR adds:
       ```ts
       const timeOffsetInMS = date.getTimezoneOffset() * 60000
       date.setTime(date.getTime() - timeOffsetInMS)
       ```
       Because `Date.prototype.getTimezoneOffset()` returns `(UTC - local)` in minutes (positive for UTC- timezones, negative for UTC+ timezones), subtracting `timeOffsetInMS` shifts the timestamp by `+localOffsetFromUTC` before `toISOString().substr(0, 10)`. That makes `_unlocal_date` extract the **local** calendar date of `date` instead of its UTC calendar date — completely undoing the UTC-to-local conversion that `_unlocal_date` exists to perform.
  5. Verified directly with Node.js across multiple IANA timezones (`America/Los_Angeles`, `America/New_York`, `America/Sao_Paulo`, `Pacific/Honolulu`, `UTC`, `Europe/London`, `Europe/Paris`, `Asia/Kolkata`, `Asia/Tokyo`, `Pacific/Auckland`):
     - For `1568937600000` (`date(2019, 9, 20)`), `1567296000000` (`date(2019, 9, 1)`), `1569801600000` (`date(2019, 9, 30)`), and `"2019-09-20"`, the new `_unlocal_date` returns `Thu Sep 19 2019`, `Sat Aug 31 2019`, `Sun Sep 29 2019`, and `Thu Sep 19 2019` in every UTC- timezone — **wrong on 365/365 days of 2019** (0/365 wrong before this PR).
     - For `Date.UTC(2019, 8, 20, h, 0, 0)` across all 24 hours (`h = 0..23`), the new `_unlocal_date` returns the wrong calendar day on `7/24` hours in `America/Los_Angeles` (UTC-7, shifting to Sep 19), `4/24` hours in `America/New_York` (UTC-4, shifting to Sep 19), `1/24` hours in `Europe/London` (BST UTC+1, shifting to Sep 21), `2/24` hours in `Europe/Paris` (CEST UTC+2, shifting to Sep 21), and `9/24` hours in `Asia/Tokyo` (JST UTC+9, shifting to Sep 21), compared to `0/24` wrong in all timezones before this PR.
- **Failure / Break:**
  - **Every user in a UTC- timezone (e.g. the Americas) gets off-by-one (-1 day) dates for all Python-supplied `DatePicker` values and bounds**:
    - Initial displayed `value` (e.g. `DatePicker(value=date(2019, 9, 20))` or `datetime(2019, 9, 20)`) renders as one day early (`Thu Sep 19 2019`), and any server-side Python update (`dp.value = date(...)`) also renders one day early. Existing examples such as `examples/models/file/widgets.py:66` (`date(2017, 8, 1)`) and `examples/integration/widgets/layout_multiple_widgets.py:52-54` (`date(2018, 9, 1..3)`) wrap across the month boundary to `Jul 31 2017` and `Aug 31 2018`, opening Pikaday on the wrong month (and on Jan 1, the wrong year).
    - `min_date` shifts one day early (`Aug 31 2019` instead of `Sep 1 2019`), allowing users to select dates before the configured `min_date`.
    - `max_date` shifts one day early (`Sep 29 2019` instead of `Sep 30 2019`), disabling `max_date` itself so users cannot select it. Unlike `value`, `min_date` and `max_date` remain numeric UTC timestamps even after user clicks, so the bounds stay broken on every re-render.
    - Direct BokehJS initialization with UTC epoch timestamps or ISO `"YYYY-MM-DD"` strings is likewise shifted back by 1 day in all UTC- timezones.
  - **Non-midnight Python `datetime.datetime` values** (such as `datetime.utcnow()` or `datetime.now()`) shift to the next day (+1 day) in UTC+ timezones and to the previous day (-1 day) in UTC- timezones depending on the hour of day.
  - **Root cause:** `DatePickerView` mixes UTC-encoded values (numeric timestamps from Python / ISO `"YYYY-MM-DD"` strings) and local-encoded values (`date.toDateString()` written by `_on_select` and the JS default) in the same properties and passes `new Date(...)` to `_unlocal_date`, which cannot tell which representation a `Date` object came from. Resolving the bug requires distinguishing the two representations before constructing `Date` (or storing a single canonical format in `_on_select` and the model default) rather than shifting every `Date` by `-getTimezoneOffset()`.

### 2. New `DatePicker` integration tests omit assertions on initial rendered date, `min_date`/`max_date` bounds, and server-to-client updates, masking the UTC- regression

- **Priority:** Medium
- **Location:** `tests/integration/widgets/test_datepicker.py`, lines 42–98
- **Evidence:**
  1. All three tests instantiate `DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])` (lines 43, 53, 78).
  2. `test_basic` (lines 42–50) only asserts `el.text == "Select date"` on `.foo label` and never checks the initial value rendered in `.foo input` (which should be `'Fri Sep 20 2019'`, but renders as `'Thu Sep 19 2019'` in any UTC- timezone due to Finding 1).
  3. `test_js_on_change_executes` (lines 52–70) clicks `.foo input` and selects day `16` before asserting `.bk-input`'s value. Because clicking invokes `_on_select`, `this.model.value` is overwritten with the local `toDateString()` string `'Mon Sep 16 2019'`, which passes `_unlocal_date` even in UTC-. The initial rendered value prior to clicking is never asserted.
  4. `test_server_on_change_round_trip` (lines 72–98) checks `results['data']['val'][0]` (`old`, which comes directly from Python's unmodified `dp.value` without round-tripping from JS) and `results['data']['val'][1]` (`new`, from clicking day `16`). It never checks the initial displayed value in `.foo input` or a programmatic Python-to-JS update (`dp.value = ...`).
  5. All three tests pass a moving `max_date=datetime.utcnow()` (always outside September 2019 and non-deterministic by time of day) instead of a fixed date in the visible month, and none of the tests verify that `min_date` (e.g. `Sep 1` selectable, `Aug 31` disabled) or `max_date` (e.g. `max_date` itself selectable, next day disabled) are respected by Pikaday.
- **Failure / Break:**
  - The entire new integration test suite passes even when run in a UTC- timezone (such as PST) where `DatePicker` displays the wrong initial date (`Thu Sep 19 2019` instead of `Fri Sep 20 2019`) and shifts `min_date` (`Aug 31 2019`) and fixed `max_date` bounds off by 1 day. Without asserting initial rendered `.foo input` values, fixed `min_date`/`max_date` boundary enforcement, and server-to-client updates (ideally across both UTC- and UTC+ timezones), the test suite fails to guard against the exact timezone regression introduced by this PR.
