"""Tests for runner_retry.py, the runner capacity retry of runner-retry.yml.

The fixtures in runner_retry_fixtures/ are real workflow runs of
115dkk/Impulcifer-pip313, trimmed to the fields the script reads:

- capacity_single: Rust run 48310582279, attempt 12. cargo test (macos-latest)
  was cancelled without a runner (9-10 December 2026).
- capacity_release: Release 3.x run 48310582656, attempt 1. The macOS app and
  the macOS wheel were cancelled without a runner; the release jobs after them
  were skipped.
- capacity_nov17: Rust run 44175338220, attempt 1, the same loss on 17 November.
- success: run 48310582279, attempt 13, after the runner came back.
- real_failure, real_failure_b: Rust pull request runs whose tests failed.
- concurrency_cancel: a Rust pull request run cancelled by its concurrency
  group when a newer push arrived.

WorkflowListTests also checks, inside a repository, that runner-retry.yml
watches every workflow that has a job on a GitHub-hosted macOS runner, so a new
macOS workflow cannot be left out of the retry.

Runs with unittest or pytest.
"""

from __future__ import annotations

import copy
import importlib.util
import json
import re
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPTS = (
    HERE if (HERE / "runner_retry.py").exists() else HERE.parent / ".github" / "scripts"
)
FIXTURES = SCRIPTS / "runner_retry_fixtures"
REPO = next(
    (
        p
        for p in HERE.parents
        if (p / ".github" / "workflows" / "runner-retry.yml").exists()
    ),
    None,
)

_spec = importlib.util.spec_from_file_location(
    "runner_retry", SCRIPTS / "runner_retry.py"
)
runner_retry = importlib.util.module_from_spec(_spec)
# dataclasses look the module up by name while the class is built.
sys.modules[_spec.name] = runner_retry
_spec.loader.exec_module(runner_retry)


def load(name: str):
    data = json.loads((FIXTURES / f"{name}.json").read_text(encoding="utf-8"))
    annotations = {k: [a["message"] for a in v] for k, v in data["annotations"].items()}
    return data["run"], data["jobs"], annotations


def must_not_call():
    raise AssertionError("called although the decision did not need it")


class DecideTests(unittest.TestCase):
    def test_capacity_loss_is_re_run(self):
        run, jobs, ann = load("capacity_single")
        d = runner_retry.decide(run, jobs, ann)
        self.assertEqual(d.action, "retry")
        self.assertEqual(d.jobs, ["cargo test (macos-latest)"])

    def test_release_run_re_runs_both_macos_jobs_and_nothing_else(self):
        run, jobs, ann = load("capacity_release")
        d = runner_retry.decide(run, jobs, ann)
        self.assertEqual(d.action, "retry")
        self.assertEqual(
            sorted(d.jobs), ["Python wheels (macos-latest)", "macOS (Tauri app + dmg)"]
        )

    def test_november_loss_is_re_run(self):
        run, jobs, ann = load("capacity_nov17")
        self.assertEqual(runner_retry.decide(run, jobs, ann).action, "retry")

    def test_success_needs_nothing(self):
        run, jobs, ann = load("success")
        d = runner_retry.decide(run, jobs, ann, must_not_call, must_not_call)
        self.assertEqual(d.action, "done")

    def test_failed_tests_are_left_alone(self):
        for name in ("real_failure", "real_failure_b"):
            with self.subTest(name):
                run, jobs, ann = load(name)
                d = runner_retry.decide(run, jobs, ann, must_not_call, must_not_call)
                self.assertEqual(d.action, "leave")
                self.assertTrue(d.jobs)

    def test_concurrency_cancel_is_left_alone(self):
        run, jobs, ann = load("concurrency_cancel")
        d = runner_retry.decide(run, jobs, ann, must_not_call, must_not_call)
        self.assertEqual(d.action, "leave")
        self.assertIn("cargo test (ubuntu-latest) (cancelled)", d.jobs)

    def test_cancel_without_the_annotation_is_left_alone(self):
        run, jobs, ann = load("capacity_single")
        ann = {
            k: [m for m in v if runner_retry.NOT_ACQUIRED not in m]
            for k, v in ann.items()
        }
        self.assertEqual(runner_retry.decide(run, jobs, ann).action, "leave")

    def test_capacity_loss_beside_a_real_failure_is_left_alone(self):
        run, jobs, ann = load("capacity_single")
        jobs = copy.deepcopy(jobs)
        other = next(j for j in jobs if j["conclusion"] == "success")
        other["conclusion"] = "failure"
        ann[runner_retry.check_run_id(other)] = ["Process completed with exit code 1."]
        d = runner_retry.decide(run, jobs, ann, must_not_call, must_not_call)
        self.assertEqual(d.action, "leave")
        self.assertEqual(d.jobs, [f"{other['name']} (failure)"])

    def test_failure_without_a_failed_job_is_left_alone(self):
        run, jobs, ann = load("success")
        run = dict(run, conclusion="failure")
        self.assertEqual(runner_retry.decide(run, jobs, ann).action, "leave")

    def test_superseded_run_is_left_alone(self):
        run, jobs, ann = load("capacity_single")
        d = runner_retry.decide(run, jobs, ann, lambda: True, must_not_call)
        self.assertEqual(d.action, "leave")
        self.assertIn("newer run", d.reason)

    def test_closed_pull_request_is_left_alone(self):
        run, jobs, ann = load("capacity_single")
        d = runner_retry.decide(run, jobs, ann, lambda: False, lambda: False)
        self.assertEqual(d.action, "leave")
        self.assertIn("closed", d.reason)

    def test_open_or_unknown_pull_request_is_re_run(self):
        run, jobs, ann = load("capacity_single")
        for state in (True, None):
            with self.subTest(state):
                d = runner_retry.decide(
                    run, jobs, ann, lambda: False, lambda s=state: s
                )
                self.assertEqual(d.action, "retry")

    def test_fifty_re_runs_then_stop(self):
        run, jobs, ann = load("capacity_single")
        last = dict(run, run_attempt=runner_retry.MAX_ATTEMPT - 1)
        self.assertEqual(runner_retry.decide(last, jobs, ann).action, "retry")
        spent = dict(run, run_attempt=runner_retry.MAX_ATTEMPT)
        self.assertEqual(runner_retry.decide(spent, jobs, ann).action, "cap")
        self.assertEqual(runner_retry.MAX_ATTEMPT, 51)

    def test_description_names_the_run_and_jobs(self):
        run, jobs, ann = load("capacity_single")
        text = runner_retry.decide(run, jobs, ann).describe(run)
        self.assertTrue(text.startswith("Run 48310582279 attempt 12: re-run, because"))
        self.assertIn("cargo test (macos-latest)", text)


class WaitTests(unittest.TestCase):
    def test_first_five_losses_are_re_run_at_once(self):
        self.assertEqual([runner_retry.wait_minutes(a) for a in range(1, 6)], [0] * 5)

    def test_wait_grows_to_thirty_minutes(self):
        self.assertEqual(
            [runner_retry.wait_minutes(a) for a in range(6, 13)],
            [5, 10, 15, 20, 25, 30, 30],
        )

    def test_fifty_re_runs_cover_more_than_a_day(self):
        # Each lost attempt also spends about 15 minutes in the queue.
        waits = sum(
            runner_retry.wait_minutes(a) for a in range(1, runner_retry.MAX_ATTEMPT)
        )
        span_hours = (waits + 15 * (runner_retry.MAX_ATTEMPT - 1)) / 60
        self.assertGreater(span_hours, 30)

    def test_longest_wait_fits_inside_the_handoff_margin(self):
        longest = max(
            runner_retry.wait_minutes(a) for a in range(1, runner_retry.MAX_ATTEMPT)
        )
        self.assertLess(longest * 60, runner_retry.HANDOFF_MARGIN_SECONDS)


class FakeGitHub:
    """Plays a run through attempts given as fixture names."""

    def __init__(self, attempts, superseded=False):
        self.attempts = list(attempts)
        self.index = 0
        self.reruns = []
        self.dispatches = []
        self._superseded = superseded

    def _current(self):
        run, jobs, ann = load(self.attempts[self.index])
        return dict(run, run_attempt=self.index + 1), jobs, ann

    def run(self, run_id, attempt=None):
        return self._current()[0]

    def jobs(self, run_id, attempt):
        return self._current()[1]

    def annotations(self, check_run):
        return self._current()[2].get(check_run, [])

    def superseded(self, run):
        return self._superseded

    def pr_open(self, run):
        return None

    def rerun_failed_jobs(self, run_id, attempt):
        assert attempt == self.index + 1, (
            "re-run asked for an attempt that is not the latest"
        )
        self.reruns.append(attempt)
        self.index += 1
        return True

    def dispatch(self, workflow_file, ref, run_id):
        self.dispatches.append((workflow_file, ref, run_id))


class Clock:
    def __init__(self):
        self.now = 0.0
        self.sleeps = []

    def sleep(self, seconds):
        self.sleeps.append(seconds)
        self.now += seconds

    def __call__(self):
        return self.now


class FollowTests(unittest.TestCase):
    def setUp(self):
        # Keep the follower's report lines out of the test output.
        self.lines = []
        self._report = runner_retry.report
        runner_retry.report = self.lines.append

    def tearDown(self):
        runner_retry.report = self._report

    def follow(self, gh, clock):
        return runner_retry.follow(
            gh, 1, "runner-retry.yml", "master", clock.sleep, clock
        )

    def test_re_runs_until_the_jobs_get_runners(self):
        gh = FakeGitHub(["capacity_single", "capacity_single", "success"])
        clock = Clock()
        self.assertEqual(self.follow(gh, clock), 0)
        self.assertEqual(gh.reruns, [1, 2])
        self.assertEqual(gh.dispatches, [])

    def test_waits_for_a_running_attempt(self):
        gh = FakeGitHub(["capacity_single"])
        polls = {"n": 0}
        real_run = gh.run

        def run(run_id, attempt=None):
            polls["n"] += 1
            if polls["n"] <= 2:
                r = real_run(run_id)
                return dict(r, status="queued", conclusion=None)
            return dict(real_run(run_id), conclusion="success")

        gh.run = run
        clock = Clock()
        gh.jobs = lambda run_id, attempt: []
        self.assertEqual(self.follow(gh, clock), 0)
        self.assertEqual(clock.sleeps[:2], [runner_retry.POLL_SECONDS] * 2)
        self.assertEqual(gh.reruns, [])

    def test_leaves_a_real_failure_without_re_running(self):
        gh = FakeGitHub(["real_failure"])
        self.assertEqual(self.follow(gh, Clock()), 0)
        self.assertEqual(gh.reruns, [])

    def test_superseded_run_is_not_re_run(self):
        gh = FakeGitHub(["capacity_single"], superseded=True)
        self.assertEqual(self.follow(gh, Clock()), 0)
        self.assertEqual(gh.reruns, [])

    def test_stops_with_an_error_when_the_re_runs_are_used_up(self):
        gh = FakeGitHub(["capacity_single"])
        gh.index = runner_retry.MAX_ATTEMPT - 1
        gh.attempts = ["capacity_single"] * runner_retry.MAX_ATTEMPT
        self.assertEqual(self.follow(gh, Clock()), 1)
        self.assertEqual(gh.reruns, [])

    def test_waits_longer_after_five_losses(self):
        gh = FakeGitHub(["capacity_single"] * 7 + ["success"])
        clock = Clock()
        self.assertEqual(self.follow(gh, clock), 0)
        self.assertEqual(gh.reruns, [1, 2, 3, 4, 5, 6, 7])
        self.assertIn(5 * 60, clock.sleeps)
        self.assertIn(10 * 60, clock.sleeps)

    def test_does_not_re_run_an_attempt_someone_else_started(self):
        gh = FakeGitHub(["capacity_single"] * 6 + ["success"])
        gh.index = 5  # attempt 6: the script waits 5 minutes first
        clock = Clock()
        original_sleep = clock.sleep

        def sleep(seconds):
            original_sleep(seconds)
            if seconds == 5 * 60:
                gh.index += 1  # a person re-ran the run during the wait

        clock.sleep = sleep
        self.assertEqual(
            runner_retry.follow(gh, 1, "runner-retry.yml", "master", sleep, clock), 0
        )
        self.assertEqual(gh.reruns, [])

    def test_stops_following_a_run_waiting_for_a_person(self):
        for status in sorted(runner_retry.WAITING_FOR_PEOPLE):
            with self.subTest(status):
                gh = FakeGitHub(["capacity_single"])
                real_run = gh.run
                gh.run = lambda run_id, attempt=None, r=real_run, s=status: dict(
                    r(run_id), status=s
                )
                self.assertEqual(self.follow(gh, Clock()), 0)
                self.assertEqual(gh.reruns, [])

    def test_newer_run_during_the_wait_cancels_the_re_run(self):
        gh = FakeGitHub(["capacity_single"] * 7)
        gh.index = 5  # attempt 6: the script waits 5 minutes first
        clock = Clock()
        original_sleep = clock.sleep

        def sleep(seconds):
            original_sleep(seconds)
            if seconds == 5 * 60:
                gh._superseded = True  # a newer push arrived during the wait

        self.assertEqual(
            runner_retry.follow(gh, 1, "runner-retry.yml", "master", sleep, clock), 0
        )
        self.assertEqual(gh.reruns, [])

    def failing_reruns(self, gh, failures):
        """Make the first ``failures`` re-run requests fail transiently."""
        real = gh.rerun_failed_jobs
        left = {"n": failures}

        def rerun(run_id, attempt):
            if left["n"]:
                left["n"] -= 1
                gh.failed_requests = getattr(gh, "failed_requests", 0) + 1
                raise runner_retry.ApiError("HTTP 502", True)
            return real(run_id, attempt)

        gh.rerun_failed_jobs = rerun

    def test_failed_request_is_asked_again_after_judging_again(self):
        gh = FakeGitHub(["capacity_single", "success"])
        self.failing_reruns(gh, 2)
        clock = Clock()
        self.assertEqual(self.follow(gh, clock), 0)
        self.assertEqual(gh.reruns, [1])
        self.assertEqual(gh.failed_requests, 2)
        self.assertEqual(clock.sleeps[:2], [10, 20])

    def test_newer_run_after_a_failed_request_cancels_the_re_run(self):
        gh = FakeGitHub(["capacity_single"] * 2)
        self.failing_reruns(gh, 1)
        clock = Clock()
        original_sleep = clock.sleep

        def sleep(seconds):
            original_sleep(seconds)
            if seconds == 10:
                gh._superseded = True  # a newer push arrived after the failure

        self.assertEqual(
            runner_retry.follow(gh, 1, "runner-retry.yml", "master", sleep, clock), 0
        )
        self.assertEqual(gh.reruns, [])

    def test_gives_up_after_repeated_failed_requests(self):
        gh = FakeGitHub(["capacity_single"] * 2)
        self.failing_reruns(gh, runner_retry.RERUN_TRIES)
        with self.assertRaises(runner_retry.ApiError):
            self.follow(gh, Clock())
        self.assertEqual(gh.failed_requests, runner_retry.RERUN_TRIES)
        self.assertEqual(gh.reruns, [])

    def test_refused_request_is_not_asked_again(self):
        gh = FakeGitHub(["capacity_single"] * 2)

        def refused(run_id, attempt):
            gh.failed_requests = getattr(gh, "failed_requests", 0) + 1
            raise runner_retry.ApiError("HTTP 403", False)

        gh.rerun_failed_jobs = refused
        with self.assertRaises(runner_retry.ApiError):
            self.follow(gh, Clock())
        self.assertEqual(gh.failed_requests, 1)

    def test_hands_over_before_the_job_time_limit(self):
        gh = FakeGitHub(["capacity_single"] * runner_retry.MAX_ATTEMPT)
        clock = Clock()
        self.assertEqual(self.follow(gh, clock), 0)
        self.assertEqual(gh.dispatches, [("runner-retry.yml", "master", 1)])
        self.assertTrue(gh.reruns)
        self.assertLess(clock.now, runner_retry.HANDOFF_SECONDS)


class ClientTests(unittest.TestCase):
    """GitHub methods whose logic goes beyond one request."""

    def client(self, responses):
        gh = runner_retry.GitHub("o/r", "token")
        calls = []

        def request(method, path, body=None, retry=True):
            calls.append((method, path, retry))
            answer = responses.pop(0)
            if isinstance(answer, Exception):
                raise answer
            return answer

        gh.request = request
        gh.sleep = lambda seconds: None
        return gh, calls

    def test_open_pull_request_is_found_from_the_commit(self):
        run, _, _ = load("real_failure")  # its pull_requests list is empty
        self.assertEqual(run["pull_requests"], [])
        head = {"ref": run["head_branch"], "repo": {"id": 1}}
        gh, calls = self.client([[{"state": "open", "head": head}]])
        self.assertTrue(gh.pr_open(dict(run, head_repository={"id": 1})))
        self.assertEqual(calls[0][1], f"commits/{run['head_sha']}/pulls?per_page=100")

    def test_closed_or_unknown_pull_request_is_not_open(self):
        run, _, _ = load("real_failure")
        head = {"ref": run["head_branch"], "repo": {"id": 1}}
        for answer in ([{"state": "closed", "head": head}], []):
            with self.subTest(answer):
                gh, _ = self.client([answer])
                self.assertFalse(gh.pr_open(run))

    def test_open_pull_request_from_another_branch_does_not_count(self):
        # The same commit opened again from another branch (or another fork)
        # keeps an open pull request after the run's own one is closed.
        run, _, _ = load("real_failure")
        run = dict(run, head_repository={"id": 1})
        branch = {"ref": "copy", "repo": {"id": 1}}
        fork = {"ref": run["head_branch"], "repo": {"id": 2}}
        for head in (branch, fork):
            with self.subTest(head):
                gh, _ = self.client([[{"state": "open", "head": head}]])
                self.assertFalse(gh.pr_open(run))

    def test_push_run_has_no_pull_request(self):
        run, _, _ = load("capacity_single")
        gh, calls = self.client([])
        self.assertIsNone(gh.pr_open(run))
        self.assertEqual(calls, [])

    def test_newer_run_from_the_same_repository_supersedes(self):
        run, _, _ = load("capacity_single")
        run = dict(run, head_repository={"id": 1})
        newer = {"run_number": run["run_number"] + 1, "head_repository": {"id": 1}}
        gh, calls = self.client([{"workflow_runs": [newer]}])
        self.assertTrue(gh.superseded(run))
        self.assertIn("branch=master", calls[0][1])
        self.assertIn("event=push", calls[0][1])

    def test_newer_run_from_another_fork_does_not_supersede(self):
        run, _, _ = load("real_failure")
        run = dict(run, head_repository={"id": 1})
        other = {"run_number": run["run_number"] + 1, "head_repository": {"id": 2}}
        older = {"run_number": run["run_number"] - 1, "head_repository": {"id": 1}}
        gh, _ = self.client([{"workflow_runs": [other, older]}])
        self.assertFalse(gh.superseded(run))

    def test_newer_run_on_a_later_page_supersedes(self):
        # Another fork's pull requests from a branch of the same name fill the
        # first page; this repository's newer run is on the second.
        run, _, _ = load("real_failure")
        run = dict(run, head_repository={"id": 1})
        number = run["run_number"]
        others = [
            {"run_number": number + 200 - i, "head_repository": {"id": 2}}
            for i in range(100)
        ]
        ours = {"run_number": number + 1, "head_repository": {"id": 1}}
        gh, calls = self.client([{"workflow_runs": others}, {"workflow_runs": [ours]}])
        self.assertTrue(gh.superseded(run))
        self.assertIn("page=2", calls[1][1])

    def test_pages_stop_at_an_older_run(self):
        run, _, _ = load("real_failure")
        run = dict(run, head_repository={"id": 1})
        number = run["run_number"]
        page = [
            {"run_number": number + 99 - i, "head_repository": {"id": 2}}
            for i in range(100)
        ]  # ends with this run's own number
        gh, calls = self.client([{"workflow_runs": page}])
        self.assertFalse(gh.superseded(run))
        self.assertEqual(len(calls), 1)

    def test_lost_answer_to_a_re_run_is_not_sent_again(self):
        run, _, _ = load("capacity_single")
        lost = runner_retry.ApiError("timed out", True)
        started = dict(run, run_attempt=13, status="queued")
        gh, calls = self.client([run, lost, started])
        self.assertTrue(gh.rerun_failed_jobs(run["id"], 12))
        self.assertEqual([c[0] for c in calls], ["GET", "POST", "GET"])
        self.assertFalse(calls[1][2], "the re-run must not be retried blindly")

    def test_failed_re_run_is_raised_while_the_attempt_stands(self):
        # The caller judges the run again before asking again.
        run, _, _ = load("capacity_single")
        lost = runner_retry.ApiError("HTTP 502", True)
        gh, calls = self.client([run, lost, run])
        with self.assertRaises(runner_retry.ApiError):
            gh.rerun_failed_jobs(run["id"], 12)
        self.assertEqual([c[0] for c in calls], ["GET", "POST", "GET"])

    def test_no_request_when_another_attempt_began_after_the_judgement(self):
        # GitHub re-runs the latest attempt, so a re-run judged on attempt 12
        # must not reach an attempt 13 that someone started and that failed.
        run, _, _ = load("capacity_single")
        theirs = dict(run, run_attempt=13, status="completed", conclusion="failure")
        gh, calls = self.client([theirs])
        self.assertFalse(gh.rerun_failed_jobs(run["id"], 12))
        self.assertEqual([c[0] for c in calls], ["GET"])

    def test_refused_re_run_raises(self):
        run, _, _ = load("capacity_single")
        refused = runner_retry.ApiError("HTTP 403", False)
        gh, _ = self.client([run, refused, run])
        with self.assertRaises(runner_retry.ApiError):
            gh.rerun_failed_jobs(run["id"], 12)


# A GitHub-hosted macOS runner label: macos-latest, macos-15, macos-15-intel,
# macos-26-xlarge and so on.
MACOS_LABEL = re.compile(r"\bmacos-(?:latest|\d+)")


def workflow_name(text: str) -> str:
    match = re.search(r"^name:\s*(.+?)\s*$", text, re.MULTILINE)
    return match.group(1).strip("'\"") if match else ""


def watched_workflows(text: str) -> list:
    match = re.search(r"^\s*workflows:\s*\[(.*?)\]", text, re.MULTILINE)
    return [w.strip().strip("'\"") for w in match.group(1).split(",")] if match else []


@unittest.skipIf(REPO is None, "not inside a repository with runner-retry.yml")
class WorkflowListTests(unittest.TestCase):
    def test_every_macos_workflow_is_watched(self):
        workflows = REPO / ".github" / "workflows"
        watched = watched_workflows(
            (workflows / "runner-retry.yml").read_text(encoding="utf-8")
        )
        missing = []
        for path in sorted(workflows.glob("*.y*ml")):
            text = path.read_text(encoding="utf-8")
            macos = path.name != "runner-retry.yml" and MACOS_LABEL.search(text)
            if macos and workflow_name(text) not in watched:
                missing.append(f"{path.name} ({workflow_name(text)})")
        self.assertEqual(missing, [], "add these workflow names to runner-retry.yml")

    def test_every_watched_name_is_a_workflow(self):
        workflows = REPO / ".github" / "workflows"
        names = {
            workflow_name(p.read_text(encoding="utf-8"))
            for p in workflows.glob("*.y*ml")
        }
        watched = watched_workflows(
            (workflows / "runner-retry.yml").read_text(encoding="utf-8")
        )
        self.assertTrue(watched)
        self.assertEqual([w for w in watched if w not in names], [])


if __name__ == "__main__":
    unittest.main()
