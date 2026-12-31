## Standards

No documented-standard breaches found. The only applicable source, `bokehjs/CONTRIBUTING.md`, points to an external guide and states no concrete rule applicable to these hunks.

- **Judgement call — Duplicated Code** in `tests/integration/widgets/test_datepicker.py:42`, `:53`, and `:78`: each test repeats the same `DatePicker(title='Select date', value=datetime(2019, 9, 20), min_date=datetime(2019, 9, 1), max_date=datetime.utcnow(), css_classes=["foo"])` construction. A helper or fixture could hold the shared setup. This is a baseline smell, not a hard violation.

## Spec

- **P2 — `bokehjs/src/lib/models/widgets/date_picker.ts:83`:** Subtracting the timezone offset can move a UTC-midnight model value into the previous UTC day for users west of UTC. For example, Sep 20 at 00:00 UTC in UTC−7 becomes Sep 19 at 17:00 UTC, so the following ISO-date formatting displays Sep 19. The issue says: “the underlying value responds well but the displayed value corresponds to the selected day - 1 day.” Preserve the intended calendar date when normalizing the timestamp, and cover both UTC+ and UTC− behavior in integration tests.

Summary: Standards — 1 finding (worst: judgement-call Duplicated Code); Spec — 1 finding (worst: P2 timezone regression).
