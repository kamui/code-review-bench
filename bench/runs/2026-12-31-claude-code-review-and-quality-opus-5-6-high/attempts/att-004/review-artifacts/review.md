## Review: bokeh/bokeh#9232, DatePicker shows the wrong date in UTC+ time zones

**Verdict: Request changes.** The PR fixes the reported bug for dates picked in UTC+ zones. However, it introduces the same off-by-one-day error for everyone west of UTC whenever the date comes from Python, including on first load.

Reviewed ref: `review-head` at `36549bca3a63d581f7b68d08054a7813c1e6a499`, against merge-base `ccb4bcb4c2b841d89b0e88303a97bf4604a5795f`. The checkout was clean before and after the review.

### Findings

#### 1.

**Critical:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-83` (regression): The offset shift makes every date sent from Python display one day early for users west of UTC.

`_unlocal_date` receives two different encodings, and this change fixes one by breaking the other:

- **Dates set in Python** (`value`, `min_date`, `max_date`) arrive as epoch milliseconds at **UTC** midnight (`convert_datetime_type` in `bokeh/util/serialization.py`). The old code handled these correctly.
- **Dates picked in the browser** are stored by `_on_select` as `"Mon Sep 16 2019"`, which `new Date()` parses as **local** midnight. This is the case that failed in UTC+ zones (#9129).

Subtracting the offset unconditionally makes the function return the local calendar day for both. With `DatePicker(value=date(2019, 9, 20), min_date=date(2019, 9, 1))`, a browser in New York or Los Angeles now shows **Thu Sep 19** on load, and Aug 31 becomes selectable. A `max_date` also moves back a day, so the last allowed day can't be picked. The model still holds the 20th, so the display and the value disagree, which is the same symptom as #9129 for a different group of users.

UTC+ zones also regress when a `datetime` with a late time is passed: `datetime(2019, 9, 20, 23, 0)` now shows Sep 21 in London, Paris and Tokyo.

Picking a date does work in US time zones, so a manual check that only clicks a day would not reveal this. The new comment's claim that the result is "agnostic to their local systems's timezone" is also incorrect.

**Suggested fix:** Pass the raw value in and read the day in the zone it was encoded in, then drop the `new Date(...)` wrappers at lines 68, 70 and 71:

```ts
_unlocal_date(value: number | string): Date {
  const d = new Date(value)
  // Python dates arrive as epoch ms at UTC midnight, and "YYYY-MM-DD" parses as UTC.
  // A picked date is a toDateString() string, which parses as local midnight.
  const is_utc = typeof value === "number" || /^\d{4}-\d{2}-\d{2}$/.test(value)
  return is_utc
    ? new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())
    : new Date(d.getFullYear(), d.getMonth(), d.getDate())
}
```

This logic gave the right day for all five inputs I tried in all six time zones listed under Verification.

#### 2.

`tests/integration/widgets/test_datepicker.py:42-70`: These tests don't protect against the original bug on a UTC machine, and they miss the regression above in every time zone.

- **Original bug:** the picked-date assertions at lines 65 and 68 only fail on the old code when the browser runs in a UTC+ zone. In UTC and US zones the old function already returns Sep 16. Neither `.travis.yml` nor the `driver` fixture sets a time zone.
- **New regression:** `test_basic` sets `value`, `min_date` and `max_date` but only checks the label. No test checks the date displayed on load, or the min/max limits.

**Suggested fix:**

- Assert the initial input value in `test_basic`, before any click: `.foo input` should have the value `Fri Sep 20 2019`.
- Add a BokehJS unit test for the date conversion, next to `bokehjs/test/models/widgets/slider.ts`. Cover an epoch-ms value and a `toDateString()` value, and run it with `TZ` set to one zone on each side of UTC, such as `America/New_York` and `Europe/Paris`. This is cheaper than running Selenium in several time zones.

#### 3.

**FYI** `bokehjs/src/lib/models/widgets/date_picker.ts:104-106` (pre-existing): `value`, `min_date` and `max_date` are typed as `string`, but Python sends numbers.

The incorrect type hides the two encodings behind the bug above. This was already the case in the base branch.

**Suggested fix:** Typing them as `number | string` as part of the fix would make the distinction visible to the compiler.

### Five axes

| Axis | Result |
| --- | --- |
| Correctness | Fixes picked dates in UTC+ zones; breaks Python-supplied dates west of UTC (finding 1). Tests miss both cases on a UTC machine (finding 2). |
| Readability | The new comment describes behaviour the code doesn't have; the suggested fix replaces it. |
| Architecture | One function handles two date encodings without telling them apart (findings 1 and 3). |
| Security | No concerns. |
| Performance | No concerns. |

### Verification

I extracted the `_unlocal_date` body from each branch and ran it in Node under six `TZ` settings:

| Input | Zone | Base | This PR |
| --- | --- | --- | --- |
| Python `date(2019, 9, 20)` as epoch ms | Los Angeles, New York | Sep 20 | **Sep 19 (wrong)** |
| Python `date(2019, 9, 20)` as epoch ms | UTC, London, Paris, Tokyo | Sep 20 | Sep 20 |
| Picked `"Mon Sep 16 2019"` | London, Paris, Tokyo | **Sep 15 (wrong)** | Sep 16 |
| Picked `"Mon Sep 16 2019"` | UTC, Los Angeles, New York | Sep 16 | Sep 16 |
| Python `datetime(2019, 9, 20, 23, 0)` as epoch ms | London, Paris, Tokyo | Sep 20 | **Sep 21 (wrong)** |

**Not run:** the project build, the BokehJS tests and the Selenium suite were unavailable, so I have not confirmed that the new tests pass or that the suggested fix compiles. I also could not do the skill's condition-inversion experiment against the real suite. Finding 2 instead rests on reading the assertions and running the base function, which is equivalent to removing the fix. The epoch-ms encoding comes from reading the Python serializer, not from running it.

### Merge recommendation

**Request changes.** Fix finding 1 and add the coverage in finding 2 before merging. Finding 3 is optional.
