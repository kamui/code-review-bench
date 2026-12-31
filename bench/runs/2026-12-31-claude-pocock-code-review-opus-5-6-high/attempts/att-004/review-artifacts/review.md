Reviewed `main...review-head` (5 commits, 2 files, +104/−2) against issue #9129 and the PR text. The project build, the Selenium suite and a browser were unavailable. Timezone results come from running the old and new `_unlocal_date` bodies in `node` under different `TZ` values.

## Standards

### Documented-standard violations

#### 1. `tests/integration/widgets/test_datepicker.py:42-98`: hard violation. The bug fix has no effective regression test.

- **Rule:** `.github/CONTRIBUTING.md`, DOs and DON'Ts: "**DO** include regression tests when fixing bugs."
- **Hunk:**
  ```python
  results = page.results
  assert results['value'] == 'Mon Sep 16 2019'
  el = page.driver.find_element_by_css_selector('.bk-input')
  assert el.get_attribute('value') == 'Mon Sep 16 2019'
  ```
- **Why it matters:** The bug only appears in UTC+ timezones, but no test sets a timezone, and there is no `TZ` setting in `.travis.yml`, `scripts/ci`, `bokehjs/make` or `bokeh/_testing`. Under `TZ=UTC` the old and new code give identical results, so these tests would also pass without the fix. No test asserts the initially displayed date (`2019-09-20`), which hides a behaviour change: for the UTC-midnight milliseconds Python sends, the old code gives Sep 20 under `America/New_York` and the new code gives Sep 19.
- **Fix:** Add a BokehJS unit test, e.g. `bokehjs/test/models/widgets/date_picker.ts`, with an entry in that directory's `index.ts` as `testing.rst` requires. Cover both input forms (epoch milliseconds and `toDateString()` strings) under at least one UTC+ and one UTC− `TZ`. Also assert the initial `.foo input` value in an integration test.

#### 2. `bokehjs/src/lib/models/widgets/date_picker.ts:79-82`: judgement call. Style differs from the surrounding code.

- **Rule:** `.github/CONTRIBUTING.md`: "**DO** match the existing coding style."
- **Hunk:**
  ```ts
  //Get the UTC offset (in minutes) of date (will be based on the timezone of the user's system).
  //Then multiply to get the offset in ms.
  //This way it can be used to recreate the user specified date, agnostic to their local systems's timezone.
  const timeOffsetInMS = date.getTimezoneOffset() * 60000
  ```
- **Why it matters:** Prose comments in this file use `// ` with a space, and locals under `models/` are mostly snake_case. The comment also has a typo, "systems's". No linter rule covers any of this.
- **Fix:** Use `// ` and a name like `offset_ms`, and fix the typo.

#### 3. `bokehjs/src/lib/models/widgets/date_picker.ts:79-81`: judgement call. The new comment is misleading and drops the rationale.

- **Rule:** `sphinx/source/docs/dev_guide/documentation.rst`: contributions need "sufficient and appropriate documentation support". This is a loose fit for an inline comment.
- **Hunk:**
  ```diff
  -    // this sucks but the date comes in as a UTC timestamp and pikaday uses Date's local
  -    // timezone-converted representation. We want the date to be as given by the user
  +    //This way it can be used to recreate the user specified date, agnostic to their local systems's timezone.
  ```
- **Why it matters:** The removed comment explained why the function exists: a UTC timestamp comes in, and Pikaday works in local time. The new one narrates the arithmetic and claims timezone independence, which the UTC− result in finding 1 contradicts.
- **Fix:** Restore the reason, and state which input forms the function accepts.

#### 4. `tests/integration/widgets/test_datepicker.py:43, 53, 78`: judgement call. The tests use `datetime` where the property is for dates, plus a moving `max_date`.

- **Rule:** `.github/CONTRIBUTING.md`, match the existing style: the repo's examples use `DatePicker(value=date(2017, 8, 1))`, and the `Date` property docstring (`bokeh/core/property/datetime.py:52`) says "Accept Date (but not DateTime) values." `testing.rst` also says "Be as simple as possible (only include things under test and nothing extra)"; that guideline is written for screenshot tests, so it applies only by analogy.
- **Hunk:** `value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow()`
- **Why it matters:** `datetime` passes validation only because it subclasses `date`. `utcnow()` adds a time of day and changes the fixture on every run, in a test about date boundaries.
- **Fix:** Use `date(2019, 9, 20)` and similar, with a fixed `max_date` such as `date(2019, 9, 30)`, or drop the bounds.

#### 5. `tests/integration/widgets/test_datepicker.py:92-98`: judgement call, minor. The console-error check is omitted without explanation.

- **Rule:** `.github/CONTRIBUTING.md`, match the existing style.
- **Hunk:** the test ends at `assert d1.timetuple()[:3] == (2019, 9, 16)`.
- **Why it matters:** Most sibling round-trip tests end with a `# XXX (bev) disabled until .../issues/7970 is resolved` comment and the commented-out assertion. Without that marker, this test will be missed when #7970 is resolved.
- **Fix:** Add the same comment.

### Baseline smells (all judgement calls)

#### 6. `bokehjs/src/lib/models/widgets/date_picker.ts:78-88`: possible Primitive Obsession.

- **Hunk:** `date.setTime(date.getTime() - timeOffsetInMS)`, applied to every input.
- **Why it matters:** `value` arrives either as UTC-midnight milliseconds (from Python) or as a local date string (from `_on_select`, via `toDateString()`). The two need different conversions, but `new Date(...)` erases the difference before `_unlocal_date` runs, so one unconditional shift fixes one form and breaks the other. The untyped `p.Any` property was already there, but this change now relies on it.
- **Fix:** Convert by representation in one helper that takes the raw value: read UTC fields for numbers and local fields for date strings. Alternatively, use one canonical form for `value` everywhere.

#### 7. `bokehjs/src/lib/models/widgets/date_picker.ts:82`: possible Duplicated Code (magic number).

- **Hunk:** `date.getTimezoneOffset() * 60000`
- **Why it matters:** `ONE_MINUTE` is already exported from `bokehjs/src/lib/models/tickers/util.ts:14`. The duplicate is existing code rather than another hunk, so this is a loose fit.
- **Fix:** Import the constant, or name it locally. Fixing finding 6 may remove the line altogether.

#### 8. `tests/integration/widgets/test_datepicker.py:43, 53, 78` and `58-62, 86-90`: possible Duplicated Code.

- **Hunk:** the same constructor three times, and the same open-then-pick sequence twice:
  ```python
  dp = DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])
  ```
  ```python
  el = page.driver.find_element_by_css_selector('.foo input')
  el.click()
  el = page.driver.find_element_by_css_selector('button[data-pika-day="16"]')
  el.click()
  ```
- **Why it matters:** The fixes for findings 1 and 4 would each need repeating. Repeated constructors are common in sibling tests, so this is weak; the interaction helper has precedent in `enter_value_in_spinner` and `enter_value_in_color_picker`.
- **Fix:** Extract something like `pick_day(driver, day)`, and optionally a small `DatePicker` factory.

#### 9. `tests/integration/widgets/test_datepicker.py:42`: possible Mysterious Name.

- **Hunk:** `def test_basic(self, bokeh_model_page):`
- **Why it matters:** It only checks the label text and console errors. Siblings call this `test_displays_title`. "Basic" suggests date display is covered, and it is not.
- **Fix:** Rename it to `test_displays_title`, and put the initial-date assertion in its own test.

No instances found of the other baseline smells.

## Spec

#### 1. `bokehjs/src/lib/models/widgets/date_picker.ts:82-83` (reached from lines 68, 70 and 71): category (c), high severity. The fix shows the wrong date to users west of UTC.

- **Spec:** Issue title: "Datepicker displayed value is not updating correctly". The issue's example is `DatePicker(value=datetime.date.today())`. PR title: "Fixed issue of Datepicker displaying the wrong date for users in UTC+… timezones."
- **What is wrong:** The change fixes the case in the issue but regresses UTC− users. `model.value` reaches `_unlocal_date` in two forms, and subtracting the offset suits only one:
  - After a click, `_on_select` stores `date.toDateString()`. `new Date("Tue Jul 30 2019")` parses that as local midnight, so subtracting the offset is correct.
  - From Python, a `date` is serialized as UTC-midnight epoch milliseconds (`bokeh/util/serialization.py:183-184`). That is already UTC-based, so subtracting a positive offset moves it to the previous day.
- **Evidence:**

  | TZ | Input | Old | New |
  |---|---|---|---|
  | Europe/Paris, Asia/Tokyo | string `Tue Jul 30 2019` (after click) | Jul 29 (the reported bug) | Jul 30, correct |
  | Europe/Paris, Asia/Tokyo | epoch for `date(2019,7,30)` | Jul 30 | Jul 30, correct |
  | America/New_York, America/Los_Angeles | string (after click) | Jul 30 | Jul 30, correct |
  | **America/New_York, America/Los_Angeles** | **epoch for `date(2019,7,30)`** | **Jul 30, correct** | **Jul 29, wrong** |

- **Why it matters:** The issue's own example now shows the previous day on load for anyone in the Americas, and a value set later from a Python callback is affected the same way. `min_date` and `max_date` go through the same function: in UTC− zones both bounds move back a day, so one out-of-range day can be picked and the last allowed day cannot.
- **Fix:** Branch on the input form. For numeric (epoch) values, build the local date from `getUTCFullYear()/getUTCMonth()/getUTCDate()`. For strings from `toDateString()`, use `new Date(value)` unchanged, since it is already local midnight. Alternatively, have `_on_select` store a form with the same UTC meaning as the Python values, and keep the original `_unlocal_date`.

#### 2. `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`: category (c), low severity. Late-evening `datetime` values move to the next day for UTC+ users.

- **Spec:** "Fixed issue of Datepicker displaying the wrong date for users in UTC+… timezones."
- **What is wrong:** This has the same root cause as finding 1. `datetime(2019,9,20,23,0)` from Python gives Sep 20 with the old code and Sep 21 with the new code, in both Paris and Tokyo.
- **Why it matters:** `Date` is documented as "Accept Date (but not DateTime)", but its `validate` lets `datetime` through, and the PR's own tests pass `max_date=datetime.utcnow()`. In UTC+ zones late in the UTC day, that bound allows one extra day compared with the old code.
- **Fix:** The numeric/UTC branch in finding 1 also fixes this.

#### 3. `tests/integration/widgets/test_datepicker.py:42-98`: category (a), medium severity. The tests only partly cover the reported bug.

- **Spec:** "- [ ] tests added / passed" (left unchecked), with "fixes #9129". The issue says: "the displayed value corresponds to the selected day - 1 day".
- **What is wrong:**
  - No timezone is set. In a UTC or UTC− browser, the old code also gives `Mon Sep 16 2019` after a click, so the display assertion passes without the fix.
  - The initial displayed date is never checked. No test checks that `value=datetime(2019, 9, 20)` displays as `Fri Sep 20 2019`, which is what now fails in UTC− zones.
  - `test_server_on_change_round_trip` checks only the Python-side values, which the issue says already worked ("the underlying value responds well").
- **Why it matters:** The tests can pass with the original bug present, and they do not catch the regression in finding 1. Whether they pass at all is unverified, because the Selenium suite could not be run.
- **Fix:** Assert the input's value on initial render and after selection. Run the conversion in at least one UTC+ and one UTC− zone; a BokehJS unit test under different `TZ` values would be cheapest. Cover both epoch and string inputs, and the `min_date`/`max_date` bounds.

**Category (b), scope creep:** nothing qualifies. The net diff is only the date fix and its tests, and the `.idea/vcs.xml` commit leaves no net change.

**Summary:** Standards has 9 findings, the worst being the missing effective regression test (finding 1, the only hard violation). Spec has 3 findings, the worst being that Python-supplied dates and bounds now display a day early for users west of UTC (finding 1).
