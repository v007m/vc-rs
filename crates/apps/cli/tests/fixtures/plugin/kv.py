"""An executor plugin, standard library only: the api type `kv` over a store in memory, so a value
put in one call is there for the next only while the same process runs. It writes down each call
(its process ID, op and key) to `kv.log` in its data folder. Three keys stand for failures:
`stall` answers after two seconds, `malformed` answers with no response, and `broken` answers
with a JSON-RPC error."""
import os
import time

from rpc import Failed, serve

store = {}


def get(key):
    if key not in store:
        return {"status": 404, "body": {"error": "no value for " + key}}
    return {"headers": {"x-kv-size": str(len(store))}, "body": {"key": key, "value": store[key]}}


def send(request):
    op, key = request["op"], request["key"]
    with open(os.path.join(os.environ["VIB_PLUGIN_DATA"], "kv.log"), "a", newline="") as log:
        log.write("%d %s %s\n" % (os.getpid(), op, key))
    if key == "stall":
        time.sleep(2)
    if key == "malformed":
        return {"status": "fine"}
    if key == "broken":
        raise Failed(-32000, "the store is down")
    if op == "put":
        store[key] = request.get("value", "")
        return {"status": 201, "body": {"stored": True}}
    if op == "delete":
        return {"status": 204 if store.pop(key, None) is not None else 404}
    return get(key)


def answer(method, params):
    if method == "executor/send":
        return send(params["request"])
    if method == "initialize":
        return {}
    return None


serve(answer)
