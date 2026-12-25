"""Two synthetic peers on one host. From jubbio-gpui, build with
cargo build --locked --example rtc_latency, then run
python tools/rtc-latency/run.py PATH_TO_LIVEKIT_SERVER [audio camera screen].
Requires Chrome, Playwright and the web client's installed dependencies.
RTC_PLAYWRIGHT can point to an installed Playwright module. Set RTC_LOCAL_IP
to a host-only adapter if the media server cannot use 127.0.0.1.
RTC_HD=1 selects 720p30 and native encoder selection; RTC_SWITCH=1 exercises
a half-size/half-rate interval within the same publication.

For the five-client encrypted audio regression (no browser required), build
cargo build --locked --example voice_e2ee and run this script with
PATH_TO_LIVEKIT_SERVER e2ee. Use e2ee-web for three native and two Chrome
clients, or e2ee-browser for Chrome-only joins and departures.
Optional RTC_V1_BUNDLE supplies a local pre-change browser bundle exporting
Room, RoomEvent, Track and AutomaticVoiceEncryption on window.probe. It
joins at the end of the browser and mixed runs to exercise v1 fallback.
"""
import base64
import hashlib
import hmac
import json
import math
import os
from pathlib import Path
import secrets
import socket
import statistics
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
TARGET = HERE.parents[1] / "target"
SECRET = secrets.token_hex(32)


def token(identity, room):
    def encode(data):
        return base64.urlsafe_b64encode(data).decode().rstrip("=")
    parts = [{"alg": "HS256", "typ": "JWT"}, {"iss": "testkey", "sub": identity,
             "exp": int(time.time()) + 600, "video": {"roomJoin": True, "room": room,
             "canPublish": True, "canSubscribe": True}}]
    body = ".".join(encode(json.dumps(p).encode()) for p in parts)
    return body + "." + encode(hmac.digest(SECRET.encode(), body.encode(), hashlib.sha256))


def markers(path, edge):
    result = {}
    for line in path.read_text(errors="replace").splitlines():
        fields = line.split()
        if len(fields) == 4 and fields[:2] == ["MARK", edge]:
            result.setdefault(int(fields[2]), float(fields[3]))
    return result


def stats(tx, rx, start):
    sent = {i: ms for i, ms in tx.items() if start + 3000 <= ms < start + 15500}
    values = sorted(rx[i] - ms for i, ms in sent.items() if i in rx)
    if len(values) < max(15, math.ceil(len(sent)*.85)) or any(v < 0 for v in values):
        raise RuntimeError(f"Invalid marker pairing: {len(values)}/{len(sent)}, min={values[:1]}")
    return dict(received=len(values), sent=len(sent), median_ms=round(statistics.median(values), 1),
                p95_ms=round(values[math.ceil(.95*len(values))-1], 1))


def run():
    out = TARGET / "rtc-latency" / str(int(time.time()))
    out.mkdir(parents=True)
    print(out, flush=True)
    ip = os.environ.get("RTC_LOCAL_IP", "127.0.0.1")
    config = (f"port: 17880\nbind_addresses: [127.0.0.1]\nrtc:\n  node_ip: {ip}\n  tcp_port: 17881\n"
              f"  udp_port: 17882\n  use_external_ip: false\n  enable_loopback_candidate: true\n"
              f"  ips:\n    includes: [{ip}/32]\nkeys:\n  testkey: {SECRET}\n")
    with (out / "server.log").open("w") as log:
        server = subprocess.Popen([sys.argv[1]], env=dict(os.environ, LIVEKIT_CONFIG=config),
                                  stdout=log, stderr=subprocess.STDOUT)
        try:
            for _ in range(100):
                if server.poll() is not None:
                    raise RuntimeError("Local server failed to start")
                try:
                    with socket.create_connection(("127.0.0.1", 17880), .2):
                        break
                except OSError:
                    time.sleep(.1)
            else:
                raise RuntimeError("Local server did not listen")
            results = {}
            for kind in (sys.argv[2:] or ["audio", "camera", "screen"]):
                if kind in ("e2ee", "e2ee-web", "e2ee-browser"):
                    binary = "voice_e2ee.exe" if os.name == "nt" else "voice_e2ee"
                    room = "e2ee-" + secrets.token_hex(6)
                    count = 5 if kind == "e2ee" else 7
                    env = dict(os.environ, **{f"TEST_TOKEN_{i}": token(str(i), room) for i in range(count)})
                    command = [TARGET / "debug/examples" / binary]
                    if kind == "e2ee-web":
                        command = ["node", HERE / "e2ee.cjs", *command]
                    elif kind == "e2ee-browser":
                        command = ["node", HERE / "e2ee.cjs"]
                    subprocess.run(command, env=env, check=True, timeout=90)
                    continue
                start = round(time.time()*1000) + 6000
                peers = []
                try:
                    for name, args in [("rust", [TARGET / "debug/examples" / ("rtc_latency.exe" if os.name == "nt" else "rtc_latency")]),
                                       ("web", ["node", HERE / "browser.cjs"])]:
                        path = out / f"{kind}-{name}.log"
                        with path.open("w") as log:
                            env = dict(os.environ, RTC_KIND=kind, RTC_TOKEN=token(name, kind), RTC_START=str(start))
                            peers.append(subprocess.Popen(args, env=env, stdout=log, stderr=subprocess.STDOUT))
                    for p in peers:
                        if p.wait(timeout=45):
                            raise RuntimeError(f"{kind}: peer failed, see {out}")
                finally:
                    for p in peers:
                        if p.poll() is None:
                            p.kill()
                        p.wait()
                for sender, receiver in [("rust", "web"), ("web", "rust")]:
                    received_log = out/f"{kind}-{receiver}.log"
                    result = stats(markers(out/f"{kind}-{sender}.log", "tx"), markers(received_log, "rx"), start)
                    if os.getenv("RTC_SWITCH") and kind != "audio":
                        lines = received_log.read_text(errors="replace").splitlines()
                        sizes = [line.split()[1:] for line in lines if line.startswith("SIZE ")]
                        full, half = (["1280","720"], ["640","360"]) if os.getenv("RTC_HD") else (["640","360"], ["320","180"])
                        if (len({sid for sid, _, _ in sizes}) != 1 or
                            [s[1:] for s in sizes][-3:] != [full, half, full] or
                            any(line.startswith("SETTINGS ") for line in lines)):
                            raise RuntimeError(f"Live reconfiguration failed: {sizes}")
                        result["sizes_on_one_track"] = sizes
                        if receiver == "web":
                            times = sorted(markers(received_log, "rx").values())
                            for offset in (5000, 10000):
                                switch = start + offset
                                gaps = [b-a for a,b in zip(times, times[1:]) if b >= switch-500 and a <= switch+500]
                                if not gaps or max(gaps) > 250:
                                    raise RuntimeError(f"Chrome frame gap at {offset} ms: {gaps}")
                                result[f"max_gap_at_{offset}_ms"] = round(max(gaps), 1)
                    results[f"{kind} {sender}->{receiver}"] = result
                    print(kind, sender, receiver, result, flush=True)
                (out/"results.json").write_text(json.dumps(results, indent=2))
        finally:
            server.terminate()
            server.wait()


if __name__ == "__main__":
    run()
