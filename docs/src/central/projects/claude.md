# Setting a repo up for Claude Code

From the repo's root:

```sh
reef claude install
git add .mcp.json .claude/settings.json .claude/skills/reef
git commit -m "Set the repo up for reef"
```

It writes:
- reef's MCP server in `.mcp.json`;
- Claude Code's hooks in `.claude/settings.json`;
- the skill that teaches Claude to keep the plan in step with the work, in
  `.claude/skills/reef`;
- git's post-commit, post-rewrite and post-merge hooks, which capture each commit as its node's
  work and send its code to central reef ([Code](../using/code.md));
- `.claude/settings.local.json`, which enables the server and allows its tools and `reef test`,
  so Claude runs the tests through it without asking.

The last two stay out of git, so each user runs `reef claude install` once in their own clone.
Running it again changes nothing. See [With Claude Code](../using/claude-code.md).
