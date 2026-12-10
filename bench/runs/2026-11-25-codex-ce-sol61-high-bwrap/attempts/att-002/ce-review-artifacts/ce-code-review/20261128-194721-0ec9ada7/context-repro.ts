import { initTRPC } from '@trpc/server';
const t = initTRPC.context<{ user: string }>().create();
const maybePatch = undefined as { extra: number } | undefined;
t.procedure.use(({ next }) => next({ ctx: maybePatch })).query(({ ctx }) => ctx.user);
t.procedure.use(({ next }) => next({ ctx: undefined })).query(({ ctx }) => ctx.user);
