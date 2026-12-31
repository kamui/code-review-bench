## Standards

**Missing ISR routing regression test** — [packages/integrations/vercel/src/serverless/entrypoint.ts:24](packages/integrations/vercel/src/serverless/entrypoint.ts#L24)

[CONTRIBUTING.md:530](CONTRIBUTING.md#L530) says “Always test business logic.” The new branch decides when a query parameter can override the request path. The ISR tests check generated configuration, and the path override tests omit the ISR header. Both suites would pass if the handler matched `/_isr` and returned a 404 for `/one`.

Call the generated `_isr` handler with `/_isr?x_astro_path=/one` and `x-vercel-isr: 1`. Assert a 200 response and content from `/one`.

## Spec

No findings. The handler restores the pathname from `x_astro_path` before `app.match()` for requests marked `x-vercel-isr: 1`. This matches the adapter’s generated ISR routes. Both focused test suites passed offline. Vercel’s delivery of the header and the deployed response remain unverified.

**Standards** — 1 finding, missing ISR routing regression test. **Spec** — 0 findings.
