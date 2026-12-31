## Standards

No documented standard violations found. All three findings are judgment calls.

**Possible Duplicated Code in the picker setup** [tests/integration/widgets/test_datepicker.py:43](tests/integration/widgets/test_datepicker.py#L43)

Lines 43, 53 and 78 repeat `DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])`. The three tests can drift when the dates or selectors change. Use a shared factory that returns a fresh picker for each test.

**Possible Duplicated Code in the calendar interaction** [tests/integration/widgets/test_datepicker.py:58](tests/integration/widgets/test_datepicker.py#L58)

Lines 58–62 and 86–90 both click `'.foo input'` and then `'button[data-pika-day="16"]'`. A change to Pikaday’s markup would require editing both tests. Extract `select_day(page, day)` to keep the selectors in one place.

**Possible Duplicated Code and Mysterious Name in the callback assertions** [tests/integration/widgets/test_datepicker.py:95](tests/integration/widgets/test_datepicker.py#L95)

Lines 95–98 repeat `d0 = datetime.utcfromtimestamp(results['data']['val'][0]/1000)` for `d1`. The names obscure which date came before the selection. Unpack the timestamps as `old_value` and `new_value` and apply the same UTC date conversion to both.

## Spec

**High — UTC− users see the previous day for Python dates and both bounds** [bokehjs/src/lib/models/widgets/date_picker.ts:83](bokehjs/src/lib/models/widgets/date_picker.ts#L83)

Issue #9129 says “the underlying value responds well but the displayed value corresponds to the selected day - 1 day.” The offset fixes the first click in UTC+2, but `render()` also passes Python’s UTC-midnight timestamps through this conversion. In Los Angeles, September 20, 2019 displays as September 19 on load. Moving both bounds back a day allows a day before `min_date` and excludes `max_date`. Preserve UTC calendar fields for numeric timestamps and local calendar fields for Pikaday’s `toDateString()` values. Branch before `new Date()` erases the input type.

**Medium — The first-click test can pass with the original bug** [tests/integration/widgets/test_datepicker.py:65](tests/integration/widgets/test_datepicker.py#L65)

Issue #9129 says “The displayed value updates correctly only if you select the 30th July a 2nd time.” Lines 65–68 check the first click in the browser’s default timezone. In UTC the original conversion already passes, and the tests never check the initial date or selectable boundaries. Run the September first-click assertion in Europe/Paris and check the initial display and both bounds in America/Los_Angeles.

I checked the date conversion in Node under UTC, Europe/Paris and America/Los_Angeles. Browser and Selenium execution were unavailable.

**Summary** — Standards: 3 findings, worst is repeated picker setup. Spec: 2 findings, worst is the one-day shift in initial dates and bounds west of UTC.
