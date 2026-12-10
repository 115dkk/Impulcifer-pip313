#!/usr/bin/env python3
"""Re-run the jobs of a workflow run that GitHub never gave a hosted runner.

Since November 2026 GitHub's hosted macOS arm64 runners have been short. A job
that gets none waits about 15 minutes and is cancelled with the annotation
"The job was not acquired by Runner of type hosted even after multiple
attempts". Nothing in such a job ran, so its failure says nothing about the
code. ``runner-retry.yml`` runs this script when a watched workflow fails: it
re-runs the failed jobs of the run, waits for the new attempt to finish, and
decides again, until the jobs get runners or GitHub's limit of 50 re-runs per
run is used up.

It re-runs only when every job that did not succeed was cancelled with that
annotation. It leaves the run alone when any job failed for another reason,
when a newer run of the same workflow exists for the same branch and event
(the newer run supersedes it), and when the run's pull request is closed; it
checks these again after each wait. It stops following a run that waits for a
person (an environment approval, an approval for a fork's pull request). It
only ever asks GitHub to re-run the failed jobs, never the whole run, so jobs
that succeeded (a release gate, a version bump) are not repeated.

Re-runs made with GITHUB_TOKEN do not start workflows, so one job follows the
run through all of its attempts. Before its own time limit it dispatches the
workflow again with the run id and exits.

Standard library only; Python 3.9 or newer.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass, field

NOT_ACQUIRED = "was not acquired by Runner of type hosted"
# The first attempt plus GitHub's 50 re-runs. A re-run is asked for only while
# the latest attempt is below this number, so the last attempt is the 51st.
MAX_ATTEMPT = 51
OK_CONCLUSIONS = frozenset({"success", "skipped", "neutral"})
# Run states that only a person can end; following them would only poll.
WAITING_FOR_PEOPLE = frozenset({"waiting", "action_required"})
POLL_SECONDS = 60
# Hand the run over to a fresh job well before the 350-minute job timeout set
# in runner-retry.yml.
HANDOFF_SECONDS = 320 * 60
# The longest single wait plus slack for the API calls around it.
HANDOFF_MARGIN_SECONDS = 35 * 60
# Failed re-run requests in a row before the follower gives up.
RERUN_TRIES = 6
# Pages of 100 runs read when looking for a newer run of the same branch.
SUPERSEDED_PAGES = 10


def wait_minutes(attempt: int) -> int:
    """Minutes to wait after attempt ``attempt`` lost jobs to capacity.

    The first five losses are re-run at once. After that the wait grows by five
    minutes per loss up to 30 minutes, so that 50 re-runs cover about a day and
    a half: about 12 hours of 15-minute queue cancels plus about 21 hours of
    waiting. The outage of 9-10 December 2026 lasted about 12 hours.
    """
    if attempt <= 5:
        return 0
    return min(30, 5 * (attempt - 5))


@dataclass
class Decision:
    action: str  # "retry", "done", "leave" or "cap"
    reason: str
    jobs: list[str] = field(default_factory=list)

    def describe(self, run: dict) -> str:
        head = f"Run {run['id']} attempt {run['run_attempt']}"
        verb = {
            "retry": "re-run",
            "done": "nothing to do",
            "leave": "no re-run",
            "cap": "no re-run (limit reached)",
        }[self.action]
        text = f"{head}: {verb}, because {self.reason}"
        if self.jobs:
            text += ": " + "; ".join(self.jobs)
        return text + "."


def check_run_id(job: dict) -> str:
    """The check run behind a job; its annotations hold the cancel reason."""
    url = job.get("check_run_url") or ""
    return url.rstrip("/").rsplit("/", 1)[-1] if url else str(job["id"])


def failed_jobs(jobs: list[dict]) -> list[dict]:
    return [j for j in jobs if j.get("conclusion") not in OK_CONCLUSIONS]


def is_capacity_loss(job: dict, messages: list[str]) -> bool:
    """True when GitHub gave up on finding the job a hosted runner."""
    return job.get("conclusion") == "cancelled" and any(
        NOT_ACQUIRED in m for m in messages
    )


def decide(
    run: dict,
    jobs: list[dict],
    annotations: dict[str, list[str]],
    superseded: Callable[[], bool] = lambda: False,
    pr_open: Callable[[], bool | None] = lambda: None,
) -> Decision:
    """Decide what to do with a completed attempt.

    ``annotations`` maps a check run id to its annotation messages and needs to
    cover the jobs that did not succeed. ``superseded`` and ``pr_open`` are only
    called when the attempt lost jobs to capacity and nothing else, because
    each costs an API call.
    """
    if run.get("conclusion") in OK_CONCLUSIONS:
        return Decision("done", f"the run's conclusion is {run.get('conclusion')}")
    bad = failed_jobs(jobs)
    if not bad:
        return Decision(
            "leave",
            f"the run's conclusion is {run.get('conclusion')} but no job failed",
        )
    other = [
        j for j in bad if not is_capacity_loss(j, annotations.get(check_run_id(j), []))
    ]
    if other:
        return Decision(
            "leave",
            "a job did not succeed for a reason other than runner capacity",
            [f"{j['name']} ({j.get('conclusion')})" for j in other],
        )
    names = [j["name"] for j in bad]
    if superseded():
        return Decision(
            "leave",
            "a newer run of this workflow exists for the same branch and event",
            names,
        )
    if pr_open() is False:
        return Decision("leave", "its pull request is closed", names)
    if int(run["run_attempt"]) >= MAX_ATTEMPT:
        return Decision(
            "cap",
            f"GitHub allows {MAX_ATTEMPT - 1} re-runs and they are used up",
            names,
        )
    return Decision(
        "retry", "every job that did not succeed was never given a hosted runner", names
    )


class ApiError(RuntimeError):
    def __init__(self, message: str, transient: bool):
        super().__init__(message)
        self.transient = transient


class GitHub:
    """A minimal REST client. Retries transient failures; raises on the rest."""

    def __init__(self, repo: str, token: str, api: str = "https://api.github.com"):
        self.repo = repo
        self.token = token
        self.api = api.rstrip("/")
        self.sleep = time.sleep

    def request(
        self, method: str, path: str, body: dict | None = None, retry: bool = True
    ) -> dict | None:
        """Send one request; with ``retry``, repeat it on transient failures.

        Pass ``retry=False`` for a request that must not be sent twice blindly.
        """
        url = (
            path
            if path.startswith("http")
            else f"{self.api}/repos/{self.repo}/{path.lstrip('/')}"
        )
        data = json.dumps(body).encode() if body is not None else None
        delay = 10
        tries = 6 if retry else 1
        for attempt in range(1, tries + 1):
            req = urllib.request.Request(url, data=data, method=method)
            req.add_header("Accept", "application/vnd.github+json")
            req.add_header("Authorization", f"Bearer {self.token}")
            req.add_header("X-GitHub-Api-Version", "2022-11-28")
            req.add_header("User-Agent", "runner-retry")
            if data is not None:
                req.add_header("Content-Type", "application/json")
            try:
                with urllib.request.urlopen(req, timeout=60) as resp:
                    raw = resp.read()
                    return json.loads(raw) if raw else None
            except urllib.error.HTTPError as err:
                text = err.read().decode(errors="replace")[:500]
                transient = (
                    err.code >= 500
                    or err.code == 429
                    or (err.code == 403 and "rate limit" in text.lower())
                )
                if not transient or attempt == tries:
                    raise ApiError(
                        f"{method} {url}: HTTP {err.code}: {text}", transient
                    ) from None
            except (urllib.error.URLError, TimeoutError, ConnectionError) as err:
                if attempt == tries:
                    raise ApiError(f"{method} {url}: {err}", True) from None
            self.sleep(delay)
            delay = min(delay * 2, 300)
        raise AssertionError("unreachable")

    def run(self, run_id: int, attempt: int | None = None) -> dict:
        path = f"actions/runs/{run_id}" + (f"/attempts/{attempt}" if attempt else "")
        return self.request("GET", path)

    def jobs(self, run_id: int, attempt: int) -> list[dict]:
        out: list[dict] = []
        page = 1
        while True:
            data = self.request(
                "GET",
                f"actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100&page={page}",
            )
            batch = data.get("jobs", [])
            out.extend(batch)
            if len(batch) < 100 or len(out) >= data.get("total_count", 0):
                return out
            page += 1

    def annotations(self, check_run: str) -> list[str]:
        data = (
            self.request("GET", f"check-runs/{check_run}/annotations?per_page=100")
            or []
        )
        return [a.get("message", "") for a in data]

    def superseded(self, run: dict) -> bool:
        """Whether a newer run of the same workflow has the same branch and event.

        The ``branch`` filter matches the branch name only, so two forks'
        pull requests from branches of the same name would look alike; the
        newer run must also come from the same head repository. Runs come
        newest first, so the pages are read until one reaches a run that is
        not newer than this one.
        """
        if run.get("event") not in ("push", "pull_request") or not run.get(
            "head_branch"
        ):
            return False
        head_repo = (run.get("head_repository") or {}).get("id")
        for page in range(1, SUPERSEDED_PAGES + 1):
            query = urllib.parse.urlencode(
                {
                    "branch": run["head_branch"],
                    "event": run["event"],
                    "per_page": 100,
                    "page": page,
                }
            )
            data = self.request(
                "GET", f"actions/workflows/{run['workflow_id']}/runs?{query}"
            )
            runs = data.get("workflow_runs", [])
            if any(
                r["run_number"] > run["run_number"]
                and (r.get("head_repository") or {}).get("id") == head_repo
                for r in runs
            ):
                return True
            if len(runs) < 100 or any(
                r["run_number"] <= run["run_number"] for r in runs
            ):
                return False
        return False

    def pr_open(self, run: dict) -> bool | None:
        """Whether an open pull request from the run's branch has its head commit.

        The run's own ``pull_requests`` list is empty once its pull request is
        closed (and always for a fork's), so ask which pull requests have the
        commit: GitHub lists the open ones, and for a commit on the default
        branch the merged one. Another pull request may carry the same commit
        from another branch, so only one from the run's branch and head
        repository counts.
        """
        if run.get("event") != "pull_request" or not run.get("head_sha"):
            return None
        head_repo = (run.get("head_repository") or {}).get("id")
        pulls = self.request("GET", f"commits/{run['head_sha']}/pulls?per_page=100")
        return any(
            p.get("state") == "open"
            and (p.get("head") or {}).get("ref") == run.get("head_branch")
            and (
                head_repo is None
                or ((p.get("head") or {}).get("repo") or {}).get("id") == head_repo
            )
            for p in pulls or []
        )

    def rerun_failed_jobs(self, run_id: int, attempt: int) -> bool:
        """Ask once for a re-run of attempt ``attempt``'s failed jobs.

        GitHub re-runs the failed jobs of the run's latest attempt, whatever
        attempt was judged, so the request is sent only if the run is still at
        ``attempt`` and completed right before. Returns whether GitHub took the
        request; False means nothing was sent and the caller judges whatever
        attempt is there. When an answer is lost, the run itself tells whether
        GitHub took the request: a new attempt has started. Otherwise the
        failure is raised, and the caller judges the run again before asking
        again, because a newer run or a closed pull request may appear
        meanwhile.
        """
        run = self.run(run_id)
        if int(run["run_attempt"]) != attempt or run.get("status") != "completed":
            return False
        try:
            self.request(
                "POST", f"actions/runs/{run_id}/rerun-failed-jobs", retry=False
            )
            return True
        except ApiError:
            run = self.run(run_id)
            if int(run["run_attempt"]) > attempt or run.get("status") != "completed":
                return True
            raise

    def dispatch(self, workflow_file: str, ref: str, run_id: int) -> None:
        self.request(
            "POST",
            f"actions/workflows/{workflow_file}/dispatches",
            {"ref": ref, "inputs": {"run_id": str(run_id)}},
        )


def report(line: str) -> None:
    print(line, flush=True)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as fh:
            fh.write(f"- {line}\n")


def evaluate(gh: GitHub, run: dict) -> Decision:
    jobs = gh.jobs(run["id"], int(run["run_attempt"]))
    annotations = {
        check_run_id(j): gh.annotations(check_run_id(j)) for j in failed_jobs(jobs)
    }
    return decide(
        run, jobs, annotations, lambda: gh.superseded(run), lambda: gh.pr_open(run)
    )


def follow(
    gh: GitHub,
    run_id: int,
    workflow_file: str,
    ref: str,
    sleep: Callable[[float], None] = time.sleep,
    clock: Callable[[], float] = time.monotonic,
) -> int:
    start = clock()

    def hand_off(why: str) -> int:
        gh.dispatch(workflow_file, ref, run_id)
        report(
            f"Run {run_id}: handed over to a new {workflow_file} run on {ref}, because {why}."
        )
        return 0

    waited_for = 0  # the attempt whose wait has already passed
    failures = 0  # failed re-run requests in a row
    while True:
        if clock() - start > HANDOFF_SECONDS:
            return hand_off("this job is near its time limit")
        run = gh.run(run_id)
        status = run.get("status")
        if status in WAITING_FOR_PEOPLE:
            report(
                f"Run {run_id} attempt {run['run_attempt']}: stopped following, because"
                f" the run is {status}; run {workflow_file} by hand once it moves on."
            )
            return 0
        if status != "completed":
            sleep(POLL_SECONDS)
            continue
        # Judged afresh after every wait: a newer run or a closed pull request
        # during the wait cancels the re-run.
        decision = evaluate(gh, run)
        attempt = int(run["run_attempt"])
        if decision.action != "retry":
            report(decision.describe(run))
            return 1 if decision.action == "cap" else 0
        wait = 0 if waited_for == attempt else wait_minutes(attempt) * 60
        if wait:
            if clock() - start + wait + HANDOFF_MARGIN_SECONDS > HANDOFF_SECONDS:
                return hand_off("the next wait would run past this job's time limit")
            report(f"{decision.describe(run)} Waiting {wait // 60} minutes first.")
            sleep(wait)
            waited_for = attempt
            continue
        report(decision.describe(run))
        try:
            asked = gh.rerun_failed_jobs(run_id, attempt)
        except ApiError as err:
            failures += 1
            if not err.transient or failures == RERUN_TRIES:
                raise
            delay = min(10 * 2 ** (failures - 1), 300)
            report(
                f"Run {run_id}: the re-run request failed ({err}); judging the run"
                f" again in {delay} seconds."
            )
            sleep(delay)
            continue
        failures = 0
        if asked:
            report(
                f"Run {run_id}: asked GitHub to re-run the failed jobs of attempt {attempt}."
            )
        sleep(POLL_SECONDS)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--run-id", type=int, required=True)
    parser.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY"))
    parser.add_argument(
        "--attempt",
        type=int,
        help="with --dry-run: judge this attempt instead of the latest",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="report the decision; never wait or re-run",
    )
    parser.add_argument("--workflow-file", default="runner-retry.yml")
    parser.add_argument(
        "--ref",
        default=os.environ.get("DEFAULT_BRANCH") or os.environ.get("GITHUB_REF_NAME"),
    )
    args = parser.parse_args(argv)
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not args.repo or not token:
        parser.error("needs --repo (or GITHUB_REPOSITORY) and GH_TOKEN")
    if args.attempt and not args.dry_run:
        parser.error("--attempt only goes with --dry-run")
    gh = GitHub(
        args.repo, token, os.environ.get("GITHUB_API_URL", "https://api.github.com")
    )
    try:
        if args.dry_run:
            run = gh.run(args.run_id, args.attempt)
            if run.get("status") != "completed":  # includes WAITING_FOR_PEOPLE
                report(
                    f"Run {args.run_id} attempt {run['run_attempt']}: still {run.get('status')}."
                )
                return 0
            decision = evaluate(gh, run)
            report(decision.describe(run) + " (dry run)")
            return 1 if decision.action == "cap" else 0
        if not args.ref:
            parser.error("needs --ref (or DEFAULT_BRANCH) to hand over")
        return follow(gh, args.run_id, args.workflow_file, args.ref)
    except RuntimeError as err:
        report(f"Run {args.run_id}: stopped on an API error: {err}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
