## Review: fix Vercel ISR path rewrite

### Finding

**Required:** Add a handler-level regression test for ISR path restoration (lines 24–25). The existing ISR tests only inspect generated configuration, and the path-override tests exercise requests without `x-vercel-isr`. Consequently, removing or inverting this new branch would leave those tests green while ISR requests return to the reported 404 behavior. Call the built ISR handler with `x-vercel-isr: 1` and `x_astro_path` set to a real page, and assert the page is rendered; also cover a request without the ISR marker so the trust boundary stays explicit.

### Assessment

The change restores the original route from the ISR query parameter before Astro matches it. The missing behavioral test is a coverage gap in this fix; the original ISR 404 predates the change. Readability and architecture are otherwise proportionate to the change, and I found no performance issue. The safety of trusting `x-vercel-isr` at the platform boundary could not be established offline because Vercel's routing and header handling are unavailable.

### Verification

Reviewed clean ref `review-head` at `71ae513388df11d7dad6b1e0077c402ad03d0d62`; `git status --short` was empty before and after testing. The focused `isr.test.js` and `path-override-security.test.js` suites passed, including their fixture builds. A separate full build was not run. The author reports manual deployment testing; Vercel itself was unavailable for independent verification.

The condition inversion experiment was not performed: the task does not explicitly permit testing a disposable copy in the private work directory, and the checkout must not be modified.

### Verdict

**Request changes** — add the regression test before merging.
