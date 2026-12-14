# GitHub moderation checklist

In the repository's **Settings → Moderation options → Interaction limits**, set
the following under **Pull request limits**.

- [ ] Allow at most one concurrent open PR per contributor without write access.
- [ ] Count draft PRs toward the limit.
- [ ] Exempt contributors after one PR has been merged in this repository.
- [ ] Leave the account-age exemption disabled.

See [GitHub's interaction limits documentation](https://docs.github.com/en/communities/moderating-comments-and-conversations/limiting-interactions-in-your-repository#limiting-concurrent-open-pull-requests-for-users-without-write-access).

In **Settings → Actions → General**, review the approval policy for fork PR workflows.

- [ ] If workflows run on external fork PRs, consider requiring approval for all
  external contributors before those workflows run.

See [GitHub's fork workflow settings](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository#controlling-changes-from-forks-to-workflows-in-public-repositories).
