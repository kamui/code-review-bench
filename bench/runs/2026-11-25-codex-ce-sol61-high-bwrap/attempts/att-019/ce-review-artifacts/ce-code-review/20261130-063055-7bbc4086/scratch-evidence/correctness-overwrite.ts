import { initTRPC, inferRouterInputs, inferRouterOutputs, experimental_standaloneMiddleware } from '../clone/packages/server/src';
import { z } from '../clone/node_modules/zod';
import { Overwrite } from '../clone/packages/server/src/core/internals/utils';
const t = initTRPC.create();
const reusable = t.middleware(({ next }) => next());
const standalone = experimental_standaloneMiddleware().create(({ next }) => next());
const router = t.router({
  object: t.procedure.input(z.object({ name: z.string() })).use(reusable).query(({ input }) => input.name),
  primitive: t.procedure.input(z.string()).use(reusable).query(({ input }) => input.toUpperCase()),
  standalone: t.procedure.input(z.object({ name: z.string() })).use(standalone).query(({ input }) => input.name),
  inline: t.procedure.input(z.string()).use(({ next }) => next()).query(({ input }) => input.toUpperCase()),
});
type Inputs = inferRouterInputs<typeof router>;
type Outputs = inferRouterOutputs<typeof router>;
let object: Inputs['object'] = { name: 'ok' };
let primitive: Inputs['primitive'] = 'ok';
let standaloneInput: Inputs['standalone'] = { name: 'ok' };
const checkObject: { name: string } = object;
const checkPrimitive: string = primitive;
const checkStandalone: { name: string } = standaloneInput;
const neverCheck: Overwrite<string, never> = 'hi';
const nullableContext = initTRPC.context<{user: {id: string}} | null>().create();
nullableContext.procedure.use(({next}) => next()).query(({ctx}) => { if (ctx) return ctx.user.id; });
