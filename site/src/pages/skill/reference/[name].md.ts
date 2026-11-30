import type { APIRoute, GetStaticPaths } from 'astro';
import { SKILL_REFERENCES, markdownResponse } from '~/lib/skill';

/** One page per `skills/vibranium/reference/<name>.md`, byte for byte. */
export const getStaticPaths = (() =>
  SKILL_REFERENCES.map(({ name, text }) => ({ params: { name }, props: { text } }))) satisfies GetStaticPaths;

export const GET: APIRoute = ({ props }) => markdownResponse(String(props.text));
