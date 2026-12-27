import { describe, expect, it } from 'vitest';
import { Code, ConnectError } from '@connectrpc/connect';
import { Severity, Shell } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { fakeEngine } from '#lib/testing/engine.ts';
import { checkLine, needsProject, ProjectStatus, setupView } from './project.svelte.ts';

describe('ProjectStatus', () => {
  it('loads the version, the default profile and what vc check found', async () => {
    const project = new ProjectStatus(
      fakeEngine({
        getProject: () => ({
          name: 'shop',
          vcVersion: '2.0.0',
          profiles: ['dev', 'prod'],
          defaultProfile: 'prod',
        }),
        check: () => ({
          checked: 4,
          diagnostics: [
            { severity: Severity.ERROR },
            { severity: Severity.WARNING },
            { severity: Severity.ERROR },
          ],
        }),
      }),
    );
    await project.load();
    expect(project).toMatchObject({ name: 'shop', version: '2.0.0', profile: 'prod' });
    expect(project.profiles).toEqual(['dev', 'prod']);
    expect(project.check).toEqual({ errors: 2, warnings: 1, files: 4 });
  });

  it('stacks layers over the main profile, in order, and keeps each profile once (D1699)', async () => {
    const project = new ProjectStatus(
      fakeEngine({
        getProject: () => ({ profiles: ['dev', 'staging', 'eu'], defaultProfile: 'staging' }),
      }),
    );
    await project.load();
    expect(project.defaultProfile).toBe('staging');
    expect(project.active).toEqual(['staging']);
    project.addLayer('eu');
    project.addLayer('eu');
    project.addLayer('staging');
    project.addLayer('nope');
    expect(project.active).toEqual(['staging', 'eu']);
    project.addLayer('dev');
    project.removeLayer('eu');
    expect(project.layers).toEqual(['dev']);
    project.useProfile('dev');
    expect(project.active).toEqual(['dev']);
    project.useProfile('nope');
    expect(project.active).toEqual(['dev']);
  });

  it('starts on the profiles `vc ui --profile` named, over the config default (D1729)', async () => {
    const project = new ProjectStatus(
      fakeEngine({
        getProject: () => ({
          profiles: ['dev', 'staging', 'eu'],
          defaultProfile: 'dev',
          activeProfiles: ['staging', 'eu'],
        }),
      }),
    );
    await project.load();
    expect([project.profile, project.layers, project.defaultProfile]).toEqual([
      'staging',
      ['eu'],
      'dev',
    ]);
    expect(project.active).toEqual(['staging', 'eu']);
  });

  it('keeps the picked profile and layers over a reload while they exist (D1729)', async () => {
    let profiles = ['dev', 'qa', 'eu', 'us'];
    const project = new ProjectStatus(
      fakeEngine({
        getProject: () => ({ profiles, defaultProfile: 'dev', activeProfiles: ['eu'] }),
      }),
    );
    await project.load();
    project.useProfile('qa');
    project.addLayer('eu');
    project.addLayer('us');
    profiles = ['dev', 'qa', 'euWest', 'us'];
    await project.load();
    expect(project.active).toEqual(['qa', 'us']);
    profiles = ['dev', 'qaEast', 'us'];
    await project.load();
    expect(project.active).toEqual(['dev', 'us']);
  });

  it('falls back to the default when a renamed profile was picked, and launch layers are gone', async () => {
    let profiles = ['dev', 'staging', 'eu'];
    const project = new ProjectStatus(
      fakeEngine({
        getProject: () => ({ profiles, defaultProfile: 'dev', activeProfiles: ['staging', 'eu'] }),
      }),
    );
    await project.load();
    project.removeLayer('eu');
    await project.load();
    expect(project.active).toEqual(['staging']);
    profiles = ['dev', 'stage', 'eu'];
    await project.load();
    expect(project.active).toEqual(['dev']);
  });

  it('has no active profiles before it loads', () => {
    expect(new ProjectStatus(fakeEngine({})).active).toEqual([]);
  });

  it('falls back to the first profile with no default', async () => {
    const project = new ProjectStatus(fakeEngine({ getProject: () => ({ profiles: ['dev'] }) }));
    await project.load();
    expect(project.profile).toBe('dev');
  });

  it('keeps the reason when the engine fails, and leaves the rest blank', async () => {
    const project = new ProjectStatus(
      fakeEngine({
        getProject: () => {
          throw new ConnectError('no project here', Code.FailedPrecondition);
        },
      }),
    );
    await project.load();
    expect(project.version).toBeUndefined();
    expect(project.error).toBeTruthy();
  });

  it('knows the Scratch Pad, the shell the page runs in and the recent projects (D1683)', async () => {
    const project = new ProjectStatus(
      fakeEngine({
        getProject: () => ({
          name: 'Scratch Pad',
          configured: true,
          scratchpad: true,
          shell: Shell.DESKTOP,
          recent: [{ name: 'shop', path: '~/src/shop' }],
        }),
      }),
    );
    await project.load();
    expect(project).toMatchObject({ scratchpad: true, shell: 'desktop' });
    expect(project.recent).toEqual([{ name: 'shop', path: '~/src/shop' }]);
    const browser = new ProjectStatus(fakeEngine({ getProject: () => ({ configured: true }) }));
    await browser.load();
    expect(browser).toMatchObject({ scratchpad: false, shell: 'browser' });
  });

  it('switches to a known profile only', async () => {
    const project = new ProjectStatus(
      fakeEngine({ getProject: () => ({ profiles: ['dev', 'qa'] }) }),
    );
    await project.load();
    project.useProfile('qa');
    project.useProfile('nowhere');
    expect(project.profile).toBe('qa');
  });

  it('lists the project files in order for the palette, and keeps them on a failure', async () => {
    let fail = false;
    const project = new ProjectStatus(
      fakeEngine({
        listDefinitions: () => {
          if (fail) throw new ConnectError('gone', Code.Unavailable);
          return { definitions: [{ path: 'b.test.yaml' }, { path: 'a.api.yaml' }] };
        },
      }),
    );
    await project.listFiles();
    fail = true;
    await project.listFiles();
    expect(project.files).toEqual(['a.api.yaml', 'b.test.yaml']);
  });
});

describe('checkLine', () => {
  it('says what vc check found in words', () => {
    expect(checkLine(undefined)).toBe('vc check …');
    expect(checkLine({ errors: 0, warnings: 0, files: 3 })).toBe('vc check: clean');
    expect(checkLine({ errors: 1, warnings: 2, files: 3 })).toBe('vc check: 1 error, 2 warnings');
    expect(checkLine({ errors: 0, warnings: 1, files: 3 })).toBe('vc check: 1 warning');
  });
});

describe('needsProject', () => {
  it('lets the Client and this browser’s settings open without a config (D760)', () => {
    for (const path of [
      '/client',
      '/client/',
      '/settings/user',
      '/settings/appearance',
      '/settings/help',
    ])
      expect(needsProject(path), path).toBe(false);
    for (const path of ['/', '/tests', '/settings', '/settings/alerts', '/clients'])
      expect(needsProject(path), path).toBe(true);
  });
});

describe('setupView', () => {
  it('shows Get started in an unconfigured folder and Tests need a project in the Scratch Pad (D1686)', () => {
    const at = (configured: boolean | undefined, scratchpad: boolean, path: string) =>
      setupView({ configured, scratchpad }, path);
    expect(at(false, false, '/tests')).toBe('onboarding');
    expect(at(true, true, '/tests')).toBe('needs-project');
    expect(at(true, true, '/runs/live')).toBe('needs-project');
    expect(at(true, true, '/client')).toBeUndefined();
    expect(at(true, true, '/settings/user')).toBeUndefined();
    expect(at(true, false, '/tests')).toBeUndefined();
    expect(at(undefined, false, '/tests')).toBeUndefined();
  });
});
