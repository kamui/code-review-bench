import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const base = process.argv[2];
async function load(fixture, fn) {
  const dir = path.join(base, fixture, '.vercel/output/functions', fn + '.func');
  const { handler } = JSON.parse(readFileSync(path.join(dir, '.vc-config.json')));
  return (await import(pathToFileURL(path.join(dir, handler)))).default;
}
async function hit(label, f, url, headers) {
  const r = await f.fetch(new Request('https://example.com' + url, { headers }));
  const body = (await r.text()).replace(/\s+/g, ' ').slice(0, 120);
  console.log(label, '|', url, JSON.stringify(headers ?? {}), '->', r.status, body);
}
const render = await load('serverless-with-dynamic-routes', '_render');
await hit('_render no header', render, '/api/public?x_astro_path=/api/private');
await hit('_render spoofed', render, '/api/public?x_astro_path=/api/private', { 'x-vercel-isr': '1' });
const isr = await load('isr', '_isr');
await hit('_isr rewrite ISR page', isr, '/_isr?x_astro_path=/one', { 'x-vercel-isr': '1' });
await hit('_isr no header', isr, '/_isr?x_astro_path=/one');
await hit('_isr excluded page', isr, '/_isr?x_astro_path=/two', { 'x-vercel-isr': '1' });
