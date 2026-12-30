## Standards

No hard documented-standard violations found. The added integration tests use pytest, absolute Bokeh imports, and the `bokeh.models` API as described in `sphinx/source/docs/dev_guide/testing.rst`.

- **Judgement call — Duplicated Code** (`tests/integration/widgets/test_datepicker.py:43`, repeated at lines 53 and 78): all three tests repeat the same `DatePicker` setup, including the title, initial date, bounds, and CSS class. A fixture or helper could share this setup. This is a low severity smell, not a documented-standard violation.

## Spec

- **[P1] Preserve UTC calendar dates in UTC− timezones** — `bokehjs/src/lib/models/widgets/date_picker.ts:82-83`.

  The new offset subtraction can move a UTC-midnight date to the previous calendar day in a UTC− timezone. For example, an initial value of September 20 at 00:00 UTC is September 19 at 17:00 in Los Angeles; subtracting the positive 7-hour `getTimezoneOffset()` makes the ISO date September 19. The picker can therefore display the initial value, `min_date`, or `max_date` one day early for users west of UTC. The prior implementation kept the UTC calendar day for these serialized values.

  Keep UTC-serialized date values on their UTC calendar date, and apply local offset correction only to inputs that represent local calendar dates.

- **[P2] Exercise the reported UTC+ display regression in the integration test** — `tests/integration/widgets/test_datepicker.py:61-68`.

  The issue reports that in UTC+2, selecting a date first leaves the display one day behind and only a second selection corrects it. This test selects September 16 and checks the resulting value and input text, but it does not run with a UTC+ timezone. The test can pass in a timezone that never had the reported failure, so it does not guard the fix's core condition. Run this assertion in an explicit UTC+ timezone and verify that the first selection displays the selected day.

Summary: Standards: 1 finding (worst: low severity duplicated-code judgement call). Spec: 2 findings (worst: P1 UTC− calendar-date regression).
