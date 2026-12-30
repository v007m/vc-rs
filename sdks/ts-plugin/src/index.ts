import type TS from 'typescript';
import { decorate } from './plugin.js';

/**
 * The tsserver plugin `@v007m/vibranium-ts-plugin` (D1868): tsserver calls it with its own
 * `typescript` module, which the plugin uses for everything; it never loads its own copy.
 */
function init(modules: { typescript: typeof TS }): TS.server.PluginModule {
  return { create: (info) => decorate(modules.typescript, info) };
}

export default init;
