"""Run against a freshly built image. All data is synthetic and disposable."""
import argparse
import json
import os
import secrets
import subprocess
import time
import urllib.error
import urllib.request
from pathlib import Path
from tempfile import TemporaryDirectory

parser = argparse.ArgumentParser()
parser.add_argument("image")
parser.add_argument("--platform")
args = parser.parse_args()
platform = ["--platform", args.platform] if args.platform else []
name = "zarovicka-test-" + secrets.token_hex(6)
password = secrets.token_urlsafe(32)
cookie = ""
url = ""


def docker(*cmd, stdin=None):
    return subprocess.run(["docker", *cmd], input=stdin, stdout=subprocess.PIPE,
                          check=True, timeout=90).stdout


def ready():
    global url
    port = docker("port", name, "8080/tcp").decode().strip().split(":")[-1]
    url = f"http://127.0.0.1:{port}/api/v1/"
    for _ in range(60):
        try:
            docker("exec", name, "zarovicka", "healthcheck")
            return
        except subprocess.CalledProcessError:
            time.sleep(0.5)
    raise RuntimeError("healthcheck failed")


def start(volume):
    docker("run", "-d", *platform, "--name", name, "-p", "127.0.0.1::8080",
           "--read-only", "--tmpfs", "/tmp", "--cap-drop", "ALL",
           "--security-opt", "no-new-privileges:true", "-v", volume + ":/data", args.image)
    ready()


def api(path, body=None, *, key=None, status=200, idem=None, method=None):
    global cookie
    headers = {"Content-Type": "application/json", "X-Zarovicka": "1"}
    if key:
        headers["Authorization"] = "Bearer " + key
    elif cookie:
        headers["Cookie"] = cookie
    if idem:
        headers["Idempotency-Key"] = idem
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(url + path, data=data, headers=headers, method=method)
    try:
        response = urllib.request.urlopen(req, timeout=30)
    except urllib.error.HTTPError as error:
        response = error
    with response:
        assert response.status == status, (path, response.status, status)
        if "Set-Cookie" in response.headers:
            assert "HttpOnly" in response.headers["Set-Cookie"]
            cookie = response.headers["Set-Cookie"].split(";")[0]
        raw = response.read()
        if response.headers.get_content_type() == "application/json":
            return json.loads(raw)
        return raw


def test():
    start(name)
    assert not api("status")["initialized"]
    api("customers", status=401)
    code = docker("exec", name, "zarovicka", "setup-token").decode().strip()
    setup = {"token": code, "password": password, "settings": {"name": "Žluťoučký"},
             "customer": {"name": "Testovací odběratel", "rate": 120000}}
    api("setup", setup)
    api("setup", setup, status=409)
    reader = api("keys", {"name": "reader", "scopes": ["read"]})
    writer = api("keys", {"name": "writer", "scopes": ["write"]})["token"]
    api("settings", key=reader["token"], status=403)
    api("timers", {"customer_id": 1}, key=reader["token"], status=403)
    api("entries", key=writer, status=403)
    entry = {"customer_id": 1, "note": "Žárovka-test-001", "start": 1705276800,
             "end": 1705276830}
    saved = api("entries", entry, key=writer, idem="first")
    assert saved == api("entries", entry, key=writer, idem="first")
    api("entries", dict(entry, note="other"), key=writer, idem="first", status=409)
    api("timers", {"customer_id": 1}, key=writer)
    api("timers", {"customer_id": 1}, key=writer, status=409)
    api("customers", {"name": "Second", "rate": 10000})
    api("timers", {"customer_id": 2})
    docker("restart", "-t", "1", name)
    ready()
    api("timers", status=401)
    assert len(api("timers", key=reader["token"])) == 2
    api("unlock", {"password": password})
    report = "reports/monthly{}?month=2024-01&customer_id=1"
    assert api(report.format(""))["amount"] == 2000
    assert api(report.format(".pdf")).startswith(b"%PDF")
    csv = api(report.format(".csv") + "&prices=false").decode("utf-8-sig")
    assert "DPH" not in csv and entry["note"] in csv
    backup = docker("exec", name, "zarovicka", "backup")
    for value in [password, writer, reader["token"], entry["note"], "SQLite format 3"]:
        assert value.encode() not in backup
    api("keys/" + reader["id"], {}, method="DELETE")
    api("entries", key=reader["token"], status=401)
    docker("rm", "-f", name)
    with TemporaryDirectory() as tmp:
        path = Path(tmp) / "test.backup"
        path.write_bytes(backup)
        os.chmod(path, 0o644)
        docker("run", "--rm", "-i", *platform, "-v", name+"-restore:/data",
               "-v", str(path)+":/tmp/snapshot:ro", args.image, "restore",
               "/tmp/snapshot", "--password-stdin", stdin=(password+"\n").encode())
    start(name+"-restore")
    api("timers", {"customer_id": 1}, key=writer, status=401)
    api("unlock", {"password": password})
    assert api("keys") == [] and len(api("timers")) == 2
    assert api("entries")[0]["note"] == entry["note"]
    print("Deployment smoke test passed")


if __name__ == "__main__":
    try:
        test()
    finally:
        subprocess.run(["docker", "rm", "-f", name], check=False)
        for volume in [name, name+"-restore"]:
            subprocess.run(["docker", "volume", "rm", "-f", volume], check=False)
