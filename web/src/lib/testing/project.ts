import type { OnboardingPort } from '#lib/onboarding/port.ts';
import { Toasts } from '#lib/ui/toasts.svelte.ts';

/** A setup port no test of a configured project reaches. */
export const unusedSetup: OnboardingPort = {
  init: () => Promise.reject(new Error('unused')),
  demo: () => Promise.reject(new Error('unused')),
};

/** The Client screen's project props for a folder that already has a config. */
export function configuredProject() {
  const project = { configured: true as boolean | undefined, load: () => Promise.resolve() };
  return { project, setup: unusedSetup, toasts: new Toasts(() => 0) };
}
