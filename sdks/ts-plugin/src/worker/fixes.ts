import type TS from 'typescript';
import { type AnswerFix } from './answer.js';
import { callAtOffset } from './shown.js';

/** One change a quick fix makes to the code file. */
export interface LiteralEdit {
  readonly start: number;
  readonly length: number;
  readonly newText: string;
}

type Literal = TS.StringLiteral | TS.NoSubstitutionTemplateLiteral;

/**
 * The string literals a builder call writes as YAML scalars it can be sure of: its direct
 * arguments, and the property values of an object literal argument one level down. Keys, nested
 * objects, arrays and anything inside a function are left out, so a fix never rewrites a string
 * that merely has the same value (D1875).
 */
function literalsIn(ts: typeof TS, call: TS.CallExpression): Literal[] {
  const literal = (node: TS.Node): node is Literal =>
    ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node);
  return call.arguments.flatMap((argument) => {
    if (literal(argument)) return [argument];
    if (!ts.isObjectLiteralExpression(argument)) return [];
    return argument.properties.flatMap((property) =>
      ts.isPropertyAssignment(property) && literal(property.initializer)
        ? [property.initializer]
        : [],
    );
  });
}

/** `value` written between `quote`s, with what the quote form needs escaped. */
export function quoted(value: string, quote: string): string {
  let body = value
    .replaceAll('\\', '\\\\')
    .replaceAll(quote, `\\${quote}`)
    .replaceAll('\n', '\\n')
    .replaceAll('\r', '\\r')
    .replaceAll('\u2028', '\\u2028')
    .replaceAll('\u2029', '\\u2029');
  if (quote === '`') body = body.replaceAll('${', '\\${');
  return `${quote}${body}${quote}`;
}

/**
 * A certain fix as edits to the code file (D1875): only when every edit replaces a YAML string
 * whose value is exactly one of the call's sure literals (`literalsIn`) at `offset`, each literal
 * rewritten with its own quotes; `undefined` otherwise, and the fix stays text.
 */
export function literalFix(
  ts: typeof TS,
  file: TS.SourceFile,
  offset: number,
  fix: AnswerFix,
): LiteralEdit[] | undefined {
  const call = callAtOffset(ts, file, offset)?.call;
  if (!fix.certain || fix.edits.length === 0 || !call) return undefined;
  const literals = literalsIn(ts, call);
  const edits: LiteralEdit[] = [];
  for (const edit of fix.edits) {
    const matches = literals.filter((literal) => literal.text === edit.from);
    const [literal] = matches;
    if (matches.length !== 1 || !literal) return undefined;
    const start = literal.getStart(file);
    const quote = file.text.charAt(start);
    edits.push({ start, length: literal.end - start, newText: quoted(edit.to, quote) });
  }
  const starts = new Set(edits.map((edit) => edit.start));
  return starts.size === edits.length ? edits : undefined;
}
