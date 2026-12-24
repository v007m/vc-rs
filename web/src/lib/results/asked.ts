import { usdText } from './transcript.ts';

// A call's paraphrase notes (D1468, D1521): what each asking pipe got. The run view reads them
// from the wire's `Exchange.asked`, the HTML report from its data (html_data.rs); both are
// masked by the run before they arrive.

/** One note, as the wire and the report's data carry it; the cost is in USD. */
export type AskedNote = Readonly<{
  pipe: string;
  api: string;
  model?: string | null;
  variant: number;
  cached: boolean;
  cost?: number | null;
  rewritesHash: string;
}>;

/**
 * `paraphrase rewriters#mini · variant 2 · mini-1 · $0.0015 · rewrites 0123456789ab`, as the
 * TUI words a note (vc-model's `AskedNote::line`): the model when named, then `cached`, or the
 * cost when priced.
 */
export function askedText(note: AskedNote): string {
  const parts = [`${note.pipe} ${note.api}`, `variant ${note.variant}`];
  if (note.model) parts.push(note.model);
  if (note.cached) parts.push('cached');
  else if (note.cost !== undefined && note.cost !== null) parts.push(usdText(note.cost));
  parts.push(`rewrites ${note.rewritesHash}`);
  return parts.join(' · ');
}
