import type { Row } from './apiForm.ts';
import { urlParts } from './wire.ts';

/**
 * A scratch request's body modes (§3.4, D1692). Multipart and Binary need `$file` and `$base64`,
 * which an ad hoc body refuses, so they wait until the request is saved.
 */
export type ScratchBodyMode = 'none' | 'json' | 'text' | 'form' | 'graphql';

export type ScratchBody = Readonly<{
  mode: ScratchBodyMode;
  text: string;
  form: readonly Row[];
  query: string;
  variables: string;
}>;

/** What the body sends: its text and content type, or why it cannot be sent. */
export type SentBody = Readonly<{ body?: string; contentType?: string; problem?: string }>;

/** `text` URL-encoded around its `${…}` templates, which the engine fills first. */
function encoded(text: string): string {
  return urlParts(text)
    .map((part) => (part.name === undefined ? encodeURIComponent(part.text) : part.text))
    .join('');
}

function formBody(rows: readonly Row[]): string {
  return rows
    .filter((row) => row.on && row.name.trim() !== '')
    .map((row) => `${encoded(row.name.trim())}=${encoded(row.value)}`)
    .join('&');
}

function graphqlBody(query: string, variables: string): SentBody {
  const contentType = 'application/json';
  if (variables.trim() === '') return { body: JSON.stringify({ query }), contentType };
  try {
    const parsed: unknown = JSON.parse(variables);
    return { body: JSON.stringify({ query, variables: parsed }), contentType };
  } catch {
    return { problem: 'The GraphQL variables are not JSON.' };
  }
}

/** The body `body` sends in its mode. */
export function sentBody(body: ScratchBody): SentBody {
  switch (body.mode) {
    case 'none':
      return {};
    case 'text':
      return body.text === '' ? {} : { body: body.text };
    case 'json':
      return body.text === '' ? {} : { body: body.text, contentType: 'application/json' };
    case 'form':
      return { body: formBody(body.form), contentType: 'application/x-www-form-urlencoded' };
    default:
      return graphqlBody(body.query, body.variables);
  }
}

/** The names of the `${var.NAME}` templates in `texts`, each once, in order. */
export function usedVars(texts: readonly string[]): string[] {
  const names = texts.flatMap((text) => urlParts(text).map((part) => part.name ?? ''));
  return [...new Set(names.filter((name) => name.startsWith('var.')).map((name) => name.slice(4)))];
}
