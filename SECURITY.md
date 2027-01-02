# Security

## Report a problem

Please don't open a public issue for a security problem. [Report it privately on GitHub](https://github.com/ayungavis/runnerpad/security/advisories/new) instead. Only the maintainer can see it.

Say which version you use (`runnerpad --version`), which system, and how to repeat the problem. Leave out tokens and the contents of `.credentials` files.

This is a one-person project, so a reply can take a few days.

## Supported versions

Only the newest release gets security fixes. To update, run the install command from the [README](README.md) again.

## What counts

Examples of problems to report:

- a GitHub token or runner credential that is printed, logged or given to a job
- a public repo that gets a runner without `--allow-public`
- a download that is used although its checksum doesn't match
- a command that deletes or changes files outside the runner's folder

Jobs run as your user, without a sandbox. That is how self-hosted runners work, and the [README](README.md#security) explains how to limit the risk.
