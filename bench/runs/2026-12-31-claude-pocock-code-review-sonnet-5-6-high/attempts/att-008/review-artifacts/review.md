Review of `main...review-head` (one commit, `5226d416`). The spec is issue #5060.

## Standards

No hard violations of `docs/CONTRIBUTING.md` or `.github/pull_request_template.md`. Tests were added. Formatting and lint are left to tooling. This reader did not run the test suite, `tsc` or lint.

**1. Possible Duplicated Code** (judgement call, medium): `src/utils/body.ts:125-132` and `src/validator/validator.ts:115-121`

`parseFormData` now repeats the validator's sequence: `arrayBuffer()`, then `bufferToFormData(..., contentType)`, then store in `bodyCache.formData`. The hunk is `const formDataPromise = bufferToFormData(arrayBuffer, …)` … `request.bodyCache.formData = …`. The two copies already differ: the validator checks `bodyCache.formData` first and `parseBody` doesn't, and one stores the resolved value while the other stores a promise.

**Fix:** move "return the cached form data, or parse and cache it" into one helper or `HonoRequest` method and call it from both.

**2. Possible Feature Envy** (judgement call, low): `src/utils/body.ts:128-131`

The hunk is `if (request instanceof HonoRequest) { … request.bodyCache.formData = formDataPromise as unknown as FormData }`. A utility writes into the request's cache, and needs a double cast because `BodyCache` says `FormData` while a promise is stored. The cast hides that mismatch from the type checker.

**Fix:** let `HonoRequest` own the write, as in finding 1, and type the cache entry to allow a promise.

**3. Possible Duplicated Code** (judgement call, low): `src/utils/body.ts:101` and `:125`

`const headers = request instanceof HonoRequest ? request.raw.headers : request.headers` now appears twice in the same file.

**Fix:** pass `headers` or `contentType` into `parseFormData`.

**4. Possible Shotgun Surgery** (judgement call, low): `src/utils/body.ts:104`, `src/utils/buffer.ts:113`, `src/validator/validator.ts:24-26`

One rule, "media types are case-insensitive", is written three ways: `split(';')[0].trim().toLowerCase()`, `replace(/^[^;]+/, …toLowerCase())` and the `/i` regex flag. A later change to media type matching has to find all three.

**Fix:** a small shared media type helper for `body.ts` and `buffer.ts`. The validator regexes can reasonably stay as they are.

**5. Outside the standards scope, but important: a regression** (`src/utils/body.ts:126`)

`parseBody` no longer reuses form data that is already cached. Calling `await req.formData()` and then `await req.parseBody()` on a multipart request now throws `TypeError: Failed to parse body as FormData.` (reproduced on the head with a scratch script).

The likely cause is that `arrayBuffer()` re-serialises the cached `FormData` with a new boundary, while the `Content-Type` header still has the old one. This reader did not run the script on `main`; from reading the code, `main` called `request.formData()`, which returns the cached value.

**Fix:** check `bodyCache.formData` before reading the array buffer, as the validator does. The shared helper from finding 1 would cover this.

## Spec

The three suggested mixed-case cases now work, and the multipart boundary keeps its case. However, the change breaks `parseBody()` after `c.req.formData()`, including for ordinary lowercase content types.

### Implemented, but wrong

**1. `parseBody()` after `c.req.formData()` now returns corrupted data or throws** (`src/utils/body.ts:125-132`, high)

Spec: "Supported media type matching should be case-insensitive for the media type portion. Parameter values such as multipart boundaries should remain intact."

`parseFormData` now always calls `request.arrayBuffer()` instead of `request.formData()`. If only `bodyCache.formData` is populated, `HonoRequest.#cachedBody` re-serialises that `FormData` as multipart with a **new** boundary. The result is then parsed using the **original** `Content-Type`.

Verified by running `main` and head with lowercase types, calling `await c.req.formData()` and then `c.req.parseBody()`:

| Request type | `main` | head |
|---|---|---|
| urlencoded | `{"message":"hello"}` | a junk key made of the multipart text, returned with status 200 and no error |
| multipart | `{"message":"hello"}` | `TypeError: Failed to parse body as FormData.` |

This is a regression for requests that already worked, for example when middleware reads `formData()` and the handler then calls `parseBody()`. In the urlencoded case the data is silently wrong. The existing tests don't catch it.

**Fix:** when `request` is a `HonoRequest` and `bodyCache.formData` exists, await and convert that before touching `arrayBuffer()`, as `validator.ts:115-116` already does. Add a regression test for both content types. The fix has not been run.

### Missing or partial

**2. `methodOverride` still matches media types case-sensitively** (`src/middleware/method-override/index.ts:74` and `:92`, low)

Spec: "Supported media type matching should be case-insensitive for the media type portion."

Verified by running: with `Application/X-WWW-Form-Urlencoded` or `Multipart/Form-Data`, `_method=DELETE` is ignored and the POST handler runs. Lowercase urlencoded reaches the DELETE handler. Behaviour is the same on `main`.

The urlencoded branch relies on `parseBody()`, but its own `startsWith` guard stops mixed-case requests before they get there. The issue's title names only `parseBody` and `validator`, so this is adjacent rather than strictly required.

**Fix:** apply the same media type normalisation before both checks.

### Behaviour that wasn't asked for

**3. The body-reading path in `parseBody` was rewritten** (`src/utils/body.ts:125-132`, medium; this causes finding 1)

Spec: "Normalize or parse the media type portion before matching".

Besides fixing the guard, the diff replaces `request.formData()` with its own `arrayBuffer()`, `bufferToFormData` and cache write. This also forced removal of the `formData` mock in the `dot` test (`src/utils/body.test.ts`). It was not needed on Node 24, where native `formData()` already parsed both mixed-case urlencoded and multipart; Workers, Deno and Bun were not checked.

Side effect: `c.req.text()` followed by `parseBody()` threw on `main` and now works (verified). That is a useful fix, but outside this issue.

**Fix:** either keep the guard change and restore `request.formData()`, which gives up the `text()` improvement, or keep the rewrite and add the cache check from finding 1.

**4. Media type matching in `parseBody` is now exact rather than prefix-based** (`src/utils/body.ts:104-106`, low, by reading only)

Spec: "Supported media type matching should be case-insensitive".

A comma-joined duplicate header (`application/x-www-form-urlencoded, application/x-www-form-urlencoded`) passed the old `startsWith` guard but now returns `{}`. The stricter match is reasonable, but it wasn't requested.

**Fix:** accept it deliberately, or mention it in the PR description.

### Checked and fine

- Mixed-case urlencoded `parseBody` parses (run), and the added multipart test passes.
- The validator's `/i` flags cover `Application/JSON` and both form types, the added tests pass, and no parameter values are lowercased (by reading).
- `bufferToFormData` lowercases only the text before the first `;`.
- The CSRF check was already case-insensitive (by reading).
- The body, buffer, validator and method-override test files gave 117 passed, 1 skipped.

---

**Summary:** Standards has 5 items (0 hard violations, 4 judgement-call smells, 1 regression noted outside its scope), the worst being that regression (among the smells, the duplicated form-data caching logic); Spec has 4 findings, the worst being that `parseBody()` after `c.req.formData()` corrupts data or throws.
