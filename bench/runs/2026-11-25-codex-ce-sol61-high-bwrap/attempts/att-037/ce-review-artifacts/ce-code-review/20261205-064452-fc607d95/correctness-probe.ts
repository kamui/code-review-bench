import { initTRPC } from '../../../../clone/packages/server/src/core/initTRPC';
const t = initTRPC.context<{ userId: string }>().create();
declare const enrich: boolean;
t.procedure.use(({ next }) => next({ctx: enrich ? { extra: 1 } : undefined})).query(({ctx}) => ctx.userId);
