# Thermo Nuclear Review — `bokeh/bokeh#9232`

Audit of commit range `ccb4bcb4c2b841d89b0e88303a97bf4604a5795f..36549bca3a63d581f7b68d08054a7813c1e6a499` (`main...review-head`), covering `bokehjs/src/lib/models/widgets/date_picker.ts` and `tests/integration/widgets/test_datepicker.py`.

## Findings

### 1. `_unlocal_date` shifts Python-serialized `value`, `min_date`, `max_date`, and ISO date strings by one day in all UTC- timezones (and late-day `datetime` values forward by one day in UTC+ timezones)

**Priority:** High
**File:** `bokehjs/src/lib/models/widgets/date_picker.ts` (lines 78–88)

**Evidence traced:**
1. On the Python side, `DatePicker` defines `value`, `min_date`, and `max_date` using the `Date` property (`bokeh/models/widgets/inputs.py:253-263`). `Date.transform` (`bokeh/core/property/datetime.py:58-69`) converts numeric timestamps and strings into `datetime.date` objects while passing `datetime.date` and `datetime.datetime` instances through (`datetime.datetime` is a subclass of `datetime.date`, so `Date.validate` accepts both without stripping the time component).
2. `BokehJSONEncoder.transform_python_types` (`bokeh/core/json_encoder.py:185-186`) serializes all `datetime.date` and `datetime.datetime` values via `convert_datetime_type` (`bokeh/util/serialization.py:178-184`) into **UTC epoch milliseconds**:
   - `datetime.date(2019, 9, 20)` and `datetime.datetime(2019, 9, 20)` serialize to `1568937600000` (`2019-09-20T00:00:00.000Z`).
   - `datetime.date(2019, 9, 1)` serializes to `1567296000000` (`2019-09-01T00:00:00.000Z`).
   - `datetime.date(2019, 9, 30)` serializes to `1569801600000` (`2019-09-30T00:00:00.000Z`).
   - `datetime.datetime(2019, 9, 20, 23, 30, 0)` serializes to `1569022200000` (`2019-09-20T23:30:00.000Z`).
3. On the BokehJS side, `DatePicker` declares `value`, `min_date`, and `max_date` as `p.Any` (`bokehjs/src/lib/models/widgets/date_picker.ts:124-126`), so these UTC millisecond timestamps are stored verbatim and passed directly into `new Date(...)` inside `DatePickerView.render()` (`date_picker.ts:68-71`):
   - `defaultDate: this._unlocal_date(new Date(this.model.value))`
   - `minDate: this.model.min_date != null ? this._unlocal_date(new Date(this.model.min_date)) : undefined`
   - `maxDate: this.model.max_date != null ? this._unlocal_date(new Date(this.model.max_date)) : undefined`
4. Meanwhile, `_on_select` (`date_picker.ts:95`) overwrites `this.model.value = date.toDateString()` (e.g., `"Mon Sep 16 2019"`), and the BokehJS default (`date_picker.ts:124`) is `new Date().toDateString()`. Passing a `toDateString()` string to `new Date(...)` parses it as **local midnight**, whereas passing a numeric UTC timestamp from Python or an ISO-8601 date-only string (`"2019-09-20"`) creates a **UTC midnight** instant.
5. Before this PR, `_unlocal_date` extracted the UTC date via `date.toISOString().substr(0, 10)`, which worked for Python UTC timestamps across all timezones but broke local-midnight `toDateString()` values in UTC+ timezones (#9129).
6. This PR adds lines 82–83 in `_unlocal_date`:
   ```ts
   const timeOffsetInMS = date.getTimezoneOffset() * 60000
   date.setTime(date.getTime() - timeOffsetInMS)
   ```
   Subtracting `date.getTimezoneOffset() * 60000` before `date.toISOString().substr(0, 10)` converts the instant so that `toISOString()` outputs the **local** calendar date of `date` instead of its UTC calendar date.
7. Verified directly in Node.js across `UTC`, `America/Los_Angeles`, `America/New_York`, `Pacific/Honolulu`, `Europe/London`, `Europe/Paris`, `Asia/Tokyo`, `Pacific/Kiritimati`, and `Australia/Lord_Howe`:
   - In every UTC- timezone (`getTimezoneOffset() > 0`, e.g. `America/Los_Angeles` PDT where `getTimezoneOffset() === 420`):
     - `1568937600000` (`date(2019, 9, 20)`) shifts from `2019-09-20T00:00:00.000Z` to `2019-09-19T17:00:00.000Z` → `Thu Sep 19 2019` (was `Fri Sep 20 2019`).
     - `1567296000000` (`min_date=date(2019, 9, 1)`) shifts to `Sat Aug 31 2019` (was `Sun Sep 01 2019`).
     - `1569801600000` (`max_date=date(2019, 9, 30)`) shifts to `Sun Sep 29 2019` (was `Mon Sep 30 2019`).
     - ISO date-only string `"2019-09-20"` shifts to `Thu Sep 19 2019` (was `Fri Sep 20 2019`).
   - In every UTC+ timezone (`getTimezoneOffset() < 0`, e.g. `Europe/London` BST, `Europe/Paris` CEST, `Asia/Tokyo`):
     - `datetime(2019, 9, 20, 23, 30, 0)` (`2019-09-20T23:30:00.000Z`) shifts forward by `|offset|` into `Sat Sep 21 2019` (was `Fri Sep 20 2019`).

**Failure / Breakage:**
This change fixes #9129 for post-selection `toDateString()` values in UTC+ timezones by introducing a severe regression across all UTC- timezones (e.g., all of North and South America) and for non-midnight Python `datetime` inputs in UTC+ timezones:
- **Initial `value` displayed 1 day early in all UTC- timezones:** Every Python `DatePicker(value=date(...))`—including the #9129 reproducer `DatePicker(value=datetime.date.today())`, `examples/models/file/widgets.py:66`, and `tests/integration/widgets/test_datepicker.py:43`—renders one day behind on initial load (and opens on the previous month when `value` is the 1st of a month).
- **Bokeh server updates to `dp.value` displayed 1 day early in all UTC- timezones:** Assigning `dp.value = date(...)` from Python sends a UTC millisecond timestamp, triggering `render()` and displaying the previous day.
- **`min_date` and `max_date` enforcement broken by 1 day in all UTC- timezones:** Because `min_date` and `max_date` are never rewritten by `_on_select`, they remain UTC timestamps for the lifetime of the widget. `min_date` shifts one day earlier (allowing selection of a disallowed earlier date) and `max_date` shifts one day earlier (disabling the actual `max_date` so the user cannot pick it).
- **Late-day Python `datetime` values shift 1 day forward in UTC+ timezones:** Passing a `datetime.datetime` whose time-of-day is within `|offset|` of UTC midnight (for example `datetime.utcnow()` near end-of-day, as used for `max_date` in `test_datepicker.py`) rolls forward to the next calendar day.

To fix both paths cleanly without breaking `CustomJS` callbacks expecting `cb_obj.value` as a `toDateString()` string, `DatePickerView` must handle the two representations according to their semantics rather than unconditionally shifting all `Date` objects by `getTimezoneOffset()`—treating numeric UTC epoch timestamps (and ISO-8601 date strings) using their UTC calendar components (`getUTCFullYear()`, `getUTCMonth()`, `getUTCDate()`) and local date strings (`toDateString()`) using their local calendar components (`getFullYear()`, `getMonth()`, `getDate()`).

---

### 2. New integration tests omit initial-value, `min_date`/`max_date`, and cross-timezone assertions, allowing both the UTC- regression and #9129 to pass undetected

**Priority:** Low
**File:** `tests/integration/widgets/test_datepicker.py` (lines 42–98)

**Evidence traced:**
1. `test_basic` (`test_datepicker.py:42-50`) constructs `DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])` but only asserts `.foo label` equals `"Select date"`; it never asserts that `.foo input`'s initial `value` attribute is `'Fri Sep 20 2019'`.
2. `test_js_on_change_executes` (`test_datepicker.py:52-70`) clicks day `16` and checks `'Mon Sep 16 2019'`, exercising only the post-selection `toDateString()` path. It never asserts the initial input value before clicking or that `min_date`/`max_date` disable the expected boundary days.
3. `test_server_on_change_round_trip` (`test_datepicker.py:72-98`) asserts `d0 == (2019, 9, 20)` and `d1 == (2019, 9, 16)` from the Python callback's `(old, new)` values, where `old` is the Python-side `datetime(2019, 9, 20)` unaffected by the client's mis-rendered initial date. It never checks the client input's displayed value initially or after a Python server-side update to `dp.value`.
4. None of the tests execute across non-UTC timezones (e.g., both a UTC- and a UTC+ timezone). On Travis CI (`.travis.yml`), jobs run in UTC where `getTimezoneOffset() === 0`, making `_unlocal_date`'s offset adjustment a no-op during CI runs.

**Failure / Breakage:**
Because initial rendered values, `min_date`/`max_date` bounds, server-to-client updates, and non-UTC timezones are all untested, the new regression suite passes both in UTC CI and in a developer's UTC- environment even while initial `value`, `min_date`, and `max_date` are broken by one day in every UTC- timezone—and would equally fail to catch a recurrence of #9129 in UTC CI.
