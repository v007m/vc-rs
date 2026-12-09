/** The status and JSON body of `responseJson`, the response as `{status, headers, body, timing}`. */
export function parseResponse(json: string | undefined): { status?: number; body?: unknown } {
  if (!json) return {};
  try {
    const response = JSON.parse(json) as { status?: unknown; body?: unknown } | null;
    if (typeof response !== 'object' || response === null) return {};
    return {
      ...(typeof response.status === 'number' ? { status: response.status } : {}),
      ...(response.body === undefined ? {} : { body: response.body }),
    };
  } catch {
    return {};
  }
}
