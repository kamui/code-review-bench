# Review of bokeh/bokeh#9232: DatePicker timezone fix

The patch fixes the reported symptom: a date picked in a UTC-positive timezone now displays correctly. However, it moves the same off-by-one error to every user west of UTC, for every date that comes from Python. I would not merge it in this form.

## Findings

### 1. [High] Dates set from Python now display one day early, and limits shift by a day, in all UTC-negative timezones

**Location:** `bokehjs/src/lib/models/widgets/date_picker.ts:79-83` (reached from the `value`, `min_date` and `max_date` calls at lines 68-71)

`_unlocal_date` receives two kinds of input, and the new unconditional offset is only right for one of them.

- After a user picks a day, `_on_select` stores `date.toDateString()`. `new Date("Fri Sep 20 2019")` parses that as **local** midnight, so subtracting `getTimezoneOffset()` is correct.
- Values from Python arrive as a number. `convert_datetime_type` (`bokeh/util/serialization.py:178-184`) encodes `date` and `datetime` as milliseconds at **UTC** midnight. `toISOString()` already gives the right day for these. West of UTC `getTimezoneOffset()` is positive, so the subtraction moves the instant into the previous UTC day before the date is extracted.

I ran the old and new function bodies in Node under different `TZ` values, with the number Python sends for 2019-09-20:

| TZ | Before this PR | After this PR |
| --- | --- | --- |
| America/Los_Angeles, America/New_York, America/Sao_Paulo | Fri Sep 20 2019 | **Thu Sep 19 2019** |
| UTC, Europe/London, Europe/Paris, Asia/Kolkata, Pacific/Auckland | Fri Sep 20 2019 | Fri Sep 20 2019 |

Sweeping 10,950 consecutive days gave a wrong result for every day in each of the three American zones. Picked strings were correct in all the zones tested, which explains why a manual check in PST that only clicks a day looks fine.

**What breaks:** for anyone in the Americas, `DatePicker(value=date(2019, 9, 20))` opens showing September 19 while the Python model still holds September 20. The same happens when a server callback assigns `value`, or when a page is loaded from server state. The limits shift too: with `min_date=date(2019, 9, 10)` and `max_date=date(2019, 9, 20)`, the converted limits are September 9 and 19. The user can therefore submit a date below the minimum and cannot select the permitted maximum. These cases worked before this change.

**Suggested direction:** convert according to the input type before it becomes a `Date`. For numeric timestamps, build the local date from the UTC year, month and day. For the `toDateString()` form, use the parsed local date without an offset. ISO date-only strings such as `"2019-09-20"` also parse as UTC midnight and regress in the same way.

### 2. [Low] The new integration tests miss the regression above and, on a UTC machine, cannot detect the original bug

**Location:** `tests/integration/widgets/test_datepicker.py:42-68` and `tests/integration/widgets/test_datepicker.py:84-98`

No test checks the date shown before a click, or which days the limits allow. `test_basic` passes `value`, `min_date` and `max_date` but only asserts the label text and the absence of console errors. `test_js_on_change_executes` checks the input only after day 16 is clicked, which is the string path that works in every zone. `test_server_on_change_round_trip` checks the Python-side values (`old` and `new`), which stay correct while the display is wrong.

The tests also do not set a timezone, and I found no timezone setting in `.travis.yml`, `scripts/ci`, `conftest.py` or `bokeh/_testing`. When the browser runs in UTC the offset is zero, so the old and new implementations return identical dates and the tests pass with or without the fix. A UTC-positive machine would catch the original bug through the assertion at line 68.

**What breaks:** the suite passes in the Americas while the widget shows the wrong initial date, and a UTC run gives no protection against #9129 returning. Asserting the initial `.bk-input` value and the enabled state of the boundary days, with the browser run in one UTC-negative and one UTC-positive zone, would cover both input paths.

## Other checks

- The new in-place `date.setTime(...)` is safe with the current callers, because each passes a newly created `Date`.
- A picked value is not echoed back to the browser connection that sent it (`bokeh/server/session.py:210-223`), so finding 1 does not affect the display immediately after a pick.
- I found no security, developer-setup or feature-gate issues in the changed code.

## Verification limits

The conversion results come from running the function logic in Node, and the serialization path was traced by reading. The project build, a browser and the Selenium suite were unavailable, so the test conclusions come from reading the assertions and were not observed in a test run.
