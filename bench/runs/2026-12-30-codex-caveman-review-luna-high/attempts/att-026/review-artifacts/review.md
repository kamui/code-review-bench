entrypoint.ts:L25: 🔴 bug: ISR renders retain the internal `x_astro_path` query parameter, which Astro routes then see as part of the original URL. Delete it after extracting the path.
