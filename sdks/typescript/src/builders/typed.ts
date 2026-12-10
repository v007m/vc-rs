import { CallAction, call } from './actions.js';
import { type BodyPath } from './checks.js';
import { type ValueMap } from './request.js';
import { type Template } from './values.js';

/** A body path of a typed api, with or without the leading `$.`. */
export type TypedPath<Paths extends string> =
  Paths | (Paths extends `$.${infer Rest}` ? Rest : never);

/** A var's value: its declared type, or a template or body path that gives one at run time. */
export type VarValue<T> = T | Template | BodyPath;

/** An api's vars as `vc sdk generate` types them, each also taking a template. */
export type TypedVars<Vars> = { readonly [K in keyof Vars]: VarValue<Vars[K]> };

/** What a typed call saves: a body path its response has, a template, or a plain value. */
export type SaveValue<Paths extends string> =
  BodyPath<TypedPath<Paths>> | Template | string | number | boolean | null;

/** A `call(…)` of a typed api: `save` takes only the paths its response schema has. */
export class TypedCall<Paths extends string = string> extends CallAction {
  /** Values to keep from the response: `save({userId: body('$.id')})`, with a known path. */
  override save(values: { readonly [name: string]: SaveValue<Paths> }): this {
    return super.save(values as ValueMap);
  }
}

/** The arguments of a typed api: none needed when every var is optional. */
type CallArgs<Vars> = object extends Vars ? [vars?: TypedVars<Vars>] : [vars: TypedVars<Vars>];

/** One api of `vc.gen.ts`: call it for a `call(…)` action, or read its `id`. */
export interface TypedApi<Vars, Paths extends string = string> {
  (...args: CallArgs<Vars>): TypedCall<Paths>;
  /** The full api ID, `file#api`. */
  readonly id: string;
}

/**
 * An api with typed vars and response paths, as `vc sdk generate --lang ts` writes it (D337,
 * D1077): `typedApi<{email: string}, '$.id'>('users#createUser')`.
 */
export function typedApi<Vars = Record<string, unknown>, Paths extends string = string>(
  id: string,
): TypedApi<Vars, Paths> {
  const make = (...args: CallArgs<Vars>): TypedCall<Paths> => {
    const base = call(id, args[0] as ValueMap | undefined);
    return new TypedCall<Paths>(base.written, base.site);
  };
  return Object.assign(make, { id }) as TypedApi<Vars, Paths>;
}

/**
 * The project's hook functions by name, as `vc sdk generate` writes them (D340, D1077):
 * `hook('checkTotal')` is the `/hooks/checks.ts#checkTotal` reference that `fn`, `custom`,
 * `beforeRequest` and `afterResponse` take.
 */
export function hooks<const M extends Readonly<Record<string, string>>>(
  names: M,
): <K extends keyof M & string>(name: K) => M[K] {
  return (name) => {
    const ref = names[name];
    if (ref === undefined) throw new TypeError(`no hook is named ${name}`);
    return ref;
  };
}
