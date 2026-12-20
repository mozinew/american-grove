---
name: american-grove-coach
description: Connect an external Agent to American Grove's local MCP server to manage American English vocabulary, SM-2 spaced repetition, course progress, and focus-forest status.
---

# American Grove Coach

American Grove is a local-first macOS desktop client for learning everyday American English. This skill lets an Agent work with the learner's private vocabulary queue through the five tools exposed by the bundled MCP server.

## Connection

The desktop app embeds a loopback-only HTTP MCP endpoint on ${AG_MCP_URL:-http://127.0.0.1:39120/mcp}. Every request needs the Bearer Token shown in **设置 → Agent / MCP 接入**. The token is stored in macOS Keychain and never in SQLite.

For a stdio MCP client, launch the app executable without opening a window:

```json
{
  "mcpServers": {
    "american-grove": {
      "command": "/Applications/American Grove.app/Contents/MacOS/american-grove",
      "args": ["--mcp-stdio"]
    }
  }
}
```

Development workspaces can alternatively build and launch the dedicated `american-grove-mcp` binary. `AMERICAN_GROVE_DB` may point at a non-default SQLite file.

## Tools

| Tool | Use | Important behavior |
| --- | --- | --- |
| `add_vocabulary` | Expand and save a word, phrase, or slang expression | Calls the LLM configured in the app. Existing cards keep SM-2 progress; new examples and contexts are merged. Invalid LLM JSON returns `ERR_AI_SCHEMA` and writes nothing. |
| `get_due_reviews` | Fetch cards whose `due_at` has passed | Accepts `limit` from 1 to 100. Cards include phonetics, meanings, examples, collocations, and review metadata. |
| `submit_review_rating` | Record a recall quality from 0 to 5 | `0–2` resets repetitions, sets interval to one day, increments lapses, and lowers ease factor (floor 1.3). `3–5` advances intervals and due time. |
| `query_course_progress` | Summarize imported Series → Level → Lesson progress | Results reflect the same SQLite rows shown in the desktop app. |
| `get_forest_status` | Inspect the growing tree, energy, active Pomodoro, species, and mature history | Focus energy itself is settled only when a Pomodoro completes in the app. |

## Coaching workflow

1. Call `get_due_reviews` and teach one card at a time. Ask the learner to recall meaning and usage before revealing the answer.
2. Accept a rating only after the learner responds. Map “again / hard / tough” to 0–2, “okay” to 3, “good” to 4, and “easy” to 5. Call `submit_review_rating` with the card id.
3. When the learner meets a useful new expression, call `add_vocabulary` with the exact term, an `entry_type`, and the original `context` sentence when available.
4. Use `query_course_progress` to suggest the next unfinished lesson, and `get_forest_status` to connect study suggestions with the learner's focus ritual.

Keep explanations concise and grounded in American English. Distinguish casual, neutral, workplace, and slang registers. Never invent media URLs; the card schema deliberately provides search/study hints instead.
