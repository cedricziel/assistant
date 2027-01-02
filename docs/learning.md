# Autonomous Skill Learning

The assistant can learn new skills from successful tasks and improve
existing skills based on execution data. All learning features are
opt-in.

## Quick Start

Add to `~/.assistant/orgs/default/org.toml`:

```toml
[learning]
enabled = true
```

That's it. With defaults the assistant will:

1. **Auto-create skills** from novel, successful multi-tool tasks.
2. **Propose improvements** to underperforming skills every 6 hours, for you
   to accept or reject with `/review`.

## How It Works

### Skill Creation (Post-Turn)

After each turn that uses 3+ tools, an LLM judge evaluates whether the
task pattern should become a reusable skill. If yes, a new `SKILL.md`
is written to `~/.assistant/skills/<name>/`.

Turns are skipped if they:

- Already had a skill loaded
- Used fewer than `min_tool_calls_for_skill` tools (default: 3)
- Had errors

### Skill Improvement (Periodic)

A background scheduled task runs on a cron schedule (default: every 6
hours). Its turn asks the assistant to analyze its skills with the `skill`
tool's `analyze` action, which stores a proposed refinement for a skill with
enough execution history. Nothing changes until you accept the proposal with
the `/review` CLI command.

## Configuration Reference

```toml
[learning]
# Master switch (default: false)
enabled = true

# Auto-create skills from novel tasks (default: true)
auto_create_skills = true

# Minimum tool calls in a turn to consider skill creation (default: 3)
min_tool_calls_for_skill = 3

# Cron schedule for the improvement cycle (default: every 6 hours)
improvement_cron = "0 0 */6 * * *"
```

## Observability

Tool spans carry an `active_skill` attribute when a skill is loaded and are
exported over OTLP like all telemetry. The improvement analysis does not read
them ([ADR-0012](adr/adr-0012-otlp-only-telemetry.md)).

Execution stats come from the `skill_executions` table in the space database.
The orchestrator writes one row for each tool call finalised while a skill is
active: skill, persona, conversation, tool, outcome, error text, duration and
timestamp. The `skill` call that activates the skill is not recorded. A
tool that returns `Ok` with `success == false` counts as an error. Token usage
is not recorded, so the token fields of `SkillStats` are always 0. Nothing
prunes old rows yet.

## Disabling

Set `enabled = false` or remove the `[learning]` section entirely.
No background tasks will run and no skills will be auto-created.
