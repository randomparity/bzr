"""Measure stock Bug.update inverses on disposable functional images."""

import json
import math
import os
import re
import subprocess
import sys
import time
import uuid
from collections import Counter
from contextlib import contextmanager
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SETUP = str(ROOT / "setup-bugzilla.sh")
ADMIN = "admin@test.bzr"
PEER = "peer@test.bzr"


def run(*args: str, data="", env=None, timeout=40) -> str:
    result = subprocess.run(
        args, input=data, env=env, capture_output=True, text=True, timeout=timeout
    )
    if result.returncode:
        raise RuntimeError(f"{args[0]} {args[1]} exited {result.returncode}")
    return result.stdout.strip()


def instance(runtime, name):
    names = run(runtime, "ps", "-a", "--format", "{{.Names}}").splitlines()
    if name not in names:
        return None
    return (
        run(runtime, "inspect", "--format", "{{.Id}} {{.Image}}", name)
        .replace("sha256:", "")
        .split()
    )


@contextmanager
def fixture(version, image):
    runtime = run(
        "bash",
        "-c",
        'source "$1" && container_runtime',
        "bash",
        str(ROOT / "container-env.sh"),
    )
    name = f"bzr-undo-{version}-{uuid.uuid4().hex}"
    if instance(runtime, name) is not None:
        raise RuntimeError("Name occupied, restart experiment")
    run(runtime, "image", "inspect", image)
    env = {
        key: value for key, value in os.environ.items() if not key.startswith("BZR_")
    }
    env.update(
        BZR_FUNC_CONTAINER=name,
        BZR_BZ_VERSION=version,
        BZR_FUNC_IMAGE=image,
        NO_PROXY="*",
        no_proxy="*",
    )
    print(f"Using {name}", file=sys.stderr)
    identity = None
    try:
        run(SETUP, "start", env=env, timeout=320)
        identity = instance(runtime, name)
        if not identity or identity[1] != image:
            raise RuntimeError("Started fixture does not match requested image")
        yield Probe(runtime, identity[0])
    finally:
        current = instance(runtime, name)
        if current:
            if current[1] != image or (identity and identity != current):
                raise RuntimeError(f"Identity changed, inspect {name} manually")
            run(SETUP, "stop", env=env)


def timestamp(value):
    instant = datetime.strptime(value, "%Y-%m-%dT%H:%M:%SZ")
    if instant.isoformat() + "Z" != value:
        raise ValueError("Expected a canonical UTC timestamp")
    return instant


def finite_number(token):
    value = float(token)
    if not math.isfinite(value):
        raise ValueError("Expected a finite JSON number")
    return value


def unique_object(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("Repeated JSON member in server response")
    return obj


def checked_records(value):
    if not isinstance(value, list) or not all(isinstance(r, dict) for r in value):
        raise ValueError("Expected an array of records")
    return value


def comment_tags(comment):
    if "tags" not in comment:
        return None
    tags = comment["tags"]
    if not isinstance(tags, list) or not all(isinstance(tag, str) for tag in tags):
        raise ValueError("Expected an array of comment tags")
    return sorted(tags)


def identifier(value):
    if type(value) is not int or value <= 0:
        raise ValueError("Expected a positive numeric fixture ID")
    return value


def receipt(rows, bug):
    if len(checked_records(rows)) != 1 or identifier(rows[0].get("id")) != bug:
        raise ValueError("Need one matching update row")
    row = rows[0]
    timestamp(row["last_change_time"])
    if not isinstance(row["changes"], dict):
        raise ValueError("Expected an object of changes")
    changes = {}
    for key, pair in row["changes"].items():
        if not isinstance(pair, dict):
            raise ValueError("Expected an object for a change")
        values = [pair["removed"], pair["added"]]
        if not all(isinstance(v, str) for v in values):
            raise ValueError("Non-string delta makes entire receipt unavailable")
        changes[key] = values
    return changes


class Probe:
    def __init__(self, runtime, container):
        self.prefix = (runtime, "exec", "-i", "-w", "/var/www/html/bugzilla", container)

    def request(self, method, path, data=None):
        # Use the entrypoint's synthetic key inside the disposable instance only.
        result = run(
            *self.prefix,
            "sh",
            "-ec",
            """
key=$(mysql -N -B -u root bugs -e '
    SELECT api_key FROM user_api_keys WHERE description="functional-test"')
test -n "$key"
exec curl -q -sS --noproxy '*' --max-time 30 -X "$1" -H 'Content-Type: application/json' \
    --data-binary @- -w '\\n%{http_code}' "http://127.0.0.1/rest/$2?Bugzilla_api_key=$key"
""",
            "sh",
            method,
            path,
            data=json.dumps(data) if data else "",
        )
        raw, code = result.rsplit("\n", 1)
        body = json.loads(
            raw,
            object_pairs_hook=unique_object,
            parse_constant=finite_number,
            parse_float=finite_number,
        )
        if not isinstance(body, dict):
            raise ValueError(f"{method} {path}: expected an object")
        if code not in ("200", "201") or body.get("error") or body.get("faults"):
            error = body.get("code")
            raise RuntimeError(
                f"{method} {path}: HTTP {code if code.isdigit() else 'unknown'}, "
                f"Bugzilla {error if isinstance(error, int) else 'unknown'}"
            )
        return body

    def seed(self):
        post = self.request
        post("POST", "user", {"email": PEER, "password": uuid.uuid4().hex + "!Aa1"})
        post(
            "POST",
            "group",
            {"name": "scope", "description": "Experiment", "is_active": True},
        )
        for product in ("East", "West"):
            post(
                "POST",
                "product",
                {
                    "name": product,
                    "description": "Experiment",
                    "version": "1",
                    "is_open": True,
                },
            )
            for component in ("First", "Second"):
                post(
                    "POST",
                    "component",
                    {
                        "name": component,
                        "product": product,
                        "description": "Experiment",
                        "default_assignee": ADMIN,
                    },
                )
        run(
            *self.prefix,
            "mysql",
            "-u",
            "root",
            "bugs",
            data="""
INSERT INTO flagtypes (name,description,target_type,is_active,is_requestable,
                       is_requesteeble,is_multiplicable,sortkey)
VALUES ('review','Experiment','b',1,1,1,1,10);
INSERT INTO flaginclusions (type_id,product_id,component_id)
VALUES (LAST_INSERT_ID(),NULL,NULL);
INSERT INTO group_control_map
    (group_id,product_id,entry,membercontrol,othercontrol,canedit,editcomponents,editbugs,canconfirm)
SELECT g.id,p.id,0,1,1,1,0,1,1 FROM groups g JOIN products p
WHERE g.name='scope' AND p.name='East';
INSERT INTO versions (product_id,value) SELECT id,'2' FROM products WHERE name='East';
INSERT INTO milestones (product_id,value) SELECT id,'M2' FROM products WHERE name='East';
""",
        )
        run(
            *self.prefix,
            "perl",
            "-I.",
            "-MBugzilla",
            "-MBugzilla::Field",
            "-MBugzilla::Constants",
            "-e",
            """
Bugzilla::Field->create({name=>'cf_probe', description=>'Probe',
  custom=>1, buglist=>1, type=>FIELD_TYPE_FREETEXT});
use Bugzilla::Field::Choice;
my $field=Bugzilla::Field->create({name=>'cf_colors', description=>'Colors',
  custom=>1, buglist=>1, type=>FIELD_TYPE_MULTI_SELECT});
for my $name ('red, blue','red','blue','green') {
  Bugzilla::Field::Choice->type($field)->create({value=>$name, sortkey=>10});
}
""",
        )

    def new_bug(self):
        body = dict(
            product="East",
            component="First",
            version="1",
            summary="Before, original",
            description="Synthetic",
            platform="All",
            op_sys="All",
            priority="Normal",
            severity="normal",
        )
        return identifier(self.request("POST", "bug", body)["id"])

    def read(self, bug):
        path = f"bug/{bug}"
        result = self.request("GET", path)
        (row,) = checked_records(result["bugs"])
        if identifier(row["id"]) != bug:
            raise ValueError("Wrong snapshot ID")
        values = snapshot(row)
        comments = self.request("GET", path + "/comment")["bugs"][str(bug)]["comments"]
        values["comments"] = [
            [typed(c["is_private"], bool), comment_tags(c)]
            for c in checked_records(comments)
        ]
        (history,) = checked_records(self.request("GET", path + "/history")["bugs"])
        if identifier(history["id"]) != bug:
            raise ValueError("Wrong history ID")
        entries = Counter(
            tuple(typed(c[k], str) for k in ("field_name", "removed", "added"))
            for h in checked_records(history["history"])
            for c in checked_records(h["changes"])
        )
        return values, entries, timestamp(row["last_change_time"])

    def put(self, bug, payload):
        response = self.request("PUT", f"bug/{bug}", payload)
        changes = receipt(response["bugs"], bug)
        return changes, timestamp(response["bugs"][0]["last_change_time"])

    def prepare(self, case, forward, back, initial):
        print(case, file=sys.stderr, flush=True)
        bug = self.new_bug()
        if initial:
            self.put(bug, initial)
        peer = self.new_bug() if case in ("blocks", "depends_on", "dupe_of") else None
        if peer:
            forward = (
                {**forward, "dupe_of": peer}
                if case == "dupe_of"
                else {case: {"add": [peer]}}
            )
        if case == "comment_is_private":
            (comment,) = checked_records(
                self.request("GET", f"bug/{bug}/comment")["bugs"][str(bug)]["comments"]
            )
            cid = str(identifier(comment["id"]))
            forward = {case: {cid: True}}
            back = {case: {cid: False}}

        if case in ("blocks", "depends_on"):
            back = {case: {"remove": [peer]}}
        return bug, peer, forward, back

    def measure(self, case, forward, back, initial=None):
        bug, peer, forward, back = self.prepare(case, forward, back, initial)
        source = [self.read(bug)]
        target = [self.read(peer)] if peer else []
        if case == "reset_qa_contact" and source[0][0]["qa_contact"] != PEER:
            raise ValueError("QA fixture unavailable")
        receipts = []
        for step in range(2):
            if peer or step or initial:
                time.sleep(1.05)
            if step and case == "flags":
                back = {
                    "flags": [{"id": source[1][0]["flags"][0]["id"], "status": "X"}]
                }
            changes, clock = self.put(bug, back if step else forward)
            receipts.append(changes)
            source.append(self.read(bug))
            if clock != source[-1][2]:
                raise ValueError("Receipt timestamp differs from readback")
            if peer:
                target.append(self.read(peer))
        return summarize(case, receipts, source, target)


def summarize(case, receipts, source, target):
    result = {
        "case": case,
        "receipts": receipts,
        "values": differences(source),
        "history": history_delta(source),
    }
    if target:
        result.update(
            peer=differences(target),
            peer_history=history_delta(target),
            later=[source[i + 1][2] > max(source[i][2], target[i][2]) for i in (0, 1)],
            peer_later=[target[i + 1][2] > target[i][2] for i in (0, 1)],
        )
        if not all(result["later"]):
            raise ValueError("Inconclusive linked clock sample")
    return result


def typed(value, *types):
    # bool is a subclass of int in Python, but they are distinct on the wire.
    if type(value) not in types:
        raise ValueError("Unexpected JSON field type")
    return value


def flag_values(value):
    return [
        {
            "id": identifier(f["id"]),
            **{k: typed(f[k], str) for k in ("name", "status", "requestee", "setter")},
        }
        for f in checked_records(value)
    ]


TEXT = """assigned_to cf_probe component op_sys platform priority product qa_contact
resolution severity status summary target_milestone url version whiteboard""".split()
BOOLEANS = "is_cc_accessible is_creator_accessible is_confirmed is_open".split()
TIMES = "estimated_time remaining_time actual_time".split()
STRINGS = "alias cc cf_colors groups keywords see_also".split()
LINKS = ("blocks", "depends_on")


def snapshot(row):
    values = {k: typed(row[k], str) for k in TEXT}
    values.update({k: typed(row[k], bool) for k in BOOLEANS})
    values.update({k: typed(row[k], int, float) for k in TIMES})
    values.update({k: [typed(v, str) for v in typed(row[k], list)] for k in STRINGS})
    values.update({k: [identifier(v) for v in typed(row[k], list)] for k in LINKS})
    values["dupe_of"] = None if row["dupe_of"] is None else identifier(row["dupe_of"])
    values["deadline"] = typed(row["deadline"], str, type(None))
    values["flags"] = flag_values(row["flags"])
    return values


def differences(samples):
    values = {}
    for key in samples[0][0]:
        triple = [s[0][key] for s in samples]
        if len({json.dumps(v, sort_keys=True, allow_nan=False) for v in triple}) > 1:
            values[key] = triple
    return values


def history_delta(samples):
    if any(a[1] - b[1] for a, b in zip(samples, samples[1:])):
        raise ValueError("Earlier history disappeared or merged")
    return [sorted((b[1] - a[1]).elements()) for a, b in zip(samples, samples[1:])]


def cases():
    scalars = {
        "summary": ("After, revised", "Before, original"),
        "whiteboard": ("one, two", ""),
        "url": ("https://example.org/a,b", ""),
        "cf_probe": ("red, blue", ""),
        "priority": ("High", "Normal"),
        "severity": ("major", "normal"),
        "platform": ("PC", "All"),
        "op_sys": ("Linux", "All"),
        "version": ("2", "1"),
        "target_milestone": ("M2", "---"),
        "assigned_to": (PEER, ADMIN),
        "qa_contact": (PEER, ""),
        "estimated_time": (2.5, 0),
        "remaining_time": (1.25, 0),
        "deadline": ("2030-05-07", ""),
        "component": ("Second", "First"),
        "status": ("IN_PROGRESS", "CONFIRMED"),
        "cclist_accessible": (False, True),
        "reporter_accessible": (False, True),
    }
    for key, (new, old) in scalars.items():
        yield key, {key: new}, {key: old}
    for name, colors in (("cf_colors", ["red, blue"]), ("cf_split", ["red", "blue"])):
        yield (
            name,
            {"cf_colors": ["green"]},
            {"cf_colors": colors},
            {"cf_colors": colors},
        )
    yield "alias", {"alias": "new-name"}, {"alias": "old-name"}, {"alias": "old-name"}
    for key, items in {
        "cc": [PEER],
        "keywords": ["fix-needed"],
        "groups": ["scope"],
        "see_also": ["https://github.com/example/example/issues/123"],
    }.items():
        yield key, {key: {"add": items}}, {key: {"remove": items}}
    for key in ("blocks", "depends_on", "comment_is_private"):
        yield key, {}, {}
    for key in ("assigned_to", "qa_contact"):
        yield "reset_" + key, {"reset_" + key: True}, {key: PEER}, {key: PEER}
    yield "flags", {"flags": [{"name": "review", "status": "?", "requestee": PEER}]}, {}
    yield (
        "resolution",
        {"status": "RESOLVED", "resolution": "FIXED"},
        {"status": "CONFIRMED", "resolution": ""},
    )
    yield (
        "dupe_of",
        {"status": "RESOLVED", "resolution": "DUPLICATE"},
        {"status": "CONFIRMED", "resolution": ""},
    )
    yield (
        "product",
        {"product": "West", "component": "Second", "version": "1"},
        {"product": "East", "component": "First", "version": "1"},
        {"groups": {"add": ["scope"]}},
    )
    yield (
        "work_time",
        {"work_time": 1, "comment": {"body": "Worked"}},
        {"work_time": -1, "comment": {"body": "Correction"}},
    )
    yield (
        "comment",
        {"comment": {"body": "Note"}, "comment_tags": ["triage"]},
        {"comment": {"body": "Correction"}},
    )
    yield (
        "minor_update",
        {"minor_update": True, "whiteboard": "minor"},
        {"whiteboard": ""},
    )


def experiment(version, image):
    if version not in ("bz50", "bz52", "bz53") or not re.fullmatch(
        "[a-f0-9]{64}", image
    ):
        raise ValueError("Supply bz50, bz52 or bz53 and the full local image ID")
    with fixture(version, image) as probe:
        observed = probe.request("GET", "version")["version"]
        if not isinstance(observed, str) or observed.split(".")[:2] != [
            "5",
            version[-1],
        ]:
            raise ValueError("Unexpected Bugzilla version")
        probe.seed()
        fields = probe.request("GET", "field/bug")["fields"]
        names = sorted(typed(f["name"], str) for f in checked_records(fields))
        if not {"cf_probe", "cf_colors"} <= set(names) or len(set(names)) != len(names):
            raise ValueError("Check the fixture field catalogue")
        rows = [{"version": observed, "catalogue": names}]
        rows.extend(probe.measure(*args) for args in cases())
        return rows


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("Usage: python undo.py bz50|bz52|bz53 IMAGE_ID")
    try:
        records = experiment(*sys.argv[1:])
    except (
        OSError,
        RuntimeError,
        ValueError,
        KeyError,
        TypeError,
        IndexError,
        subprocess.TimeoutExpired,
    ) as error:
        sys.exit(
            f"{type(error).__name__}: inspect fixture version, setup and REST responses. "
            f"{error if isinstance(error, RuntimeError) else ''}"
        )
    for item in records:
        print(json.dumps(item, sort_keys=True, separators=(",", ":")))
