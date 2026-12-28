"""Offline checks for the synthetic REST measurements."""

import json
import unittest
from collections import Counter
from pathlib import Path
from unittest.mock import patch

from undo import (
    SETUP,
    Probe,
    comment_tags,
    differences,
    experiment,
    fixture,
    receipt,
    summarize,
)

EXPECTED = set(
    """
summary whiteboard url cf_probe priority severity platform op_sys version target_milestone
assigned_to qa_contact estimated_time remaining_time deadline component status cclist_accessible
reporter_accessible cf_colors cf_split alias cc keywords groups see_also blocks depends_on
comment_is_private reset_assigned_to reset_qa_contact flags resolution dupe_of product work_time
comment minor_update
""".split()
)


def sample_row():
    text = """assigned_to cf_probe component op_sys platform priority product qa_contact
resolution severity status summary target_milestone url version whiteboard""".split()
    row: dict[str, object] = dict.fromkeys(text, "")
    row.update(
        id=1, last_change_time="2026-12-28T12:00:00Z", deadline=None, dupe_of=None
    )
    row.update(dict.fromkeys("estimated_time remaining_time actual_time".split(), 0))
    row.update(
        dict.fromkeys(
            "is_cc_accessible is_creator_accessible is_confirmed is_open".split(), True
        )
    )
    lists = "alias cc cf_colors flags groups keywords see_also blocks depends_on"
    for field in lists.split():
        row[field] = []
    return row


def snapshot_responses(row, comments, history):
    return [
        {"bugs": [row]},
        {"bugs": {"1": {"comments": comments}}},
        {"bugs": [{"id": 1, "history": history}]},
    ]


class Measurements(unittest.TestCase):
    def test_probes(self):
        for version in ("bz50", "bz52", "bz53"):
            with self.subTest(version=version):
                path = Path(__file__).with_name(version + ".jsonl")
                self.assertTrue(path.is_file(), "Missing experiment results")
                header, *rows = map(json.loads, path.read_text().splitlines())
                self.assertTrue(header["version"].startswith("5." + version[-1]))
                self.assertIn("cf_probe", header["catalogue"])
                probes = {row["case"]: row for row in rows}
                self.assertEqual(len(rows), len(probes))
                self.assertEqual(set(probes), EXPECTED)
                self.assertIn("cf_colors", header["catalogue"])
                self.check_side_effects(probes)
                expected_tags = ["triage"] if version == "bz53" else []
                self.assertEqual(
                    probes["comment"]["values"]["comments"][1][1][1], expected_tags
                )
                self.check_safe_scalars(probes)
                for row in rows:
                    self.assertTrue(row["values"], row["case"])
                    self.assertEqual(len(row["receipts"]), 2)
                    self.assertEqual(len(row["history"]), 2)
                for key in ("summary", "whiteboard", "cf_probe"):
                    before, edited, restored = probes[key]["values"][key]
                    self.assertIn(",", edited)
                    self.assertNotEqual(before, edited)
                    self.assertEqual(before, restored)
                    pair = probes[key]["receipts"][0][key]
                    self.assertEqual(pair, [before, edited])
                for key, peer in (("blocks", "depends_on"), ("depends_on", "blocks")):
                    row = probes[key]
                    self.assertEqual(row["later"], [True, True])
                    self.assertEqual(len(row["peer_later"]), 2)
                    for values in (row["values"][key], row["peer"][peer]):
                        self.assertEqual(values[0], [])
                        self.assertEqual(len(values[1]), 1)
                        self.assertEqual(values[2], [])
                self.assertEqual(
                    probes["flags"]["values"]["flags"][1][0]["requestee"],
                    "peer@test.bzr",
                )

    def check_safe_scalars(self, probes):
        for field in (
            "summary",
            "whiteboard",
            "url",
            "priority",
            "severity",
            "platform",
            "op_sys",
        ):
            result = probes[field]
            self.assertEqual(set(result["values"]), {field})
            before, after, restored = result["values"][field]
            self.assertEqual(before, restored)
            self.assertNotEqual(before, after)
            self.assertEqual(
                result["receipts"], [{field: [before, after]}, {field: [after, before]}]
            )
            self.assertEqual(
                result["history"], [[[field, before, after]], [[field, after, before]]]
            )

    def check_side_effects(self, probes):
        one, two = probes["cf_colors"], probes["cf_split"]
        self.assertNotEqual(
            one["values"]["cf_colors"][0], two["values"]["cf_colors"][0]
        )
        self.assertEqual(one["receipts"][1], two["receipts"][1])
        self.assertEqual(probes["product"]["values"]["groups"], [["scope"], [], []])
        self.assertEqual(probes["flags"]["values"]["cc"][-1], ["peer@test.bzr"])
        self.assertEqual(probes["comment_is_private"]["receipts"], [{}, {}])
        self.assertEqual(probes["work_time"]["values"]["remaining_time"], [0, 0, 1])
        self.assertEqual(probes["dupe_of"]["peer_later"], [True, False])
        for direction in ("blocks", "depends_on"):
            self.assertEqual(probes[direction]["peer_later"], [True, True])
            self.assertTrue(all(probes[direction]["peer_history"]))

    def test_reject_invalid_row(self):
        row = {
            "id": 1,
            "last_change_time": "2026-10-12T10:00:00Z",
            "changes": {
                "summary": {"added": "a", "removed": "b"},
                "priority": {"added": 2, "removed": "1"},
            },
        }
        for bad in (
            [row],
            [],
            [row, row],
            [{**row, "changes": {}, "id": 2}],
            [{**row, "changes": {}, "last_change_time": "no"}],
        ):
            with self.assertRaises(ValueError):
                receipt(bad, 1)

    def test_reject_ambiguous_json_and_invalid_clock(self):
        valid = (
            '{"bugs":[{"id":1,"last_change_time":"2026-01-02T02:00:00Z",'
            '"changes":{"summary":{"removed":"x","added":"y"}}}]}'
        )
        for raw in (
            valid.replace('"id":1', '"id":2,"id":1'),
            valid.replace('"removed"', '"removed":"z","removed"'),
            valid.replace('"bugs"', '"error":true,"error":false,"bugs"'),
            valid.replace("01-02T02:00:00", "1-2T2:0:0"),
            *(
                valid.replace('"bugs"', f'"extra":{n},"bugs"')
                for n in ("NaN", "Infinity", "-Infinity", "1e400")
            ),
        ):
            with (
                self.subTest(raw=raw),
                patch("undo.run", return_value=raw + "\n200"),
                self.assertRaises(ValueError),
            ):
                Probe("unused", "unused").put(1, {"summary": "y"})

    def test_missing_comment_tags_are_not_empty(self):
        row = sample_row()
        comments = [{"is_private": False}, {"is_private": False, "tags": []}]
        with patch.object(
            Probe,
            "request",
            side_effect=snapshot_responses(row, comments, []),
        ):
            snapshot, _, _ = Probe("unused", "unused").read(1)
            self.assertEqual(snapshot["comments"], [[False, None], [False, []]])

        for invalid in (None, "triage", [1]):
            with self.assertRaises(ValueError):
                comment_tags({"tags": invalid})

    def test_reject_malformed_collections(self):
        for invalid in ({}, "", [None]):
            row = sample_row()
            for field in ("flags", "comments", "history", "changes"):
                entries: dict[str, object] = {
                    "flags": [],
                    "comments": [],
                    "history": [],
                    "changes": [],
                }
                entries[field] = invalid
                row["flags"] = entries["flags"]
                history = (
                    entries["history"]
                    if field == "history"
                    else [{"changes": entries["changes"]}]
                )
                responses = snapshot_responses(row, entries["comments"], history)
                with (
                    self.subTest(field=field, invalid=invalid),
                    patch.object(Probe, "request", side_effect=responses),
                    self.assertRaisesRegex(ValueError, "records"),
                ):
                    Probe("unused", "unused").read(1)

    def test_invalid_snapshot_evidence(self):
        for patch_row in (
            {"groups": {}},
            {"alias": [False]},
            {"blocks": [True]},
            {"summary": None},
            {"estimated_time": False},
            {"is_open": 1},
            {"deadline": 1},
            {"dupe_of": False},
            {
                "flags": [
                    {
                        "id": 1,
                        "name": "review",
                        "requestee": 5,
                        "setter": "x",
                        "status": "?",
                    }
                ]
            },
        ):
            responses = snapshot_responses(sample_row() | patch_row, [], [])
            with (
                self.subTest(change=patch_row),
                patch.object(Probe, "request", side_effect=responses),
                self.assertRaises(ValueError),
            ):
                Probe("unused", "unused").read(1)

    def test_invalid_associated_evidence(self):
        for privacy, removed in [(0, "x"), (True, 1)]:
            change = {"field_name": "summary", "removed": removed, "added": "y"}
            responses = snapshot_responses(
                sample_row(), [{"is_private": privacy}], [{"changes": [change]}]
            )
            with (
                self.subTest(privacy=privacy, removed=removed),
                patch.object(Probe, "request", side_effect=responses),
                self.assertRaises(ValueError),
            ):
                Probe("unused", "unused").read(1)

    def test_snapshot_types(self):
        samples = [
            ({"is_open": value, "nested": [value]}, None, None)
            for value in (True, 1, True)
        ]
        self.assertEqual(set(differences(samples)), {"is_open", "nested"})

    def test_reject_nonlocal_input(self):
        for version, image in (("bz50", "remote:latest"), ("other", "a" * 64)):
            with self.assertRaises(ValueError):
                experiment(version, image)

    def test_reject_incomplete_or_misidentified_response(self):
        with self.assertRaises(ValueError):
            receipt(
                [
                    {
                        "id": True,
                        "changes": {},
                        "last_change_time": "2026-12-28T12:00:00Z",
                    }
                ],
                1,
            )
        for raw in (
            "{}\n202",
            '{"error":true}\n200',
            '{"faults":[{}]}\n200',
            "{}\n500",
            "no\n200",
        ):
            with (
                patch("undo.run", return_value=raw),
                self.assertRaises((ValueError, RuntimeError)),
            ):
                Probe("unused", "unused").request("GET", "version")

    def test_cleanup_after_probe_failure(self):
        identity = ["id", "a" * 64]
        with (
            patch("undo.instance", side_effect=[None, identity, identity]),
            patch("undo.run", return_value="podman") as run,
        ):
            with self.assertRaisesRegex(ValueError, "probe failed"):
                with fixture("bz50", identity[1]):
                    raise ValueError("probe failed")
            self.assertEqual(run.call_args.args, (SETUP, "stop"))

    def test_inconclusive_measurement(self):
        sample = ({}, Counter(), 1)
        with self.assertRaisesRegex(ValueError, "Inconclusive"):
            summarize("blocks", [{}, {}], [sample] * 3, [sample] * 3)
