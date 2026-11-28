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
      'Requests',
      'The project’s apis as a tree. Click one to open it in a tab. Filter apis narrows the tree.',
      'Client sidebar → Requests. New request opens an empty tab; Import HAR turns a browser recording into apis.',
    ),
    entry(
      'Flows',
      'The project’s flow tests: a chain of api calls that pass values to each other.',
      'Client sidebar → Flows. Click one to edit its stages.',
    ),
    entry(
      'History',
      'Every call you sent, grouped by day, with its method, path and status. Click one to open it again.',
      'Client sidebar → History. All history opens the full list in Runs.',
    ),
    entry(
      'Tabs',
      'Each open request has its own tab, so you can keep several at once.',
      'The strip above the request. New request opens one; the × on a tab closes it.',
    ),
    entry(
      'Request bar',
      'The request type (HTTP, SSE or WebSocket), the method and the URL. ${name} in the URL is filled from the vars.',
      'Top of the Client. Send or ⌘↵ sends it; for SSE and WebSocket, Connect and Disconnect.',
    ),
    entry(
      'Send menu',
      'Send and keep sends without the cleanup step. Copy as cURL copies the request as a curl command.',
      'More send options, the ▾ beside Send.',
    ),
    entry(
      'Save as api',
      'Saves a new request into the api file for its host, making the file when there is none. Auth headers are left out, since the file’s auth sends them. You see each change before it is written.',
      'More send options → Save as api…, on a new request with a full http(s) URL.',
    ),
    entry(
      'Request tabs',
      'Params, Headers, Auth, Body, Vars, Expect and Options. Values that come from the api, the config or a profile are shown as inherited.',
      'Under the request bar. Save changes to api writes your edits back to the api file.',
    ),
    entry(
      'Response tabs',
      'Body (Tree, Raw or Preview, with a JSONPath filter), Headers, Cookies, Timing, Checks, Saved and Output.',
      'The response card, after you send.',
    ),
    entry(
      'Save as test',
      'Writes a test from the response, with its checks filled in from what came back.',
      'The response card’s Save as test button.',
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
      'Open a flow from the sidebar. Add stage, Move up, Move down, Remove, then Save changes to flow or Discard.',
    ),
  ],
};
