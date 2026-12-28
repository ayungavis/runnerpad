# Self-hosted GitHub Actions runners

One runner per repo, all on this Mac, all driven by `bin/runner`. Each runner only takes jobs from its own repo, so private repos don't share secrets or workspaces.

```
actions-runners/
  bin/runner        the helper
  dist/<version>/   a clean copy of GitHub's runner app; dist/current points at the newest
  repos/OWNER__REPO the registered runner for each repo (its config, logs and _work checkouts)
```

## Add a project

```bash
runner add OWNER/REPO
runner start OWNER/REPO
```

Then, in that repo's workflow, run the jobs on this Mac:

```yaml
runs-on: [self-hosted, macOS, repo-name]
```

The label is the repo name in lowercase; `runner add` prints the exact line.

## Everyday

| Command | What it does |
| --- | --- |
| `runner list` | every runner here and whether GitHub sees it online |
| `runner start OWNER/REPO` | install it as a login service (first time) and start it |
| `runner stop OWNER/REPO` | stop the service |
| `runner run OWNER/REPO` | run it in this terminal instead of as a service (Ctrl-C to stop) |
| `runner status OWNER/REPO` | the service's status |
| `runner remove OWNER/REPO` | stop it, unregister it from GitHub and delete its folder |
| `runner update` | fetch the newest runner app for future `add`s (running runners update themselves) |

## Notes

- The Mac has to be awake for jobs to run; queued jobs wait until it is.
- Anyone who can push to a connected repo can run commands on this Mac. Only connect repos you trust, and keep them private.
- Keep jobs that import signing certificates into the keychain (TestFlight, App Store) on GitHub-hosted runners.
- `gh` must be logged in with admin access to the repo (it fetches the registration and removal tokens).
