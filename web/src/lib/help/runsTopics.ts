import { entry, type HelpGroup } from './entry.ts';

/** The Runs space (D764). */
export const runsTopics: HelpGroup = {
  id: 'runs',
  title: 'Runs',
  entries: [
    entry(
      'Overview',
      'How the tests have been doing: pass rate, the flakiest tests, the slowest APIs, API coverage and skips expiring soon, for a profile, a branch and the last runs you choose.',
      'Rail → Runs, or ⌘3. Runs sidebar → Overview.',
    ),
    entry(
      'Skip until…',
      'Skips a flaky test until a date, with a reason, from the Overview. Undo takes the skip back.',
      'Overview → Flakiest tests → Skip until… on a row.',
    ),
    entry(
      'Run dialog',
      'Starts a run: the Selector (test or file IDs, globs, paths or tag:), the Profile, Concurrency and Stop at the first failure. It shows how many tests it would run.',
      'Run… in the top bar, ⌘R anywhere in Runs, or Run tests… in the command palette.',
    ),
    entry(
      'More options',
      'Layer profiles on top, run only tests Changed since a commit, set a Seed, Repeat the run, Strict (allowed failures fail the run), Report files, and Copy the same run as a vc command.',
      'Run dialog → More options.',
    ),
    entry(
      'Live run',
      'The running tests, the counts so far and a log of run events, newest first. Stop lets the cleanups run; then Stop now ends the work in flight.',
      'Opens when a run starts.',
    ),
    entry(
      'All runs',
      'Every recorded run. Filter by kind (Tests, Load, Ad hoc), status, profile and branch, or search by number, selector, profile or branch.',
      'Runs sidebar → All runs. Tick two runs, then Compare. A row’s menu has Compare with previous, Run again… and Copy run command.',
    ),
    entry(
      'Stored run',
      'One run’s summary and results. Export copies the command for its HTML, CTRF or JUnit report, its findings as JSON, or the HTML report’s path.',
      'Click a run in All runs. The ⋯ menu has Re-run failed, Compare with previous and Copy run command.',
    ),
    entry(
      'Compare',
      'What changed between two runs: tests newly failing, fixed, slower and faster, and changed response shapes.',
      'Compare in All runs or on a stored run. Swap base and head flips them.',
    ),
    entry(
      'Load runs',
      'Starts a load file and shows requests per second, latency and errors as charts with their thresholds, plus the Hosts panel. Report shows the whole run once it ends.',
      'Runs sidebar → Load run: pick a load scenario, then Start. Or open a load run from All runs. Charts and Report switch views; Stop, Run again, and New run to pick another scenario.',
    ),
    entry(
      'Schedules',
      'Runs that start on a cron, kept in vibranium.config.yaml. Each has a Name, ID, Cron, Selector, Profiles and where it Runs on (the vc ui server or GitHub Actions).',
      'Runs sidebar → Schedules. New schedule, or a row’s menu: Edit…, Export to GitHub Actions…, Remove…. The switch turns one on or off; its name shows its runs.',
    ),
  ],
};
