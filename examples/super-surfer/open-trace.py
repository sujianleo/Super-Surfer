#!/usr/bin/env python3
# SPDX-License-Identifier: EUPL-1.2
"""Open the bundled timer waveform in a slang-server WCP session."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from urllib.parse import unquote, urlsplit


def send(stream, **message):
    payload = json.dumps({"jsonrpc": "2.0", **message}).encode()
    stream.write(f"Content-Length: {len(payload)}\r\n\r\n".encode() + payload)
    stream.flush()


def receive(stream):
    headers = {}
    for line in stream:
        if not line.strip():
            return json.loads(stream.read(int(headers["content-length"])))
        name, value = line.decode("ascii").split(":", 1)
        headers[name.lower()] = value.strip()
    return None


def open_source(editor, params):
    uri = urlsplit(params["uri"])
    path = Path(unquote(uri.path))
    if uri.scheme != "file" or uri.netloc not in ("", "localhost") or not path.is_file():
        return False
    start = (params.get("selection") or {}).get("start", {})
    location = f"{path}:{start.get('line', 0) + 1}:{start.get('character', 0) + 1}"
    try:
        return subprocess.run(
            [editor, "--reuse-window", "--goto", location], timeout=10
        ).returncode == 0
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"Could not open RTL in VS Code: {error}", file=sys.stderr)
        return False


def open_trace(server, surfer, editor):
    example = Path(__file__).resolve().parent
    env = dict(os.environ, PATH=f"{surfer.parent}{os.pathsep}{os.environ['PATH']}")
    with subprocess.Popen(
        [server], cwd=example, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as process:
        def execute(request_id, command, argument):
            send(process.stdin, id=request_id, method="workspace/executeCommand",
                 params={"command": command, "arguments": [str(argument)]})

        try:
            send(process.stdin, id=1, method="initialize", params={
                "rootUri": example.as_uri(),
                "workspaceFolders": [{"uri": example.as_uri(), "name": example.name}],
                "capabilities": {"window": {"showDocument": {"support": bool(editor)}}},
            })
            while (message := receive(process.stdout)) is not None:
                request_id = message.get("id")
                if request_id is None:
                    continue
                if message.get("method") == "window/showDocument":
                    success = bool(editor) and open_source(editor, message["params"])
                    send(process.stdin, id=request_id, result={"success": success})
                elif "method" in message:
                    send(process.stdin, id=request_id, result=None)
                elif "error" in message:
                    raise SystemExit(message["error"]["message"])
                elif request_id == 1:
                    send(process.stdin, method="initialized", params={})
                    execute(2, "slang.setBuildFile", example / "rtl.f")
                elif request_id == 2:
                    execute(3, "slang.openWaveform", example / "pulse_timer.fst")
                elif request_id == 3:
                    print("WCP ready. Keep this terminal open while tracing. Stop with Ctrl+C.",
                          flush=True)
            raise SystemExit(process.wait() or "slang-server closed the session")
        except KeyboardInterrupt:
            pass
        finally:
            if process.poll() is None:
                process.terminate()


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Usage: python3 open-trace.py /path/to/surfer")
    viewer = Path(sys.argv[1]).resolve()
    if viewer.name != "surfer" or not os.access(viewer, os.X_OK):
        raise SystemExit(f"Expected an executable named surfer: {viewer}")
    language_server = shutil.which("slang-server")
    if not language_server:
        raise SystemExit("Install slang-server and add it to PATH.")
    editor = shutil.which("code")
    if editor is None:
        app_cli = Path("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code")
        if os.access(app_cli, os.X_OK):
            editor = app_cli
    if editor is None:
        print("Install VS Code and add its code command to PATH to enable RTL source jumps.",
              file=sys.stderr)
    open_trace(language_server, viewer, editor)
