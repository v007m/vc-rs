/** The largest message either side sends, as `vc sdk serve` caps it. */
export const MAX_MESSAGE = 16 * 1024 * 1024;

const LF = 0x0a;
/** The most header bytes read before a header block is called malformed. */
const MAX_HEADER = 8 * 1024;
/** The longest header line, its line ending included, as `vc sdk serve` reads them. */
const MAX_LINE = 1024;
const lineTooLong = (): FramingError => new FramingError(`a header line is over ${MAX_LINE} bytes`);
const UTF8 = new TextDecoder('utf-8', { fatal: true });

/** A header line's text: UTF-8, as vc reads it. */
function utf8(bytes: Buffer): string {
  try {
    return UTF8.decode(bytes);
  } catch {
    throw new FramingError('a header line is not UTF-8');
  }
}

/** A stream that does not follow the `Content-Length` framing. */
export class FramingError extends Error {
  override readonly name = 'FramingError';
}

/** One message with its `Content-Length` header, as LSP and `vc sdk serve` frame them. */
export function encodeFrame(message: unknown): Buffer {
  const body = Buffer.from(JSON.stringify(message), 'utf8');
  if (body.length > MAX_MESSAGE) {
    throw new FramingError(
      `a message of ${body.length} bytes is over the ${MAX_MESSAGE}-byte limit`,
    );
  }
  return Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, 'ascii'), body]);
}

/** A header line's `Content-Length` value; `undefined` for any other line, a colon or not, as vc skips them. */
function headerLength(line: string): number | undefined {
  const colon = line.indexOf(':');
  if (colon < 0 || line.slice(0, colon).trim().toLowerCase() !== 'content-length') return undefined;
  const value = line.slice(colon + 1).trim();
  if (!/^\d+$/.test(value)) throw new FramingError(`Content-Length is not a number: ${value}`);
  const length = Number(value);
  if (length > MAX_MESSAGE) {
    throw new FramingError(`a message of ${length} bytes is over the ${MAX_MESSAGE}-byte limit`);
  }
  return length;
}

/**
 * Cuts a byte stream into message bodies: a chunk may hold part of a message or several. After a
 * `FramingError` the stream cannot be trusted, and the decoder refuses more input.
 */
export class FrameDecoder {
  #buffer: Buffer = Buffer.alloc(0);
  /** A body still arriving: its chunks, kept apart until they make up the whole frame. */
  #body: { readonly need: number; readonly chunks: Buffer[]; held: number } | undefined;
  #failed: FramingError | undefined;

  /** The whole message bodies the chunk completes, as UTF-8 text. */
  push(chunk: Buffer): string[] {
    if (this.#failed) throw this.#failed;
    if (this.#body) {
      this.#body.chunks.push(chunk);
      this.#body.held += chunk.length;
      if (this.#body.held < this.#body.need) return [];
      this.#buffer = Buffer.concat(this.#body.chunks, this.#body.held);
      this.#body = undefined;
    } else {
      this.#buffer = this.#buffer.length === 0 ? chunk : Buffer.concat([this.#buffer, chunk]);
    }
    const bodies: string[] = [];
    try {
      for (let body = this.#next(); body !== undefined; body = this.#next()) bodies.push(body);
    } catch (error) {
      if (error instanceof FramingError) this.#failed = error;
      throw error;
    }
    return bodies;
  }

  /** Bytes held back for a message not yet complete. */
  get pending(): number {
    return this.#body?.held ?? this.#buffer.length;
  }

  #next(): string | undefined {
    const header = this.#header();
    if (!header) return undefined;
    const { length, start } = header;
    if (this.#buffer.length < start + length) {
      this.#body = { need: start + length, chunks: [this.#buffer], held: this.#buffer.length };
      this.#buffer = Buffer.alloc(0);
      return undefined;
    }
    const body = this.#buffer.subarray(start, start + length).toString('utf8');
    this.#buffer = this.#buffer.subarray(start + length);
    return body;
  }

  /**
   * The header block as vc reads it: lines ending in LF or CRLF, up to the first empty one. The
   * body's length and where it starts, or `undefined` while the block is still arriving.
   */
  #header(): { length: number; start: number } | undefined {
    let length: number | undefined;
    for (let at = 0; ;) {
      const end = this.#buffer.indexOf(LF, at);
      const used = (end < 0 ? this.#buffer.length + 1 : end + 1) - at;
      if (used > MAX_LINE) throw lineTooLong();
      if (end < 0 || end + 1 > MAX_HEADER) {
        if (this.#buffer.length > MAX_HEADER) throw new FramingError('a header block never ends');
        return undefined;
      }
      const line = utf8(this.#buffer.subarray(at, end)).trimEnd();
      at = end + 1;
      if (line === '') {
        if (length === undefined) throw new FramingError('a message has no Content-Length header');
        return { length, start: at };
      }
      length = headerLength(line) ?? length;
    }
  }
}
