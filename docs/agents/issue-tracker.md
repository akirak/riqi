# Issue tracker: Linear

Issues and specs for this repo live in Linear. Use a single Linear project, created to track issues for the initial phase of this application.

## Conventions

- **Create an issue**: create it in the Linear project with a clear title and description.
- **Read an issue**: read the Linear issue by its identifier.
- **List issues**: list issues in the project, filtering by state or label as needed.
- **Comment on an issue**: add a comment on the Linear issue.
- **Apply / remove labels**: apply or remove the triage labels mapped in `docs/agents/triage-labels.md`.
- **Close**: move the issue to the appropriate completed or canceled state.

## When a skill says "publish to the issue tracker"

Create a new issue in the Linear project.

## When a skill says "fetch the relevant ticket"

Read the referenced Linear issue by its identifier.

## Tooling

Linear's official MCP server is configured for omp in `.omp/mcp.json` as the `linear` server: `https://mcp.linear.app/mcp` (Streamable HTTP), authenticated per profile via OAuth (`/mcp reauth linear`). Credentials live in omp's auth storage, never in the repo.

## Wayfinding operations

- **Map**: an issue labelled `wayfinder:map`.
- **Tickets**: child issues of the map, using Linear's native parent/child sub-issues.
- **Ticket type**: a `wayfinder:<type>` label (`research`, `prototype`, `grilling`, `task`); `wayfinder:` labels are the only labels a map and its tickets carry.
- **Blocking**: Linear's native `blocked by` / `blocks` relations.
- **Claim**: assign the issue to yourself; the assignee is the claim. An open, unassigned ticket is unclaimed.
- **Frontier**: open children of the map whose blockers are all closed and that have no assignee.
- **Close / resolve**: post the answer as a comment, move the issue to the completed state, and update the map's Decisions-so-far.
