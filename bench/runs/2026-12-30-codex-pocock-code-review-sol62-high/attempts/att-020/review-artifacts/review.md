## Standards

- **Minor documented style breach.** `bokehjs/src/lib/models/widgets/date_picker.ts:79–81` starts comments with `//Get`, `//Then` and `//This`. The surrounding comments use a space after `//`. [CONTRIBUTING.md:77](.github/CONTRIBUTING.md:77) says “DO match the existing coding style.” Add a space after each `//`.

- **Possible Duplicated Code (judgment call).** `tests/integration/widgets/test_datepicker.py:43, 53, 78` repeats `dp = DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])`. Lines 58–62 and 86–90 also repeat the clicks on `.foo input` and `button[data-pika-day="16"]`. Changes to the setup or selectors require edits in several tests. Extract a picker factory and a shared date-selection helper.

- **Possible Mysterious Name (judgment call).** `tests/integration/widgets/test_datepicker.py:95–98` uses `d0` and `d1`. Readers have to trace the array positions back to the callback to tell which date each assertion checks. Rename them `old_date` and `new_date`.

- **Regression coverage gap (judgment call).** [CONTRIBUTING.md:81](.github/CONTRIBUTING.md:81) asks for regression tests when fixing bugs. `tests/integration/widgets/test_datepicker.py:47–50` checks only the label and console before any selection. The later checks can miss a wrong initial display because they inspect the input after a click or read callback data. Assert the initial input value in a browser west of UTC.

## Spec

- **High — Browsers west of UTC display Python dates a day early.** Issue #9129 says “the underlying value responds well but the displayed value corresponds to the selected day - 1 day.” `bokehjs/src/lib/models/widgets/date_picker.ts:82–83` applies the local offset to all three inputs at lines 68–71. Python serializes calendar dates as UTC-midnight milliseconds ([serialization.py:183](bokeh/util/serialization.py:183)). In Los Angeles, the new conversion displays September 20 as September 19 and shifts the September 1 minimum to August 31. It also blocks the intended maximum a day early. Preserve the UTC calendar day for Python timestamps and use local calendar fields for the `toDateString()` selection. Make that distinction before `new Date(...)` erases the input type.

- **Partial coverage of the first click.** Issue #9129 says “The displayed value updates correctly only if you select the 30th July a 2nd time.” `tests/integration/widgets/test_datepicker.py:66–68` checks the display after one click in the browser’s default time zone. In UTC the old conversion also passes. The server test at lines 94–98 checks only callback dates. Exercise UTC+2 and UTC−4 explicitly and assert the initial display and the displayed date after the first click in each zone.

A focused Node check of the conversion reproduced the Los Angeles date shifts. The July 30 selection string produced July 30 in Paris, Los Angeles and UTC. Browser and Selenium tests were unavailable.

**Standards — 4 findings**, chiefly the missing initial-display assertion. **Spec — 2 findings**, chiefly the one-day shift in values and limits west of UTC.
