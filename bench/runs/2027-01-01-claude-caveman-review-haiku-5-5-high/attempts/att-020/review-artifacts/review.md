bokehjs/src/lib/models/widgets/date_picker.ts:L82-85: 🔴 bug: offset shift applies to all `_unlocal_date` inputs. Initial/server `value`, `min_date`, `max_date` arrive as UTC-midnight ms, so UTC-negative zones go back a day (TZ=America/Los_Angeles: 2019-09-20 shows 2019-09-19; same for America/New_York). Only the post-select string (local midnight) needs shifting. Fix: numeric input → keep original `toISOString` branch; string input → local `getFullYear/getMonth/getDate`, no offset math.

bokehjs/src/lib/models/widgets/date_picker.ts:L83: 🟡 risk: `date.setTime(...)` mutates caller's `Date`. Safe only because callers pass fresh `new Date(...)`. Fix: `const shifted = new Date(date.getTime() - timeOffsetInMS)`.

bokehjs/src/lib/models/widgets/date_picker.ts:L79-81: 🔵 nit: `//Get` needs space; "systems's" typo; `getTimezoneOffset()` returns minutes behind UTC (sign inverted vs "UTC offset" wording). Fix comment wording.

tests/integration/widgets/test_datepicker.py:L52-68: 🟡 risk: no check of initial displayed value, only post-select path. Would not catch the regression above (post-select path is correct either way). Fix: assert `.bk-input` value == 'Fri Sep 20 2019' before clicking day; run suite with `TZ=America/Los_Angeles`.

PR body: ❓ q: `tests added / passed` and release-entry boxes left unchecked though integration test added. Intended?
