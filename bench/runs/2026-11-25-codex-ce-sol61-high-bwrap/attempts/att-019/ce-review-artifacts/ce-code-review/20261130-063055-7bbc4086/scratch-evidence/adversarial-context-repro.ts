import { initTRPC } from '../clone/packages/server/src';

const t = initTRPC.context<{ userId: string }>().create();
declare const addTrace: boolean;

const withOptionalTrace = t.middleware(({ next }) =>
  next({ ctx: addTrace ? { traceId: 'trace' } : undefined }),
);

t.procedure.use(withOptionalTrace).query(({ ctx }) => ctx.userId);

t.procedure
  .use(({ next }) => next({ ctx: undefined }))
  .query(({ ctx }) => ctx.userId);

type OldOverwrite<TType, TWith> = TType extends any
  ? TWith extends any
    ? { [K in keyof TType | keyof TWith]: K extends keyof TWith ? TWith[K] : K extends keyof TType ? TType[K] : never }
    : never
  : never;
type OldOptional = OldOverwrite<{ userId: string }, { traceId: string } | undefined>;
declare const oldContext: OldOptional;
oldContext.userId;
