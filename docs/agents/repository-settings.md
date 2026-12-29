# Repository settings

Some of what this repository relies on is set on GitHub, not in a file. This page lists those
settings, what in the repository depends on each one, and how to read them. The maintainer sets
them. A pull request that changes something a setting serves, such as the job names of `ci.yml`,
updates the setting's row here in the same pull request.

## The settings

| Where on GitHub | Setting | What depends on it |
| --- | --- | --- |
| General | Public, default branch `main` | `ci.yml` starts the macOS and Windows jobs without a manual start and `release-please.yml` runs on every push only when the repository is public. `continuous-fuzzing.yml` runs all day, which costs nothing only in a public repository. All three workflows and the ruleset act on `main` |
| General, Features | Issues on | Issues, and the `/take` claim workflows that assign them ([ADR 0327](../adr/0327-contributors-claim-an-issue-with-take-through-the-shared-claim-workflows.md)) |
| General, Features | Discussions on, with the category Ideas | `CONTRIBUTING.md` and `.github/ISSUE_TEMPLATE/config.yml` link `discussions/categories/ideas` for feature ideas and Discussions for questions |
| General, Pull Requests | Merge commits off, squash and rebase merging on | The ruleset below requires a linear history and allows squash and rebase merges only |
| General, Pull Requests | Squash merge commit message: pull request title and description | The commit's subject is the pull request title, which follows Conventional Commits and which release-please reads, and its body is the description |
| General, Pull Requests | "Always suggest updating pull request branches" on | The ruleset requires a branch that is up to date with `main`, and this shows the button that updates it |
| General, Pull Requests | "Allow auto-merge" on | [ADR 0295](../adr/0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md) allows auto-merge, because the ruleset holds it until the checks pass. An agent arms it only when it may merge ([ADR 0416](../adr/0416-an-agent-merges-only-when-martinfrancois-says-so.md)) |
| General, Pull Requests | "Automatically delete head branches" on | GitHub deletes the branch of a merged pull request. For a branch in a fork the fork's own setting counts. An open pull request that has the deleted branch as its base gets the base of the merged one instead |
| Rules, Rulesets | "Required merge checks" on the default branch | [ADR 0295](../adr/0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md) has every rule. Its three required checks are the names the job `check` of `ci.yml` gets from its matrix, so renaming the job or a matrix entry needs the same change in the ruleset. The jobs `Part <n> on <os>` are not required: `Check on <os>` passes only when each of them passed ([ADR 0373](../adr/0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md)). When only Markdown changed, `Check on macos-15` and `Check on windows-2025` pass without a part ([ADR 0464](../adr/0464-a-change-of-markdown-alone-is-checked-on-linux-only.md)). On a draft the same two fail ([ADR 0470](../adr/0470-a-draft-pull-request-is-checked-on-linux-only.md)). When a release changes only the version and the changelog, all three pass without a part ([ADR 0471](../adr/0471-a-release-that-changes-only-the-version-runs-no-part.md)) |
| Rules, Rulesets | "Protect version tags" on `refs/tags/v*`: no update, no deletion, nobody exempt, creation allowed | release-please creates the tag with the draft release. The tag of a published release never moves ([ADR 0541](../adr/0541-a-published-release-and-its-tag-never-change.md)), and the HTML report links the decision records at it |
| General, Releases | Release immutability on | `release.yml` fills a draft, publishes it once and fails when the published release is not immutable ([ADR 0541](../adr/0541-a-published-release-and-its-tag-never-change.md)). GitHub does not report v0.2.0 and v0.2.1 as immutable, so their files are not locked |
| Advanced Security | Private vulnerability reporting on | `SECURITY.md` and the issue forms link the form at `/security/advisories/new` |
| Advanced Security | Dependency graph and Dependabot alerts on | `vulnerabilityAlerts` in `renovate.json`: Renovate reads the alerts to open security pull requests, and it needs both settings for that |
| Advanced Security | Dependabot security updates off | Renovate opens the security pull requests, so they follow `renovate.json` |
| Advanced Security | Secret scanning and push protection on | No file may hold a secret ([what must never be committed](never-commit.md)). Push protection blocks a push that contains a secret of a kind GitHub recognises |
| Actions, General | Actions on, all actions and reusable workflows allowed | The workflows use actions of GitHub, googleapis and martinfrancois's shared claim workflows in `martinfrancois/.github`, each pinned by its commit, as [Dependencies](dependencies.md) says |
| Actions, General | Fork pull requests from first-time contributors wait for approval | No workflow uses a repository secret. The jobs that write use the workflow's own token, and none of them starts on a `pull_request` event |
| Actions, General | Workflow permissions read-only, and "Allow GitHub Actions to create and approve pull requests" on | Every workflow sets the permissions it needs. release-please opens the release pull request with the workflow's token, as [Releasing](../releasing.md) says |
| Actions, General | Artifact retention of at least 7 days | `release.yml` keeps the archives of a dry run for 7 days, as [Releasing](../releasing.md#dry-run) says |
| GitHub Apps | Renovate has access to the repository, with read access to Dependabot alerts | `renovate.json` and [ADR 0296](../adr/0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md) |
| About | The description of [ADR 0328](../adr/0328-the-name-is-seizurecheck.md) | What a visitor reads first |
| About | Website `https://seizurecheck.com` | The link beside the description. The domain of [ADR 0328](../adr/0328-the-name-is-seizurecheck.md) and `www.seizurecheck.com`, with or without a path, answer with a 302 redirect to the repository, which martinfrancois set up at Cloudflare, outside GitHub |

Wiki and projects are off. Nothing in the repository uses them.

Repository admins can bypass "Required merge checks". [ADR 0295](../adr/0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)
allows that only when a runner outage blocks a merge, with the reason in the pull request.

The same ruleset has `require_extra_approval_for_unattributed_changes` on, which is GitHub's
default. It asks for one more approval on a pull request that Copilot opens and that is not
attributed to a person. [It has no effect while the ruleset requires no approval](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets#additional-approval-for-unattributed-copilot-pull-requests),
as here. No decision record covers it.

The ruleset has no merge queue. GitHub offers one only to repositories that an organization owns,
and martinfrancois's personal account owns this one
([ADR 0417](../adr/0417-main-has-no-merge-queue-because-a-personal-account-owns-the-repository.md)).

## Read them

Each command is followed by what it prints when the settings are as above.

```sh
repo=martinfrancois/seizurecheck
gh api "repos/$repo" --jq '{visibility, default_branch, has_issues, has_discussions, has_wiki,
  has_projects, allow_merge_commit, allow_squash_merge, allow_rebase_merge,
  squash_merge_commit_title, squash_merge_commit_message, allow_update_branch, allow_auto_merge,
  delete_branch_on_merge,
  secret_scanning: .security_and_analysis.secret_scanning.status,
  push_protection: .security_and_analysis.secret_scanning_push_protection.status, description,
  homepage}'
# visibility "public", default_branch "main", has_issues and has_discussions true, has_wiki,
# has_projects and allow_merge_commit false, the other allow_ keys and
# delete_branch_on_merge true, "PR_TITLE", "PR_BODY",
# secret_scanning and push_protection "enabled", the description of ADR 0328, and
# homepage "https://seizurecheck.com"
curl -sI https://seizurecheck.com/any/path | grep -i -E '^(HTTP|location)'
# HTTP/2 302 and location: https://github.com/martinfrancois/seizurecheck
gh api graphql -f query='{repository(owner: "martinfrancois", name: "seizurecheck") {
  discussionCategory(slug: "ideas") {name}}}' --jq .data.repository.discussionCategory.name
# Ideas
gh api "repos/$repo/rulesets/$(gh api "repos/$repo/rulesets" \
  --jq '.[] | select(.name == "Required merge checks") | .id')"
# the ruleset of ADR 0295, and require_extra_approval_for_unattributed_changes true
gh api "repos/$repo/rulesets/$(gh api "repos/$repo/rulesets" \
  --jq '.[] | select(.name == "Protect version tags") | .id')" \
  --jq '{enforcement, include: .conditions.ref_name.include, rules: [.rules[].type], bypass_actors}'
# "active", ["refs/tags/v*"], ["update","deletion"] in either order, and no bypass actors
gh api "repos/$repo/immutable-releases" --jq .enabled
# true
gh api "repos/$repo/private-vulnerability-reporting"
# {"enabled":true}
gh api "repos/$repo/dependency-graph/sbom" --jq .sbom.name
# com.github.martinfrancois/seizurecheck
gh api "repos/$repo/vulnerability-alerts" --silent && echo "Dependabot alerts on"
# Dependabot alerts on
gh api "repos/$repo/automated-security-fixes"
# {"enabled":false,"paused":false}
gh api "repos/$repo/actions/permissions"
# "enabled": true and "allowed_actions": "all"
gh api "repos/$repo/actions/permissions/fork-pr-contributor-approval"
# {"approval_policy":"first_time_contributors"}
gh api "repos/$repo/actions/permissions/workflow"
# {"default_workflow_permissions":"read","can_approve_pull_request_reviews":true}
gh api "repos/$repo/actions/permissions/artifact-and-log-retention" --jq .days
# 7 or more
```

The Renovate app's access shows only to martinfrancois, at
<https://github.com/settings/installations>, under Renovate, Configure.
