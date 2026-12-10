import type { Overwrite } from '../clone/packages/server/src/core/internals/utils';

type Equal<A, B> = (<T>() => T extends A ? 1 : 2) extends
  (<T>() => T extends B ? 1 : 2) ? true : false;
type Assert<T extends true> = T;

type PrimitivePassThrough = Assert<Equal<Overwrite<string, string>, string>>;
type PrimitiveNeverFallback = Assert<Equal<Overwrite<string, never>, string>>;
type ObjectNeverFallback = Assert<Equal<Overwrite<{ a: number }, never>, { a: number }>>;
