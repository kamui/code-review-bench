# Review of `main...review-head` (bokeh/bokeh#9232)

The change fixes the reported symptom, a picked date showing one day early east of UTC, but it does so by breaking dates supplied from Python for users west of UTC. It should not merge as written.

## High: Dates set from Python now render one day early for every user west of UTC

**Location:** `bokehjs/src/lib/models/widgets/date_picker.ts`, lines 79-83 (called for `value`, `min_date` and `max_date` at lines 68-71).

`_unlocal_date` receives two different kinds of input, and the new unconditional offset shift is right for only one of them. After a pick, `_on_select` stores `date.toDateString()`, which `new Date(...)` parses as *local* midnight; subtracting the offset is correct there and fixes #9129. But a date set from Python arrives as a number: `Date` is encoded by `BokehJSONEncoder` through `convert_datetime_type` (`bokeh/util/serialization.py`) as milliseconds at *UTC* midnight. Its UTC calendar day is already the intended day, so shifting it by the browser's offset moves it onto the wrong day.

I ran the method body from both refs in Node under several `TZ` values. For `date(2019, 9, 20)` (`1568937600000`), the base gives Sep 20 everywhere. The head gives **Thu Sep 19** in America/Los_Angeles, America/New_York and America/Sao_Paulo. The picked string `"Fri Sep 20 2019"` gives Sep 20 in those zones on both refs, so users there had no bug before and gain one here.

**What breaks:** for browsers in the Americas, `DatePicker(value=date(2019, 9, 20))` shows Sep 19 while the model and server still hold Sep 20. Later `value` updates from Python shift the same way, because each change re-renders the widget. The bounds shift too: `max_date=date(2019, 9, 20)` makes Sep 20 unselectable, and `min_date=date(2019, 9, 1)` lets the user pick Aug 31, sending the callback a date below the configured minimum.

The same shift also regresses zones east of UTC when the value carries a time. The Python `Date` property accepts `datetime` objects and does not strip the time (the new tests pass them). `datetime(2019, 9, 20, 23)` gave Sep 20 on the base in Europe/Paris, Europe/London and Asia/Tokyo, and now gives Sep 21. A `value=datetime.now()` late in the day therefore displays tomorrow.

**Remedy:** distinguish the inputs before conversion. Use the UTC year, month and day for numeric timestamps, and the local ones for the strings written by `_on_select`; alternatively, normalise `model.value` to a single representation.

## Low: The new integration tests cannot detect the original bug on a UTC runner, or the regression above in any zone

**Location:** `tests/integration/widgets/test_datepicker.py`, lines 42-50 and 52-70.

`test_basic` builds a picker with `value=datetime(2019, 9, 20)` but asserts only the label text, never the displayed input value. `test_js_on_change_executes` checks the displayed value only after a click, which exercises the local-string path alone. The server test checks model values, not the display. Nothing sets a browser timezone.

In the Node comparison, base and head return identical results for every input under `TZ=UTC`, so on a UTC runner these tests pass with or without the fix. In a zone west of UTC, the wrong initial date (Sep 19 instead of Sep 20) is never asserted, so the suite still passes.

**What breaks:** the regression above can ship with these tests green, and #9129 can return unnoticed on a UTC runner. Assert the initial `.bk-input` value in `test_basic`, and cover the conversion with at least one zone on each side of UTC.

## Coverage and limits

I read the whole diff, the rest of the widget, the Python `Date` property and its JSON encoding, the Selenium fixtures the tests use, and the other references to `DatePicker` in the repository. I found no security issue, feature-gate leak or developer-workflow break in the change. The in-place mutation of the `date` argument is harmless, because every caller passes a fresh `Date`.

The date conversions were executed in Node against the method bodies from both refs. The BokehJS build, a browser and the Selenium suite were unavailable, so the statements about test outcomes and the calendar's enabled days come from reading the code and from how Pikaday uses `minDate` and `maxDate`, not from a run of the widget.
