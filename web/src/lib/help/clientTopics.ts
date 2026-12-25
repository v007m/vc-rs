import { entry, type HelpGroup } from './entry.ts';

/** The Client space (D764). */
export const clientTopics: HelpGroup = {
  id: 'client',
  title: 'Client',
  entries: [
    entry(
      'Client without a project',
      'Send requests in any folder, even one with no vibranium.config.yaml. Setting up the project is asked for only when you first save a request as an api or import a HAR file, with the answers filled in from the request.',
      'Rail → Client, or ⌘1.',
    ),
    entry(
      'Collections',
      'Your saved requests as a tree, one collection per api file. Click one to open it in a tab. Filter requests narrows the tree.',
      'Client sidebar → Collections. The + menu: New request, New collection…, Import HAR… and, in a project, Import from the Scratch Pad….',
    ),
    entry(
      'Flows',
      'The project’s flow tests: a chain of api calls that pass values to each other.',
      'Tests → Flows (they moved out of the Client). Edit opens one; Run runs it.',
    ),
    entry(
      'History',
      'Every call you sent, grouped by day, with its method, path and status. Click one to open it again.',
      'Client sidebar → History. All history opens the full list in Runs.',
    ),
    entry(
      'Tabs',
      'Each open request has its own tab, kept for next time. A dot means edits not yet saved; closing such a tab asks first.',
      'The strip above the request. + or ⌥T opens one; × or a middle click closes it; ⇧⌥T opens the last closed one again.',
    ),
    entry(
      'Request bar',
      'One select for the method or the type (GraphQL, SSE, WebSocket), then the URL. ${name} in the URL is tinted and filled from the vars at send time.',
      'Top of the Client. Send or ⌘↵ sends it; for SSE and WebSocket, Connect and Disconnect. ⌘L focuses the URL.',
    ),
    entry(
      'Send menu',
      'Send and keep sends without the cleanup step. Send and download response saves the body as a file. Copy as cURL copies the request as a curl command, with placeholders for credentials.',
      'More send options, the ▾ beside Send.',
    ),
    entry(
      'Save',
      'Writes your edits to the request’s api file at once. A new request is saved into the api file for its host, which is made when there is none; auth headers are left out, since the file’s auth sends them.',
      'Save or ⌘S. The ▾ beside it: Save as…, Save as test…, Save to project… (in the Scratch Pad) and Review changes…, which shows the diff first.',
    ),
    entry(
      'Code panel',
      'The open request as a cURL command, a vc call line, or the YAML of its api entry. Copy is the only action.',
      'The </> button at the end of the request bar, or ⌥⌘C.',
    ),
    entry(
      'Request tabs',
      'Params, Headers, Body (None, JSON, Text, Form or GraphQL for a new request), Auth (inherit, none or an auth by name, with Test auth), Vars once the request uses one, and Checks. Values from the config or a profile show as inherited.',
      'Under the request bar. Save writes your edits back to the api file.',
    ),
    entry(
      'Response tabs',
      'Body (Pretty, Raw or Preview, with a JSONPath filter), Headers, Cookies, Timeline (timing and vc’s own output) and Checks with the values saved.',
      'The response card, after you send. ⋯ copies the body or saves it to a file.',
    ),
    entry(
      'Save as test',
      'Writes a test from the response, with its checks filled in from what came back.',
      'Save ▾ → Save as test…, after a call.',
    ),
    entry(
      'Stream messages',
      'The live messages of an SSE or WebSocket connection. Filter them, show All, In or Out, Pause, Clear, and send a message on a WebSocket.',
      'The Messages card, once the request type is SSE or WebSocket and you Connect.',
    ),
    entry(
      'Layout',
      'Puts the request and response Side by side, Stacked, or Follow the window. The divider between them can be dragged.',
      'The Layout menu at the end of the request bar. Arrow keys move a focused divider; Home and End jump.',
    ),
    entry(
      'Flow editor',
      'The stages of a flow test: the api each calls, the vars it sets and saves, and how often it runs. Add, move or remove stages.',
      'Tests → Flows, then Edit. Add stage, Move up, Move down, Remove, then Save changes to flow or Discard.',
    ),
  ],
};
