<script lang="ts">
  import { untrack } from 'svelte';
  import { page } from '$app/state';
  import { engine } from '#lib/api/transport.ts';
  import Editor from '#lib/editor/Editor.svelte';
  import { engineEditorSeams } from '#lib/editor/port.ts';
  import { EditorSession } from '#lib/editor/session.svelte.ts';
  import { getRunSession } from '#lib/run/context.ts';
  import Screen from '#lib/Screen.svelte';
  import { guardUnsaved } from '#lib/shell/unsaved.ts';
  import { getFileWatch } from '#lib/shell/watch.svelte.ts';
  import { getVcsSession } from '#lib/vcs/context.ts';

  const session = getRunSession();
  const editor = new EditorSession(engine);
  $effect(() => guardUnsaved(() => editor.dirty));
  const seams = engineEditorSeams(engine);
  void editor.loadFiles();
  const file = page.url.searchParams.get('file');
  if (file) void editor.open(file);
  const vcs = getVcsSession();
  // A pull changed the files on disk: list them again, and reload the open one unless it has edits.
  $effect(() => {
    if (vcs.revision === 0) return;
    untrack(() => {
      void editor.loadFiles();
      if (editor.buffer && !editor.dirty) void editor.reload();
    });
  });
  const watch = getFileWatch();
  // A save by anything else: list the files again, and read the open one again or ask (D1601).
  // Back from a hidden tab, the open file may have changed too (D1818).
  $effect(() => {
    if (watch.revision === 0) return;
    const [changed, missed] = [watch.changed, watch.missed];
    untrack(() => {
      void editor.loadFiles();
      const open = editor.buffer?.path;
      void editor.changedOnDisk(missed && open ? [open] : changed);
    });
  });
</script>

<Screen title="Editor">
  <Editor {editor} {session} {seams} />
</Screen>
