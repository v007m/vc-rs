import skillRaw from '../../../skills/vibranium/SKILL.md?raw';
import agentsRaw from '../../../skills/vibranium/reference/agents.md?raw';
import authRaw from '../../../skills/vibranium/reference/auth.md?raw';
import cliRaw from '../../../skills/vibranium/reference/cli.md?raw';
import protocolsRaw from '../../../skills/vibranium/reference/protocols.md?raw';
import syntaxRaw from '../../../skills/vibranium/reference/syntax.md?raw';

/**
 * The agent skill in `skills/vibranium/`, the single source. `npx skills add` installs it from
 * the repo; the site also serves its files as they are at stable URLs, so an agent can be
 * pointed at one and a person can curl them into place.
 */
const SITE = (import.meta.env.SITE ?? '').replace(/\/$/, '');
const BASE = import.meta.env.BASE_URL.replace(/\/$/, '');

/** A reference file: its name (`syntax`), what it covers, and its bytes. */
export interface SkillReference {
  readonly name: string;
  readonly covers: string;
  readonly text: string;
}

/** The skill's reference files, in the order `SKILL.md` lists them. */
export const SKILL_REFERENCES: readonly SkillReference[] = [
  { name: 'syntax', covers: 'Every file format, with checked examples', text: syntaxRaw },
  { name: 'protocols', covers: 'GraphQL, gRPC, SSE and WebSocket apis', text: protocolsRaw },
  { name: 'auth', covers: 'Auth types, secrets and TLS', text: authRaw },
  { name: 'cli', covers: 'Every command, selectors, settings and CI', text: cliRaw },
  { name: 'agents', covers: 'MCP tools, the agents policy and JSON output', text: agentsRaw },
];

/** Each published file: its path on the site, its path in the skill folder, its bytes. */
export const SKILL_FILES: readonly { route: string; file: string; text: string }[] = [
  { route: 'skill.md', file: 'SKILL.md', text: skillRaw },
  ...SKILL_REFERENCES.map(({ name, text }) => ({
    route: `skill/reference/${name}.md`,
    file: `reference/${name}.md`,
    text,
  })),
];

/** The site path of a published skill file (`/vc-rs/skill.md`). */
export const skillPath = (route: string): string => `${BASE}/${route}`;

/** The absolute URL of a published skill file. */
export const skillUrl = (route: string): string => `${SITE}${skillPath(route)}`;

/** The URL to point an agent at. */
export const SKILL_URL = skillUrl('skill.md');

/** Where the skill lives in the repo, which `npx skills add` reads. */
export const SKILL_REPO = 'v007m/vc-rs';

/** The `npx skills` install: asks which agents and where, then copies the folder. */
export const SKILL_NPX = `npx skills add ${SKILL_REPO} --skill vibranium`;

/** Where Claude Code looks for a user skill. */
export const SKILL_DIR = '~/.claude/skills/vibranium';

/** One curl that writes every file into a skill folder, creating it. */
export const skillInstall = (dir: string): string =>
  [
    'curl -fsSL --create-dirs',
    ...SKILL_FILES.map(({ route, file }) => `-o ${dir}/${file} ${skillUrl(route)}`),
  ].join(' ');

/** The install for every project without Node: the user skill folder. */
export const SKILL_INSTALL = skillInstall(SKILL_DIR);

/** What to tell an agent that fetches URLs. */
export const SKILL_PROMPT = `Read ${SKILL_URL} and follow it to write and run Vibranium tests in this project.`;

/** A markdown response, as the raw file is. */
export function markdownResponse(text: string): Response {
  return new Response(text, { headers: { 'Content-Type': 'text/markdown; charset=utf-8' } });
}
