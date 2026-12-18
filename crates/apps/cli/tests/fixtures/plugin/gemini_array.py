"""A format plugin, standard library only: reads Gemini's `streamGenerateContent` answer sent
without `alt=sse`, one JSON array of chunks. A body that is not a list, or holds an `error`, is a
mismatch; an answer whose text holds `[[badanswer]]` is answered with a number for its text. Each
call's params are appended to `seen.jsonl` in its data folder, so a test sees what it was sent."""
import json
import os

from rpc import serve


def mismatch(path, expected, message=None):
    found = {"path": path, "expected": expected}
    if message:
        found["message"] = message
    return {"mismatch": found}


def usage(meta):
    thoughts = meta.get("thoughtsTokenCount") or 0
    output = meta.get("candidatesTokenCount")
    return {
        "inputTokens": meta.get("promptTokenCount"),
        "outputTokens": None if output is None else output + thoughts,
        "cachedTokens": meta.get("cachedContentTokenCount"),
        "reasoningTokens": thoughts or None,
    }


def parts(body):
    for chunk in body:
        for candidate in chunk.get("candidates", []):
            for part in candidate.get("content", {}).get("parts", []):
                yield part


def read(params):
    with open(os.path.join(os.environ["VC_PLUGIN_DATA"], "seen.jsonl"), "a", newline="") as seen:
        seen.write(json.dumps(params, sort_keys=True) + "\n")
    body = params["response"]["body"]
    if isinstance(body, dict) and "error" in body:
        return mismatch("body.error", "a list of chunks", body["error"].get("message"))
    if not isinstance(body, list):
        return mismatch("body", "a list of chunks")
    texts = [part.get("text", "") for part in parts(body) if "functionCall" not in part and not part.get("thought")]
    calls = [{"name": part["functionCall"]["name"], "args": part["functionCall"].get("args", {})}
             for part in parts(body) if "functionCall" in part]
    finishes = [c.get("finishReason") for chunk in body for c in chunk.get("candidates", []) if c.get("finishReason")]
    models = [chunk["modelVersion"] for chunk in body if "modelVersion" in chunk]
    metas = [chunk["usageMetadata"] for chunk in body if "usageMetadata" in chunk]
    text = "".join(texts)
    if "[[badanswer]]" in text:
        return {"text": 3}
    return {
        "text": text,
        "toolCalls": calls,
        "finishReason": finishes[-1] if finishes else None,
        "model": models[-1] if models else None,
        "usage": usage(metas[-1] if metas else {}),
    }


def answer(method, params):
    if method == "format/read":
        return read(params)
    if method == "initialize":
        return {}
    return None


serve(answer)
