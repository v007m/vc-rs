import { createRequire, syncBuiltinESMExports } from 'node:module';
import { type CallSite, parseFrame } from '../builders/site.js';

const require = createRequire(import.meta.url);

/** A call whose value looks random or time-based, made while the tests load (D341). */
export interface FrozenValue {
  /** What was called, as written: `Date.now()`, `Math.random()`, `randomUUID()`, `new Date()`. */
  readonly call: string;
  /** The first frame in the project's own code that led to it. */
  readonly site: CallSite;
}

type Patch = readonly [target: object, key: string, call: string];

/** The first stack frame `keep` accepts. */
function siteOf(keep: (site: CallSite) => boolean): CallSite | undefined {
  const limit = Error.stackTraceLimit;
  Error.stackTraceLimit = 64;
  const stack = new Error().stack ?? '';
  Error.stackTraceLimit = limit;
  for (const line of stack.split('\n').slice(1)) {
    const site = parseFrame(line);
    if (site && keep(site)) return site;
  }
  return undefined;
}

/** `Date`, noting each `new Date()` with no argument and each `Date()`. */
function watchedDate(note: (call: string) => void): DateConstructor {
  return new Proxy(Date, {
    construct(target, args, newTarget) {
      if (args.length === 0) note('new Date()');
      return Reflect.construct(target, args, newTarget) as object;
    },
    apply(target, self, args) {
      note('Date()');
      return Reflect.apply(target, self, args) as string;
    },
  });
}

/** Swaps each patched function for one that notes its call; gives what puts them back. */
function install(patches: readonly Patch[], note: (call: string) => void): () => void {
  const saved = patches.map(([target, key]) => Object.getOwnPropertyDescriptor(target, key));
  for (const [target, key, call] of patches) {
    const original = (target as Record<string, (...args: unknown[]) => unknown>)[key];
    if (typeof original !== 'function') continue;
    Object.defineProperty(target, key, {
      configurable: true,
      writable: true,
      value: function (this: unknown, ...args: unknown[]) {
        note(call);
        return original.apply(this, args);
      },
    });
  }
  syncBuiltinESMExports();
  return () => {
    patches.forEach(([target, key], index) => {
      const descriptor = saved[index];
      if (descriptor) Object.defineProperty(target, key, descriptor);
      else Reflect.deleteProperty(target, key);
    });
    syncBuiltinESMExports();
  };
}

/**
 * Runs `load` while noting each call to `Date.now`, `Math.random`, `randomUUID` or `new Date()`
 * that a frame `keep` accepts led to, once per call site: a value the build freezes (D341).
 */
export async function watchFrozen<T>(
  keep: (site: CallSite) => boolean,
  load: () => Promise<T>,
): Promise<{ readonly value: T; readonly frozen: readonly FrozenValue[] }> {
  const frozen = new Map<string, FrozenValue>();
  const note = (call: string): void => {
    const site = siteOf(keep);
    const key = site && `${call} ${site.file}:${site.line}:${site.column}`;
    if (site && key && !frozen.has(key)) frozen.set(key, { call, site });
  };
  const patches: Patch[] = [
    [Date, 'now', 'Date.now()'],
    [Math, 'random', 'Math.random()'],
    [globalThis.crypto, 'randomUUID', 'crypto.randomUUID()'],
    [require('node:crypto') as object, 'randomUUID', 'randomUUID()'],
  ];
  const restore = install(patches, note);
  const date = globalThis.Date;
  globalThis.Date = watchedDate(note);
  try {
    return { value: await load(), frozen: [...frozen.values()] };
  } finally {
    globalThis.Date = date;
    restore();
  }
}
