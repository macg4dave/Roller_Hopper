# Temporary local MCP driver for the approved nested-workspace visual acceptance.
import base64
import json
import sys
import urllib.request
from pathlib import Path


def call(name, arguments):
    payload = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}}
    request = urllib.request.Request("http://127.0.0.1:9315/mcp", json.dumps(payload).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(request) as response:
        result = json.load(response)["result"]
    if result.get("isError"):
        raise RuntimeError(result)
    return result["content"]


def data(name, arguments):
    return json.loads(call(name, arguments)[0]["text"])


window = data("list_windows", {})["windowHandles"][0]
root = data("get_window_properties", {"windowHandle": window})["rootElementHandle"]
action = sys.argv[1]
if action == "screenshot":
    picture = next(block for block in call("take_screenshot", {"windowHandle": window}) if block["type"] == "image")
    Path("site/workspace-visual.png").write_bytes(base64.b64decode(picture["data"]))
    print("Screenshot saved privately")
elif action in ["click", "activate", "drag", "type"]:
    handle = {"index": sys.argv[2], "generation": sys.argv[3] if len(sys.argv) > 3 else "1"}
    if action == "activate":
        print(data("invoke_accessibility_action", {"elementHandle": handle, "action": "Default_"}))
    elif action == "click":
        print(data("click_element", {"elementHandle": handle}))
    elif action == "drag":
        print(data("drag_element", {"elementHandle": handle, "target": {"x": float(sys.argv[4]), "y": float(sys.argv[5])}}))
    else:
        print(data("set_element_value", {"elementHandle": handle, "value": sys.argv[4]}))
else:
    handles = data("query_element_descendants", {"elementHandle": root, "findAll": True,
        "queryStack": [{"matchDescendants": True}, {"matchElementAccessibleRole": action}]})["elementHandles"]
    seen = set()
    for handle in handles:
        if handle["index"] in seen:
            continue
        seen.add(handle["index"])
        properties = data("get_element_properties", {"elementHandle": handle})
        if len(sys.argv) < 3 or sys.argv[2].lower() in properties.get("accessibleLabel", "").lower():
            print(json.dumps({"handle": handle, "label": properties.get("accessibleLabel"),
                "value": properties.get("accessibleValue"), "enabled": properties.get("accessibleEnabled"),
                "position": properties.get("absolutePosition"), "size": properties.get("size")}))
