## Standards

No documented-standard violations or material code smells found. The patch changeset satisfies the requirement in `CONTRIBUTING.md:232`.

## Spec

No missing requirements, scope creep, or implementation errors found. For requests marked `x-vercel-isr: 1` without a valid middleware secret, the handler restores the pathname from `x_astro_path` before Astro matches the route. This matches the adapter’s generated ISR rewrite.

Both focused test files passed. They cover deployment configuration and path overrides on `_render`. Neither exercises the restored ISR path through the handler. The PR reports a successful manual deployment test. Vercel’s handling of the ISR header could not be verified offline.

**Summary** — Standards: 0 findings. Spec: 0 findings.
