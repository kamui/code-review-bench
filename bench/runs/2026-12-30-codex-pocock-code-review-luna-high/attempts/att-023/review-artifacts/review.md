## Standards

No findings.

## Spec

- **Potential scope/security issue — `packages/integrations/vercel/src/serverless/entrypoint.ts:24-25`**: The PR says the change should prevent ISR routes from returning 404 by rewriting the request path for ISR requests. The new branch trusts the `x_astro_path` query parameter whenever `x-vercel-isr: 1` is present, without the middleware secret required for the existing `x-astro-path` override. The repository already has a test asserting that an untrusted `x_astro_path` query is ignored. If a caller can supply or preserve `x-vercel-isr: 1` when invoking the serverless function, they can steer route matching to another Astro route. The offline review cannot establish whether Vercel authenticates or strips this header. Confirm that platform guarantee or authenticate the ISR override before using the query value. **Severity: P2 (conditional).**

Summary: Standards: 0 findings (none). Spec: 1 finding (conditional path-override trust issue, P2).
