import { initTRPC } from '../clone/packages/server/src';

const t = initTRPC.context<{ user: string }>().create();
const noop = t.middleware((opts) => opts.next());
t.procedure.use(noop).query(({ ctx }) => ctx.user);
t.procedure.use((opts) => opts.next()).query(({ ctx }) => ctx.user);

declare const condition: boolean;
const optionalContext = t.middleware((opts) =>
  opts.next({ ctx: condition ? { extra: 'value' } : undefined }),
);
t.procedure.use(optionalContext).query(({ ctx }) => ctx.user);

const nullContext = t.middleware((opts) => opts.next({ ctx: null }));
t.procedure.use(nullContext).query(({ ctx }) => ctx.user);

const falseContext = t.middleware((opts) =>
  opts.next({ ctx: condition && { extra: 'value' } }),
);
t.procedure.use(falseContext).query(({ ctx }) => ctx.user);
