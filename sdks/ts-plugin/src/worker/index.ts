// The worker the tsserver plugin and the LSP share (D1880): finding the SDK and Node, running
// `vibranium-sdk diagnose`, and placing its answer in the text the check read.
export {
  type Answer,
  type AnswerDiagnostic,
  type AnswerFix,
  type AnswerLabel,
  type Buffers,
  type Place,
  type ScalarEdit,
  type Severity,
  CODE_TEST,
  DIAGNOSED,
  SCRIPT,
  answerOf,
} from './answer.js';
export { type ChildRequest, type RunChild, runDiagnose } from './child.js';
export { type LiteralEdit, literalFix, quoted } from './fixes.js';
export { type NodeHost, chooseNode, recentEnough, versionOf } from './node.js';
export { Paths, inside, slashed } from './paths.js';
export { projectRoot, sdkScript } from './root.js';
export {
  BASE_CODE,
  type Landed,
  type Shown,
  type ShownRelated,
  type Span,
  callAt,
  callAtOffset,
  codeOf,
  type FoundCall,
  messageOf,
  rebased,
  checked,
  loadNote,
  shownByFile,
  spanAt,
} from './shown.js';
export { type Collect, DiagnoseWorker, type Land, type WorkerOptions } from './worker.js';
export { ChangeGate, stales } from './watch.js';
