# Live smoke promotion

On January 1, 2027, the maintainer approved requiring **Live smoke gate**
for PRs into main once both hosted PR paths pass. The trial exceeded the
ten-run threshold in #1514. See [ADR 0310](adr/0310-live-gate.md) for the
decision and [#1519](https://github.com/randomparity/bzr/issues/1519) for
rollout evidence.

## Trial evidence

From December 29 through December 31, 2026 (UTC), Live smoke runs 1–36
completed consecutively on attempt 1. They covered 34 PR runs and two
scheduled runs on main. All used the strict bzr-live revision
`251783b3ed2a90a2eeaa6be1b7f169bf2fa8154f`. There were no skipped runs,
cancellations, reruns or failures to classify. The median smoke duration
was about 589 seconds. The range was 521.7–697.5 seconds.

The advisory workflow could mask a PR failure. For each run below, the
**Run live smoke** step passed, **Flag failed job** was skipped and the
attempt 1 log reported PASSED with the run's head SHA and the pin above.
Seconds measure the live target, excluding runner queue and setup.

| Run | Event | bzr | Seconds |
| --- | --- | --- | ---: |
| [1](https://github.com/randomparity/bzr/actions/runs/52447672849) | PR | `c91718c7` | 570.1 |
| [2](https://github.com/randomparity/bzr/actions/runs/52501197079) | PR | `87dcc2c6` | 579.3 |
| [3](https://github.com/randomparity/bzr/actions/runs/52509091140) | PR | `5704d35d` | 648.7 |
| [4](https://github.com/randomparity/bzr/actions/runs/52581681764) | PR | `179cd2a7` | 600.1 |
| [5](https://github.com/randomparity/bzr/actions/runs/52584916665) | PR | `d81e7894` | 552.4 |
| [6](https://github.com/randomparity/bzr/actions/runs/52599546668) | PR | `6d143d45` | 615.7 |
| [7](https://github.com/randomparity/bzr/actions/runs/52643091948) | PR | `96e773e7` | 588.1 |
| [8](https://github.com/randomparity/bzr/actions/runs/52675839692) | PR | `b81d406e` | 600.7 |
| [9](https://github.com/randomparity/bzr/actions/runs/52703207261) | PR | `e465e076` | 580.1 |
| [10](https://github.com/randomparity/bzr/actions/runs/52738154509) | main | `3737bc22` | 631.8 |
| [11](https://github.com/randomparity/bzr/actions/runs/52741512393) | PR | `0a45a52e` | 595.6 |
| [12](https://github.com/randomparity/bzr/actions/runs/52814063513) | PR | `96ade5b5` | 593.5 |
| [13](https://github.com/randomparity/bzr/actions/runs/52839193362) | PR | `c16a3355` | 548.8 |
| [14](https://github.com/randomparity/bzr/actions/runs/52841301264) | PR | `5ddb3748` | 604.3 |
| [15](https://github.com/randomparity/bzr/actions/runs/52843470159) | PR | `4251e7cb` | 548.3 |
| [16](https://github.com/randomparity/bzr/actions/runs/52843522666) | PR | `d5c7e941` | 553.9 |
| [17](https://github.com/randomparity/bzr/actions/runs/52843618221) | PR | `78c1bd38` | 685.9 |
| [18](https://github.com/randomparity/bzr/actions/runs/52846038470) | PR | `303d445f` | 579.8 |
| [19](https://github.com/randomparity/bzr/actions/runs/52846390239) | PR | `ea63b79d` | 657.9 |
| [20](https://github.com/randomparity/bzr/actions/runs/52848413302) | PR | `7244cf64` | 568.3 |
| [21](https://github.com/randomparity/bzr/actions/runs/52848413678) | PR | `83dd1df3` | 530.2 |
| [22](https://github.com/randomparity/bzr/actions/runs/52848445352) | PR | `c50c25d4` | 639.0 |
| [23](https://github.com/randomparity/bzr/actions/runs/52848543600) | PR | `8e33d217` | 609.6 |
| [24](https://github.com/randomparity/bzr/actions/runs/52848994713) | PR | `492e9227` | 521.7 |
| [25](https://github.com/randomparity/bzr/actions/runs/52851222906) | PR | `165a1024` | 555.4 |
| [26](https://github.com/randomparity/bzr/actions/runs/52855556906) | PR | `856b396c` | 643.5 |
| [27](https://github.com/randomparity/bzr/actions/runs/52859782080) | PR | `6bad30a7` | 590.8 |
| [28](https://github.com/randomparity/bzr/actions/runs/52888518923) | PR | `06125c3b` | 697.5 |
| [29](https://github.com/randomparity/bzr/actions/runs/52910534596) | PR | `9ec16b4e` | 578.6 |
| [30](https://github.com/randomparity/bzr/actions/runs/52942079384) | PR | `e2a9dae1` | 601.0 |
| [31](https://github.com/randomparity/bzr/actions/runs/52956760907) | main | `26e6487c` | 601.3 |
| [32](https://github.com/randomparity/bzr/actions/runs/52972823143) | PR | `63607149` | 560.3 |
| [33](https://github.com/randomparity/bzr/actions/runs/53036639598) | PR | `c4591c15` | 541.3 |
| [34](https://github.com/randomparity/bzr/actions/runs/53036680442) | PR | `10f8d9f8` | 621.8 |
| [35](https://github.com/randomparity/bzr/actions/runs/53036691055) | PR | `df460857` | 587.3 |
| [36](https://github.com/randomparity/bzr/actions/runs/53036843832) | PR | `1f82cf07` | 541.1 |

## Verification and rollout

1. Run `python3 -B tests/live/test_ci.py`. It exercises the selector and a real
   build refusal, then tests the workflow shell with controlled outcomes.
   A failed job blocks even if its smoke step succeeded. Only a successful PR
   job with explicit documentation exclusion and a skipped step clears without
   smoke. Scheduled and manual runs must execute it. Canonical replay stays separate.
2. Before activation check the named aggregate on a relevant PR and a PR
   changing only a Markdown file under docs. For the first, match the log
   to the PR head and pin. For the second, confirm the documentation summary,
   skipped live step and successful gate without a live build. Record both run
   links and the maintainer decision on #1519. If evidence is incomplete or
   a failure is unexplained, keep smoke advisory and investigate before retrying.
3. After approval, the maintainer can add just **Live smoke gate** from GitHub
   Actions to the existing requirements on main. Leave other checks intact.
   Repeat both PR checks. Confirm the gate is required, waits for selected work
   and clears the inert PR. A workflow that never starts or is aborted may
   lack a result. Inspect the run before retrying.

## Rollback

Remove the gate requirement first and verify both PR types can proceed
under the previous requirements. If needed, revert the workflow and its
test together to restore [advisory reporting](adr/0296-advisory-live-smoke.md).
Record the cause, affected runs and rollback decision on #1519.
