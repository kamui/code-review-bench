# tRPC context extension

On December 18, 2026, the owner admitted the [indexed context finding](last.md) as a pre-existing problem in Last Push. This decision covers a middleware adding a named field to a context with a string index signature. Its relationship to PE-j1, impact and review credit remain open.

## Owner answer

Option A was to admit the finding because the documented type-safety guarantee covers this use.

> A, admit it

## Evidence presented

The [context extension documentation](https://github.com/trpc/trpc/blob/7dc04a7e94654dfad6ef1289dfe01a0a206fff3b/www/docs/server/middlewares.md#L121-L123) describes adding and overriding context keys type-safely. Its example uses named fields. With a base context of `Record<string, unknown>`, strict TypeScript 5.1.3 reported TS2322 on both revisions when the resolver assigned the added field to a string. The named-field control compiled. The walkthrough used username to illustrate the tested foo property. The tests establish a compile-time failure only. The unsupported attempt to extend input is outside this decision.

## Review context

The initial request combined admission and grouping. The owner asked to consider one decision at a time. The original panel answers were saved and routed before the combined request, committed before the individual question and withheld from the owner.
