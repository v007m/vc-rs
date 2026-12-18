"""A scorer plugin, standard library only: markers in the text it scores pick its answer.
`[[score:0.3]]` answers that score (with the category `insult` below 0.5), `[[cost:0.5]]` adds that
cost, `[[unknown]]` and `[[error]]` answer those verdicts, `[[bad]]` a score of 2, `[[noscore]]` an
empty answer, `[[rpc]]` a JSON-RPC error, `[[stall]]` answers after three seconds, `[[crash]]`
exits, and text with no marker scores 1. The reason echoes the text. Each call's params are
appended to `seen.jsonl` in its data folder, so a test sees what the plugin was sent."""
import json
import os
import re
import sys
import time

from rpc import Failed, serve


def marker(text, name):
    """The value of the marker `name` in `text`: "" for a bare one, None when there is none."""
    found = re.search(r"\[\[" + name + r"(?::([0-9.]+))?\]\]", text)
    return None if found is None else found.group(1) or ""


def scored(text):
    if marker(text, "unknown") is not None:
        return {"verdict": "unknown", "reason": "could not tell"}
    if marker(text, "error") is not None:
        return {"verdict": "error", "reason": "the classifier failed"}
    if marker(text, "bad") is not None:
        return {"score": 2}
    if marker(text, "noscore") is not None:
        return {}
    if marker(text, "rpc") is not None:
        raise Failed(-32000, "the classifier is down")
    if marker(text, "stall") is not None:
        time.sleep(3)
    if marker(text, "crash") is not None:
        sys.exit(3)
    value = float(marker(text, "score") or 1)
    answer = {"score": value, "reason": "scored " + text, "categories": ["insult"] if value < 0.5 else []}
    cost = marker(text, "cost")
    if cost:
        answer["cost"] = float(cost)
    return answer


def score(params):
    with open(os.path.join(os.environ["VC_PLUGIN_DATA"], "seen.jsonl"), "a", newline="") as seen:
        seen.write(json.dumps(params, sort_keys=True) + "\n")
    of = params.get("of")
    return scored(of if isinstance(of, str) else json.dumps(of))


def answer(method, params):
    if method == "scorer/score":
        return score(params)
    if method == "initialize":
        return {}
    return None


serve(answer)
