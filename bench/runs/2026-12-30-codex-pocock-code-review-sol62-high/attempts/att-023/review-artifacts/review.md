## Standards

**Regression coverage gap** at `packages/integrations/vercel/src/serverless/entrypoint.ts:24–25`. `CONTRIBUTING.md:530` says “Always test business logic.” The PR reports a manual deployment check. Both focused test files passed offline. The ISR tests check generated configuration, and the path override tests exercise `_render`. Neither exercises the new ISR branch. Add a handler test that checks the rewritten ISR route and a case that verifies the authenticated middleware path takes precedence.

## Spec

**Path override extends to non-ISR requests** at `packages/integrations/vercel/src/serverless/entrypoint.ts:24–25`. The PR calls for changing the request path “when serving an ISR path.” The new branch checks only the header. `_render` and `_isr` share this handler. If Vercel forwards `x-vercel-isr: 1` on a non-ISR request, `x_astro_path` can change which route Astro matches. Platform header handling was unavailable for offline verification. Restrict the query-based rewrite to the internal `/_isr` path or an ISR-specific entrypoint.

**Summary** — Standards has 1 finding about missing regression coverage. Spec has 1 finding about path overrides on non-ISR requests.
