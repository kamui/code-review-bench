import { initTRPC } from '../clone/packages/server/src';
import { Overwrite } from '../clone/packages/server/src/core/internals/utils';
const t = initTRPC.context<{ user: { id: string } }>().create();
t.procedure.use(({ next }) => next({ ctx: undefined })).query(({ ctx }) => ctx.user.id);
t.procedure.use(({ next }) => next({ ctx: null })).query(({ ctx }) => ctx.user.id);
t.procedure.use(({ next }) => next({ ctx: Math.random() > 0.5 ? { extra: 'hello' } : undefined })).query(({ ctx }) => ctx.user.id);
type OldOverwrite<TType, TWith> = TType extends any
  ? TWith extends any
    ? { [K in keyof TType | keyof TWith]: K extends keyof TWith ? TWith[K] : K extends keyof TType ? TType[K] : never }
    : never
  : never;
declare const oldUndefined: OldOverwrite<{user: {id: string}}, undefined>;
const oldUndefinedValid: string = oldUndefined.user.id;
declare const newUndefined: Overwrite<{user: {id: string}}, undefined>;
const newUndefinedInvalid: string = newUndefined.user.id;
