/**
 * The text of the code panel (§3.7, D1700): the api entry as YAML, and the `vc call` line.
 * cURL comes from the engine's ExplainApi, which never puts a credential in it.
 */

export type CodeKind = 'curl' | 'call' | 'yaml';

const RESERVED =
  /^(?:true|false|yes|no|on|off|null|~|[-+]?(?:\d[\d_]*(?:\.\d*)?|\.\d+)(?:e[-+]?\d+)?|0x[\da-f]+|\.inf|\.nan)$/i;

/** Whether `text` reads back as the same string written bare. */
function plain(text: string): boolean {
  if (text === '' || text.trim() !== text || RESERVED.test(text)) return false;
  return !/^[-?:,[\]{}#&*!|>'"%@`]/.test(text) && !/: |\s#|[\n\t]|:$/.test(text);
}

function scalar(value: unknown): string {
  if (typeof value === 'string') return plain(value) ? value : JSON.stringify(value);
  if (value === null || value === undefined) return 'null';
  return String(value);
}

function nested(value: unknown): boolean {
  if (Array.isArray(value)) return value.length > 0;
  return typeof value === 'object' && value !== null && Object.keys(value).length > 0;
}

function lines(value: unknown, pad: string): string[] {
  if (Array.isArray(value)) {
    return value.flatMap((item) => {
      if (!nested(item)) return [`${pad}- ${leaf(item)}`];
      const [first = '', ...rest] = lines(item, `${pad}  `);
      return [`${pad}- ${first.trimStart()}`, ...rest];
    });
  }
  return Object.entries(value as Record<string, unknown>).flatMap(([key, item]) =>
    nested(item)
      ? [`${pad}${scalar(key)}:`, ...lines(item, `${pad}  `)]
      : [`${pad}${scalar(key)}: ${leaf(item)}`],
  );
}

function leaf(value: unknown): string {
  if (Array.isArray(value)) return '[]';
  if (typeof value === 'object' && value !== null) return '{}';
  return scalar(value);
}

/** `node` (parsed JSON) as block YAML, keys in their order. */
export function yamlOf(node: unknown): string {
  return nested(node) ? `${lines(node, '').join('\n')}\n` : `${leaf(node)}\n`;
}

/** One shell word, single-quoted unless it is plainly safe. */
export function shellWord(word: string): string {
  return /^[\w@%+=:,./#-]+$/.test(word) ? word : `'${word.replaceAll("'", `'\\''`)}'`;
}

/** The `vc call` line for `api` with its call vars (`name=value`) and Send and keep. */
export function vcCallLine(api: string, vars: readonly string[], keep = false): string {
  const parts = ['vc call', shellWord(api), ...vars.map((v) => `--var ${shellWord(v)}`)];
  return [...parts, ...(keep ? ['--no-cleanup'] : [])].join(' ');
}
