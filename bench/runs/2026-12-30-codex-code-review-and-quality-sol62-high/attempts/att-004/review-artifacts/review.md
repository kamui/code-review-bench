## Review: Bokeh #9232 — DatePicker displays the wrong date in UTC+ time zones

### Context

The change fixes #9129 for selections east of UTC but introduces a regression for Python-supplied dates west of UTC.

### Correctness

**Critical:** `bokehjs/src/lib/models/widgets/date_picker.ts:82–83` Python serializes dates as UTC-midnight milliseconds (`bokeh/util/serialization.py:183–184`). In Los Angeles, the new subtraction moves September 20 to September 19. The same helper moves a September 1–30 range to August 31–September 29, allowing a day before the minimum and blocking the valid maximum. Pass the raw model value into the helper so it can preserve UTC calendar fields for numeric timestamps and ISO dates while using local calendar fields for Pikaday’s `toDateString()` values.

`tests/integration/widgets/test_datepicker.py:52–68` The new test clicks an interior day before checking the input. In Los Angeles, clicking September 16 overwrites the incorrect initial display and still passes. The server test checks the model dates, and in UTC even the original first-click bug goes undetected. Run the browser case in Paris and Los Angeles with fixed September bounds. Assert the initial September 20 display, verify both endpoints and adjacent disabled days, and keep the first-click display and callback assertions.

### Readability

The offset arithmetic is easy to follow. Its comment claims timezone independence, which holds only for the local selection path.

### Architecture

The conversion belongs in DatePickerView. Constructing a JavaScript Date before calling the helper discards the distinction between server timestamps and local selection strings. The change adds no dependencies.

### Security

The change adds no new data source or injection path.

### Performance

The conversion runs at most three times per render and adds constant work.

### Verification

I verified a clean `review-head` at `36549bca3a63d581f7b68d08054a7813c1e6a499` before probing and after review. The range was `main...review-head` with base `ccb4bcb4c2b841d89b0e88303a97bf4604a5795f`.

Focused Node checks compared the base and head conversions in Paris, Kolkata, UTC and Los Angeles. Paris and Kolkata displayed September 16 after selection where the base displayed September 15. UTC preserved all dates. Los Angeles reproduced the initial value and bound shifts above.

The packet reports manual testing by the contributor and a PST reviewer. It provides no final build or suite result. The offline environment excluded the build, browser and Selenium suite. The diff adds no condition to invert, and the execution policy did not authorize testing a disposable checkout, so I skipped the inversion experiment.

### Verdict

**Request changes** — Preserve Python dates and bounds west of UTC and cover both timezone directions before merging.
