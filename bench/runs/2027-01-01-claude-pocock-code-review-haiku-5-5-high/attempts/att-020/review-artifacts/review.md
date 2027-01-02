# Code review: `main...review-head`

Fixed point: `main` (`ccb4bcb4c`). Range `main...review-head`: 5 commits, 2 files (`+104 / -2`). Spec source: originating issue bokeh/bokeh#9129 (issue body as included in the packet; issue comments not used).

## Standards

Documented standards read: `.github/CONTRIBUTING.md`, `bokehjs/CONTRIBUTING.md`, `sphinx/source/docs/contribute.rst`, `.github/PULL_REQUEST_TEMPLATE.md`. Tooling (tslint, eslint, flake8) skipped.

1. **`bokehjs/src/lib/models/widgets/date_picker.ts`:79**: hard violation (minor, style). Standard: `.github/CONTRIBUTING.md`: "**DO** match the existing coding style." The new comment `//Get the UTC offset ...` has no space after `//`; the same file uses `// adjust left/top origin` and `// Always use toDateString()!`. Line 81 also has a typo, "local systems's".

2. **`tests/integration/widgets/test_datepicker.py`:43, 53, 78, 58-62, 86-90**: judgement call, baseline smell Duplicated Code (with a Data Clumps element). The `DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=..., max_date=..., css_classes=["foo"])` construction appears three times, and the click sequence on `.foo input` followed by `button[data-pika-day="16"]` appears twice. No documented standard covers this, and sibling tests repeat such setup. Low severity. A module-level factory or small helper would remove it.

3. **`tests/integration/widgets/test_datepicker.py`:95-98**: judgement call, baseline smell Mysterious Name. `d0` and `d1` hold the date before and after selection; names such as `before` and `after` would say so. Nit.

4. **`bokehjs/src/lib/models/widgets/date_picker.ts`:78** (`_unlocal_date`, body changed at lines 82-83): judgement call, baseline smell Mysterious Name. The name predates this change, but the edited body now mutates its argument in place (`date.setTime(...)`), which neither the name nor the signature says, and the name does not reveal the UTC-to-local-midnight conversion. Nit. Pre-existing name; the change makes it worse.

Checked, no finding: tests were added and follow the conventions of sibling files in `tests/integration/widgets/`. Baseline smells not found: Repeated Switches, Shotgun Surgery, Divergent Change, Speculative Generality, Middle Man, Refused Bequest, Feature Envy, Primitive Obsession, Message Chains.

**Standards summary:** 4 findings (1 hard violation, 3 judgement calls). Worst within axis: #1 (the only hard violation, minor style).

## Spec

1. **`bokehjs/src/lib/models/widgets/date_picker.ts`:82-83**: category (c), implemented but wrong. Regression for UTC- users with Python-supplied dates. Spec: "the displayed value corresponds to the selected day - 1 day." The head code treats every input as local midnight. Python dates are serialized as UTC-midnight instants (`bokeh/util/serialization.py`, `convert_datetime_type`: `obj.replace(tzinfo=None) - DT_EPOCH`), so in America/New_York the head shifts `2019-09-20T00:00Z` to `2019-09-19T20:00Z` and displays Sep 19, where main displays Sep 20. The reader's scratch run in node with `TZ=America/New_York` confirmed this (main 2019-09-20 vs head 2019-09-19 for `datetime(2019,9,20)`; 2019-07-30 becomes 2019-07-29). This is the spec's off-by-one symptom, now on initial render and server updates, and it also shifts `min_date`/`max_date` (lines 70-71 use the same function). Severity: important. I checked the arithmetic by reading: `getTimezoneOffset()` is +240 for New York, and the Python serialization path is as quoted.

2. **`tests/integration/widgets/test_datepicker.py`:97**: category (a), partial. PR checkbox: "[ ] tests added / passed". The round-trip test reads `results['data']['val'][1]/1000` as a numeric millisecond value, but the client sends `model.value = date.toDateString()` (`date_picker.ts` line 95), which is a string. The assertion looks likely to fail. Unverified: the selenium suite cannot be run here.

3. **`tests/integration/widgets/test_datepicker.py`:42-50, 72-98**: category (b), scope creep. Low severity. `test_basic` checks the label text and the `.foo` CSS class, which are not the displayed or selected date. The `Plot`/`CustomAction`/`Circle` scaffolding goes beyond the displayed-value symptom, though it is test setup rather than product behaviour. No scope creep appears in `date_picker.ts` beyond the `_unlocal_date` change.

Checked, no finding: the displayed-value symptom is fixed for UTC+. With `TZ=Europe/Paris` and `TZ=Pacific/Auckland`, the client string "Tue Jul 30 2019" now displays 2019-07-30 (main: 2019-07-29). The reported value is unchanged because `_on_select` is untouched, which matches "the underlying value responds well". Category (a), missing requirements: none in the code.

**Spec summary:** 3 findings (1 × (c), 1 × (a), 1 × (b)). Worst within axis: #1 (UTC- regression, important).
