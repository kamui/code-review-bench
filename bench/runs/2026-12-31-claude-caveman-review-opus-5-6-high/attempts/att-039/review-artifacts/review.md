`packages/integrations/vercel/src/serverless/entrypoint.ts`:L24-26: 🔴 bug (security): `x-vercel-isr: 1` is a plain, guessable request header, not proof that the request came through the ISR route. This reopens the path override that #15959 closed (CWE-290, authentication bypass by spoofing).

The branch is compiled into every function, including `_render`, and into projects that never enable `isr`. I called the built handlers in-process:

- `_render`: `GET /api/public?x_astro_path=/api/private` with `x-vercel-isr: 1` returns `{"id":"private"}`. Without the header, the existing security test gets `public`. With `middlewareMode: 'edge'`, a direct `/_render?x_astro_path=/admin` plus this header would render `/admin` without running the edge middleware. Path-based firewall rules would also see the wrong path.
- `_isr`: `/_isr?x_astro_path=/two` with the header renders `/two`, although the fixture lists it in `isr.exclude`. If `/_isr` is publicly routable, Vercel sets the header itself, so nothing needs spoofing. An excluded page would then skip edge middleware and could be cached.

Not checked: whether Vercel strips a client-sent `x-vercel-isr`, or exposes `/_isr` directly. Neither is guaranteed anywhere in this repo.

Fix: authenticate the override instead of trusting the header. Add a build-time secret to the `ISR_PATH` dest query in `src/index.ts`, require it here before reading `ASTRO_PATH_PARAM`, and delete it from `url` before rendering. The secret stays in the route config, so neither a direct `/_isr` nor a direct `/_render` request can forge it.

`packages/integrations/vercel/src/serverless/entrypoint.ts`:L29-33: 🟡 risk: ISR requests now reach this `new Request()`, which passes a stream `body` without `duplex`. `POST` with a body to `_isr` throws `RequestInit: duplex option is required when sending a body` (reproduced in-process on Node 24), so form posts/API routes under `isr` crash if Vercel forwards them. Add `duplex: 'half'`, or use `new Request(url, request)`.

`packages/integrations/vercel/src/serverless/entrypoint.ts`:L24-26: 🟡 risk: no test for the new branch, and #15959 broke ISR for the same reason: `isr.test.js` only checks generated config. `path-override-security.test.js` still passes because it never sends `x-vercel-isr`. Load `_isr.func` and assert `/_isr?x_astro_path=/one` renders "One"; add a `_render` case with a spoofed `x-vercel-isr: 1` that must still return `public`.
