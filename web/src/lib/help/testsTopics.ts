import { entry, type HelpGroup } from './entry.ts';

/** The Tests space (D764). */
export const testsTopics: HelpGroup = {
  id: 'tests',
  title: 'Tests',
  entries: [
    entry(
      'Tests list',
      'Every test in the project, grouped by file. Tick tests to pick them; click one to see its detail.',
      'Rail → Tests, or ⌘2. Tests sidebar → All tests.',
    ),
    entry(
      'Filters',
      'Services and Tags narrow the list. The filter field also takes tag:, service:, file:, is:skipped, is:active and changed:<commit>; every term must match.',
      'The Filters column and the field above the list. Clear empties the field.',
    ),
    entry(
      'Run selected',
      'Runs the tests you ticked. While it runs, See it in Runs opens the live run.',
      'Tick tests, then Run selected in the selection bar. Clear selection unticks them.',
    ),
    entry(
      'Test detail',
      'One test’s tags and the api calls it makes, with Run this test and Open in editor.',
      'Click a test in the list.',
    ),
    entry(
      'Skip… and Unskip…',
      'Skips a test with a reason, until a date if you give one. It stays in reports with its reason. You see the change to the file before it is saved.',
      'Test detail → Skip…, fill in Reason and Until, then Preview.',
    ),
    entry(
      'Changes (git)',
      'The branch, how far it is ahead or behind, and the changed files. Pick files, write a message and Commit.',
      'Tests sidebar → Changes. More git actions holds Push, Pull, Commit & push and Copy branch name.',
    ),
    entry(
      'Editor',
      'Edits test, api, load and config files as YAML, checked as you type, with completion and hover help.',
      'Tests sidebar → Editor, Open in editor on a test, or a file from the command palette.',
    ),
    entry(
      'Editor bar',
      'Diff shows your unsaved changes; Revert drops them. Fix all applies every certain fix. Check runs vc check; Run file runs the file without recording it in Runs. Save writes it.',
      'Above the editor. ⌘S saves.',
    ),
    entry(
      'File menu',
      'New file…, Rename or move…, Format, Plan preview… (the tests the file would run, in order) and Move to Trash….',
      'File actions, the ⋯ menu in the editor bar.',
    ),
    entry(
      'Problems and Explain',
      'Each problem has a code, such as V2001. Explain opens what it means and how to fix it in a side panel.',
      'The Problems list under the editor; click Explain on a problem.',
    ),
    entry(
      'Save anyway and conflicts',
      'Saving a file with errors asks first: Save anyway or Keep editing. If the file changed on disk, Reload from disk or Keep my version.',
      'Shown in the editor when it applies.',
    ),
  ],
};
