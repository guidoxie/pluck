# Issue 追踪器：GitHub

本仓库的 Issue 与需求规格存放在 GitHub Issues 中，所有操作均通过 `gh` CLI 完成。

## 操作约定

- **创建 Issue**：`gh issue create --title "..." --body "..."`。多行正文使用 heredoc。
- **读取 Issue**：`gh issue view <number> --json number,title,body,labels,comments`。
- **列出 Issue**：`gh issue list --state open --json number,title,body,labels,comments --jq '[.[] | {number, title, body, labels: [.labels[].name], comments: [.comments[].body]}]'`，并按需配合 `--label` 和 `--state` 过滤。
- **将 Issue 设为父 Issue 的子任务（sub-issue）**：`gh issue create --parent <parent> ...`，或事后执行 `gh issue edit <parent> --add-sub-issue <child>`（需 `gh` 2.94+）。旧版 `gh` 可用：`gh api --method POST repos/<owner>/<repo>/issues/<parent>/sub_issues -F sub_issue_id=<child-db-id>`（数据库 ID，获取方式见下方**阻塞依赖**）。若未启用 sub-issues，则在子 Issue 正文顶部写 `Part of #<parent>`。
- **阻塞依赖（Blocking）**：使用 GitHub 的**原生 Issue 依赖关系**（在界面上可见的标准表示）。通过 `gh issue create --blocked-by <n>,<n> ...` 或 `gh issue edit <child> --add-blocked-by <blocker>` 添加（需 `gh` 2.94+）。旧版 `gh` 可用：`gh api --method POST repos/<owner>/<repo>/issues/<child>/dependencies/blocked_by -F issue_id=<blocker-db-id>`，其中 `<blocker-db-id>` 为阻塞 Issue 的数字型 **database id**（通过 `gh api repos/<owner>/<repo>/issues/<n> --jq .id` 获取，*不是* `#number` 或 `node_id`）。若原生依赖不可用，则回退到在子 Issue 正文顶部写 `Blocked by: #<n>, #<n>`。当所有阻塞项都已关闭时，该任务解除阻塞。
- **统计未关闭的阻塞项**：`gh api repos/<owner>/<repo>/issues/<n> --jq .issue_dependencies_summary.blocked_by`（仅统计 open 阻塞项；返回 `0` 表示可开始）。`gh issue view <n> --json blockedBy` 也会列出已关闭项，因此需配合过滤：`--jq '[.blockedBy.nodes[] | select(.state == "OPEN")] | length'`。
- **评论 Issue**：`gh issue comment <number> --body "..."`
- **添加 / 移除标签**：`gh issue edit <number> --add-label "..."` / `--remove-label "..."`
- **关闭 Issue**：先执行 `gh issue comment <number> --body "..."` 发表关闭说明，再执行 `gh issue close <number>`。对于已关闭的 Issue，`gh issue close --comment` 会丢弃评论且仍返回退出码 0。

仓库地址由 `git remote -v` 推断；在本地克隆目录中运行 `gh` 时会自动识别。

仅向用户自己的仓库提交 Issue。除非用户拥有 `mattpocock/skills`（这些技能的来源仓库），否则切勿向该仓库提交。在 fork 仓库中，`gh` 可能默认指向 upstream 父仓库，因此每次会话首次执行 `gh issue create` 之前，先运行 `gh repo view --json nameWithOwner` 检查目标仓库；若不是用户自己的仓库，请先与用户确认。

## 将 Pull Request 作为分诊入口

**PRs as a request surface: no.** *（如果本仓库将外部 PR 视为功能需求，请将此处改为 `yes`；`/triage` 会读取该开关。）*

当设为 `yes` 时，PR 沿用与 Issue 相同的标签和状态机，使用对应的 `gh pr` 命令：

- **读取 PR**：先执行 `gh pr view <number>`，再执行 `gh pr view <number> --comments`（非 TTY 环境下 `--comments` 仅打印评论，不含正文），并用 `gh pr diff <number>` 查看 diff。
- **列出待分诊的外部 PR**：`gh api --paginate 'repos/{owner}/{repo}/pulls?state=open' --jq '.[] | select(.author_association | IN("OWNER","MEMBER","COLLABORATOR") | not) | {number, title, author: .user.login, author_association, labels: [.labels[].name]}'`
- **评论 / 标签 / 关闭**：`gh pr comment`、`gh pr edit --add-label`/`--remove-label`、`gh pr close`。

GitHub 的 Issue 与 PR 共用同一编号空间，因此单独的 `#42` 可能是两者之一：先用 `gh pr view 42` 解析，失败再回退到 `gh issue view 42`。

## 当技能要求“发布到 Issue 追踪器”时

创建一条 GitHub Issue。

## 当技能要求“获取相关工单”时

按上方**读取 Issue**的方式读取。

## Wayfinding 探路操作

供 `/wayfinder` 使用。**地图（map）** 是单个 Issue，**子工单（child）** 为对应的子 Issue。

- **Map**：带有 `wayfinder:map` 标签的单个 Issue，正文记录 Notes / Decisions-so-far / Fog。命令：`gh issue create --label wayfinder:map`。
- **子工单**：以 GitHub sub-issue 形式关联到 map（见**将 Issue 设为父 Issue 的子任务**）。若未启用 sub-issues，则将子 Issue 添加到 map 正文的任务列表中，并在子 Issue 正文顶部写 `Part of #<map>`。标签格式为 `wayfinder:<type>`（`research`/`prototype`/`grilling`/`task`）。认领后指派给负责推进的开发者。
- **阻塞依赖**：见上方操作约定中的**阻塞依赖**。
- **前沿任务查询（Frontier query）**：列出 map 下处于 open 状态的子 Issue（`gh issue list --state open`，范围限定为该 map 的 sub-issues / 任务列表），过滤掉存在未关闭阻塞项（见**统计未关闭的阻塞项**，或 `Blocked by` 行中仍有 open Issue）以及已有 assignee 的项；按 map 中的顺序取第一条。
- **认领（Claim）**：`gh issue edit <n> --add-assignee @me`，作为会话的首次写入操作。
- **解决（Resolve）**：先执行 `gh issue comment <n> --body "<answer>"`，再执行 `gh issue close <n>`，然后将上下文指针（要点 + 链接）追加到 map 正文的 `Decisions-so-far` 中。
