# Code review: `main...review-head` (bokeh/bokeh#9232)

The project build, Selenium suite and browser were unavailable. Date behaviour was checked by running the merge-base and head versions of `_unlocal_date` in Node under several timezones. Test behaviour was traced from the code.

## Standards

### Documented-standard violations

#### Standards 1. The bug fix has no regression test that detects the bug

- **Location:** `tests/integration/widgets/test_datepicker.py:42-98`
- **Severity:** hard violation
- **Standard:** `.github/CONTRIBUTING.md`, DOs and DON'Ts: "**DO** include regression tests when fixing bugs."
- **Hunk:** the only assertion on a displayed date comes after a click:
  ```python
  el = page.driver.find_element_by_css_selector('.bk-input')
  assert el.get_attribute('value') == 'Mon Sep 16 2019'
  ```
- **Why it matters:** The original bug only occurs in UTC+ zones, and nothing in the tests, the test plugins or the CI scripts sets a timezone. On a UTC or UTC- machine these tests would also pass on the old code. `test_basic` checks only the label and never the initially displayed date, so it also misses the regression in Standards 3.
- **Suggested fix:** Assert that the input shows `Fri Sep 20 2019` before clicking. Exercise the conversion under at least one UTC+ and one UTC- zone. A BokehJS unit test run with `TZ` set would be cheapest; `bokehjs/test/models/widgets` has no date picker test today.

#### Standards 2. Comment formatting does not match the existing style

- **Location:** `bokehjs/src/lib/models/widgets/date_picker.ts:79-81`
- **Severity:** hard violation (minor)
- **Standard:** `.github/CONTRIBUTING.md`: "**DO** match the existing coding style."
- **Hunk:**
  ```ts
  //Get the UTC offset (in minutes) of date (will be based on the timezone of the user's system).
  //Then multiply to get the offset in ms.
  //This way it can be used to recreate the user specified date, agnostic to their local systems's timezone.
  ```
- **Why it matters:** BokehJS writes `// ` with a space: 1156 comment lines in `bokehjs/src/lib` have it and 46 do not, including these three. Every other comment in this file has the space. There is also a typo, "systems's".
- **Suggested fix:** Add the space and fix the typo. The wording needs replacing anyway (Standards 3).

### Judgement calls

#### Standards 3. Possible Mysterious Name, with a misleading comment that hides a behaviour bug

- **Location:** `bokehjs/src/lib/models/widgets/date_picker.ts:78-88`
- **Severity:** judgement call
- **Smell:** Mysterious Name
- **Hunk:**
  ```ts
  const timeOffsetInMS = date.getTimezoneOffset() * 60000
  date.setTime(date.getTime() - timeOffsetInMS)
  ```
- **Why it matters:** The comment says the result is "agnostic to their local systems's timezone", but the function now returns local midnight of the *local* date, which is the opposite of "unlocal". The offset, ISO string, split and rebuild steps amount to `new Date(date.getFullYear(), date.getMonth(), date.getDate())`. The method receives two input forms and treats them alike: Python sends UTC-midnight milliseconds (`bokeh/util/serialization.py:178-184`), while `_on_select` stores a local `toDateString()` string. Displayed day for 20 Sep 2019:

  | Zone | ms, old | ms, new | string, old | string, new |
  |---|---|---|---|---|
  | UTC | 20 | 20 | 20 | 20 |
  | New York, Los Angeles | 20 | **19** | 20 | 20 |
  | Berlin, Tokyo | 20 | 20 | **19** | 20 |

  The change also deletes the old comment explaining that dates arrive as UTC timestamps and that pikaday uses local time.
- **Suggested fix:** Branch on the input form: read UTC parts for numeric timestamps and local parts for date strings. Document both forms and rename the method to match.

#### Standards 4. Possible Primitive Obsession, the root of Standards 3

- **Location:** `bokehjs/src/lib/models/widgets/date_picker.ts:68-71`, `:104-106` (pre-existing lines)
- **Severity:** judgement call
- **Smell:** Primitive Obsession
- **Hunk:**
  ```ts
  defaultDate: this._unlocal_date(new Date(this.model.value)),
  ```
- **Why it matters:** A calendar date travels as either a number or a string. It is typed `p.Property<string>`, defined as `p.Any`, and flattened by `new Date(...)` before `_unlocal_date` sees it, so the information needed to convert it correctly is lost.
- **Suggested fix:** Pass the raw value to one parsing helper typed `number | string`. Beyond what fixing Standards 3 requires, this need not block the change.

#### Standards 5. Possible Duplicated Code in the tests

- **Location:** `tests/integration/widgets/test_datepicker.py:43`, `:53`, `:78`
- **Severity:** judgement call
- **Smell:** Duplicated Code
- **Hunk** (identical three times):
  ```python
  dp = DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])
  ```
- **Why it matters:** Changing the fixture means editing three places. The sequence that clicks the 16th is also repeated. Sibling tests tolerate some repetition, so this is low priority.
- **Suggested fix:** Add a small module-level helper, as `test_spinner.py` does with `enter_value_in_spinner`.

#### Standards 6. Test inputs go against the property's documented contract

- **Location:** `tests/integration/widgets/test_datepicker.py:43`, `:53`, `:78`
- **Severity:** judgement call
- **Standard:** `bokeh/core/property/datetime.py`, `Date` docstring: "Accept Date (but not DateTime) values."
- **Hunk:**
  ```python
  value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow()
  ```
- **Why it matters:** These validate only because `datetime` subclasses `date`. `utcnow()` also adds a time of day and a wall-clock dependency to a test about date boundaries. The repo's own example uses `date(...)` (`examples/models/file/widgets.py:66`).
- **Suggested fix:** Use `date(2019, 9, 20)` and a fixed `max_date` such as `date(2019, 9, 30)`.

#### Standards 7. Small departures from sibling tests

- **Location:** `tests/integration/widgets/test_datepicker.py:42`, `:98`
- **Severity:** judgement call
- **Smell:** Mysterious Name
- **Hunk:**
  ```python
  def test_basic(self, bokeh_model_page):
  ```
- **Why it matters:** `test_basic` checks only the label. Eight sibling tests call this `test_displays_title`, and no other integration test is named `test_basic`. Separately, `test_server_on_change_round_trip` silently omits the console-error check, where every sibling file with server tests except `test_textarea_input.py` notes that it is disabled pending issue 7970.
- **Suggested fix:** Rename the test and add the marker comment.

The other baseline smells produced no findings. No release note is needed, because the PR template asks for one only for a "new feature or API change".

## Spec

The spec is the originating issue, #9129, plus the PR title. The fix works for the exact click the issue describes, but it breaks dates that come from Python for users west of UTC.

`_unlocal_date` receives numbers from Python (UTC-midnight milliseconds) and strings from the browser after a pick (`toDateString()`, parsed as local midnight). The merge-base version is right for numbers and wrong for strings in UTC+ zones. The head version is right for strings and wrong for numbers in UTC- zones.

### (a) Missing or partial requirements

#### Spec 1. The tests would not reliably catch the reported bug, and miss the regression

- **Location:** `tests/integration/widgets/test_datepicker.py:42-98`
- **Spec line:** "if you click on 30th July 2019, the displayed value is 29th July 2019"
- **Evidence:** `test_js_on_change_executes` does the right action and its assertion matches what head produces, but there are four gaps:
  - No timezone is set. In UTC, merge-base and head give identical results, so the test passes without the fix. It fails on the old code only in a UTC+ browser.
  - The initial display is never asserted, so Spec 2 goes unnoticed even in a UTC- browser.
  - The date limits are never asserted, so Spec 3 is missed too.
  - `test_server_on_change_round_trip` checks only Python-side values. The issue says "the underlying value responds well", so this covers the part that already worked.
- **Why it matters:** The fix is unprotected, and the regression it introduces would pass the new suite.
- **Suggested fix:** Assert the initial input value, the post-click value and the enabled limits under at least one UTC- and one UTC+ zone. A BokehJS unit test of the conversion under several `TZ` values would be cheaper than Selenium.

### (b) Scope creep

No findings.

### (c) Implemented but wrong

#### Spec 2. A `value` set from Python now displays one day early in every UTC- timezone

- **Location:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`, reached from line 68
- **Spec line:** "the displayed value corresponds to the selected day - 1 day"; the issue's example uses `DatePicker(value=datetime.date.today())`
- **Evidence:** With `TZ=America/New_York` and `value=date(2019, 9, 20)`, sent as `Date.UTC(2019, 8, 20)`, merge-base shows `Fri Sep 20 2019` and head shows `Thu Sep 19 2019`. Over 3,653 consecutive days (2015–2024), head was wrong on every day in New York, Los Angeles, São Paulo and Honolulu; merge-base was never wrong for these inputs.
- **Why it matters:** This is the symptom from #9129, moved to users in the Americas. It appears on first render with no click needed, and again whenever Python sets `value`. The model still holds the 20th, so the display and the model disagree. This regression should block the merge.
- **Suggested fix:** Branch on the input type instead of always shifting. For numbers, build the date from UTC parts: `new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())`. For `toDateString()` strings, use `new Date(str)` unchanged. ISO strings such as `"2019-09-20"` parse as UTC and need the UTC-parts branch.

#### Spec 3. `min_date` and `max_date` also shift one day early in UTC- timezones

- **Location:** `bokehjs/src/lib/models/widgets/date_picker.ts:70-71`, through lines 82-83
- **Spec line:** "Fixed issue of Datepicker displaying the wrong date" (PR title); the issue does not ask for any change to the limits
- **Evidence:** With `TZ=America/New_York`, `min_date=date(2019, 9, 1)` and `max_date=date(2019, 9, 30)`, merge-base gives Sep 1 and Sep 30. Head gives **Aug 31** and **Sep 29**.
- **Why it matters:** The user can pick a day before `min_date` and cannot pick `max_date`. Unlike `value`, the limits do not correct themselves after a pick, because they stay numeric. The effect on selection is inferred from the values passed to Pikaday, which was not run.
- **Suggested fix:** The same as Spec 2. Limits set from Python arrive as numbers, so the old UTC-parts conversion was right for them.

#### Spec 4. Values with a time of day can now show one day late in UTC+ timezones

- **Location:** `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`
- **Severity:** lower than Spec 2 and 3
- **Spec line:** "Fixed issue of Datepicker displaying the wrong date for users in UTC+ timezones."
- **Evidence:** With `TZ=Asia/Tokyo` and `datetime(2019, 9, 20, 20, 0)`, merge-base shows `Fri Sep 20 2019` and head shows `Sat Sep 21 2019`.
- **Why it matters:** The `Date` docstring says datetimes are not accepted, but `Date.validate` lets them through with their time intact. The PR's own tests pass `max_date=datetime.utcnow()`.
- **Suggested fix:** Covered by the fix for Spec 2.

## Summary

Standards: 7 findings (2 hard, 5 judgement calls), worst is the missing timezone regression test (Standards 1). Spec: 4 findings, worst is Python-supplied dates displaying one day early in all UTC- timezones (Spec 2).
