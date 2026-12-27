import { ConnectError, type Client } from '@connectrpc/connect';
import { createContext } from 'svelte';
import {
  DefinitionKind,
  Severity,
  Shell,
  type EngineService,
  type GetProjectResponse,
} from '#lib/gen/vibranium/engine/v1/engine_pb.ts';

/** What `GetProject` says about the profiles. */
type ProjectFacts = Pick<GetProjectResponse, 'defaultProfile' | 'profiles' | 'activeProfiles'>;

/** The part of the engine the shell's status line and env pill read, so tests can pass a fake. */
export type ProjectClient = Pick<
  Client<typeof EngineService>,
  'getProject' | 'check' | 'listDefinitions'
>;

/** What `vc check` found over the whole project. */
export type CheckSummary = Readonly<{ errors: number; warnings: number; files: number }>;

/**
 * The project facts the shell shows on every screen: vc's version and the session's profiles (the
 * env pill), and the last whole-project `vc check` (the status line). Each loads once; a failure
 * leaves its part blank with the reason, and the screens keep working.
 */
export class ProjectStatus {
  name: string | undefined = $state();
  version: string | undefined = $state();
  profile: string | undefined = $state();
  /** The profile the config marks `default: true`, if any. */
  defaultProfile: string | undefined = $state();
  /** Profiles stacked over `profile`, later ones winning (`--profile dev,eu`, D1699, D1729). */
  layers: readonly string[] = $state.raw([]);
  /** Every profile the config names, in its order (the Run dialog's picker, D633). */
  profiles: readonly string[] = $state.raw([]);
  check: CheckSummary | undefined = $state();
  /** Whether the folder `vc ui` serves has a `vibranium.config.yaml`; unknown until it loads (D716). */
  configured: boolean | undefined = $state();
  /** Whether the root is the Scratch Pad (D1681, D1683): the Client works, test views need a project. */
  scratchpad = $state(false);
  /** Where the page runs: the desktop app can show its own pickers; a browser tab shows commands. */
  shell: ShellKind = $state('browser');
  /** The desktop's recent projects, newest first; `RequestShell` names one by its index. */
  recent: readonly RecentProject[] = $state.raw([]);
  error: string | undefined = $state();
  /** The project's files, for the palette's Open; read when the palette first asks. */
  files: readonly string[] = $state.raw([]);
  readonly #client: ProjectClient;

  constructor(client: ProjectClient) {
    this.#client = client;
  }

  /** Loads the project and checks it; resolves when both have settled. */
  async load(): Promise<void> {
    await Promise.all([this.#project(), this.#check()]);
  }

  /** The profiles the Client sends under: the main one, then its layers. */
  get active(): string[] {
    return this.profile ? [this.profile, ...this.layers] : [];
  }

  /** Makes `profile` the session's profile: the env pill and the Run dialog's default. */
  useProfile(profile: string): void {
    if (!this.profiles.includes(profile)) return;
    this.profile = profile;
    this.removeLayer(profile);
  }

  /** Stacks `profile` on top, unless it is unknown or already active. */
  addLayer(profile: string): void {
    if (this.profiles.includes(profile) && !this.active.includes(profile))
      this.layers = [...this.layers, profile];
  }

  removeLayer(profile: string): void {
    this.layers = this.layers.filter((layer) => layer !== profile);
  }

  /** Reads the project's file paths; a failure leaves the list as it was. */
  async listFiles(): Promise<void> {
    try {
      const { definitions } = await this.#client.listDefinitions({ kind: DefinitionKind.FILES });
      this.files = definitions.map((d) => d.path).sort();
    } catch {
      // The palette lists screens and actions without the files.
    }
  }

  async #project(): Promise<void> {
    try {
      const got = await this.#client.getProject({});
      const { name, vcVersion } = got;
      this.configured = got.configured;
      this.scratchpad = got.scratchpad;
      this.shell = got.shell === Shell.DESKTOP ? 'desktop' : 'browser';
      this.recent = got.recent.map(({ name, path }) => ({ name, path }));
      this.name = name;
      this.version = vcVersion;
      this.#profiles(got);
    } catch (error) {
      this.error = ConnectError.from(error).rawMessage;
    }
  }

  /**
   * The profiles from `got` (D1729). The first load starts on the ones `vc ui --profile` named,
   * else the config's default, else its first. A reload keeps the picked profile and layers
   * that still exist, so a rename falls back to the default rather than sending an unknown one.
   */
  #profiles(got: ProjectFacts): void {
    const { defaultProfile, profiles, activeProfiles } = got;
    const known = (name: string | undefined) =>
      name && profiles.includes(name) ? name : undefined;
    const [launched, ...launchedLayers] = activeProfiles;
    const layers = this.profile === undefined ? launchedLayers : this.layers;
    this.profile = known(this.profile) ?? known(launched) ?? defaultProfile ?? profiles[0];
    this.layers = layers.filter((layer) => profiles.includes(layer) && layer !== this.profile);
    this.defaultProfile = defaultProfile;
    this.profiles = profiles;
  }

  async #check(): Promise<void> {
    try {
      const { diagnostics, checked } = await this.#client.check({});
      const count = (severity: Severity) =>
        diagnostics.filter((d) => d.severity === severity).length;
      this.check = {
        errors: count(Severity.ERROR),
        warnings: count(Severity.WARNING),
        files: checked,
      };
    } catch (error) {
      this.error = ConnectError.from(error).rawMessage;
    }
  }
}

/** Where the page runs (D1683). */
export type ShellKind = 'browser' | 'desktop';

/** A recent project as the desktop lists it; `path` is for display only. */
export type RecentProject = Readonly<{ name: string; path: string }>;

/**
 * What a view shows in place of itself, if anything: Get started in a folder with no config
 * (D716, D731), or "Tests need a project" in the Scratch Pad (D1686). The Client and this
 * browser's settings need neither.
 */
export function setupView(
  status: Pick<ProjectStatus, 'configured' | 'scratchpad'>,
  pathname: string,
): 'onboarding' | 'needs-project' | undefined {
  if (!needsProject(pathname)) return undefined;
  if (status.configured === false) return 'onboarding';
  return status.scratchpad ? 'needs-project' : undefined;
}

/** The status line's words for `check`: what vc check found, never colour alone. */
export function checkLine(check: CheckSummary | undefined): string {
  if (!check) return 'vc check …';
  const { errors, warnings } = check;
  if (errors === 0 && warnings === 0) return 'vc check: clean';
  const part = (n: number, word: string) => (n ? [`${n} ${word}${n === 1 ? '' : 's'}`] : []);
  return `vc check: ${[...part(errors, 'error'), ...part(warnings, 'warning')].join(', ')}`;
}

/** Views that work in a folder with no config: the Client, and the settings of this browser and user. */
const projectFree = ['/client', '/settings/user', '/settings/appearance', '/settings/help'];

/**
 * Whether the view at `pathname` needs a `vibranium.config.yaml` (D760): the Client sends and
 * keeps history without one, and only a save asks for the project setup.
 */
export function needsProject(pathname: string): boolean {
  const path = pathname.replace(/\/+$/, '') || '/';
  return !projectFree.some((free) => path === free || path.startsWith(`${free}/`));
}

/** The app's project facts: the root layout sets them, and a screen that needs a profile reads them. */
export const [getProjectStatus, setProjectStatus] = createContext<ProjectStatus>();
