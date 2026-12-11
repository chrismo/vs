# vs

Rank anything by asking which of two comes first. Quicksort where every
comparison is you: n log n questions later you have a ranking, and `--top K`
quickselects so you only pay for the head.

Started as a Rust rewrite of agent-rig's `bin/ticket-sort` (chrismo/agent-rig#26),
which is now a thin front for this.

## Install

```
./install.sh      # cargo build --release, links ~/.local/bin/vs and the profiles
```

## Use

```
vs full  -f items.json --top 5           # rank from scratch
vs place -f items.json --top 10          # work newcomers into a trusted ranking
vs report --top 10                       # what the stored answers prove; asks nothing
vs prune -f items.json --apply           # forget answers about finished items
vs full --profile wallpaper -f ~/modev/wallpaper/images.json
```

Input is a JSON array, NDJSON, or an object holding the array (`items.at` in the
profile). The ranking goes to stdout (`--json` for objects with `rank` and
`beats`); everything else goes to the terminal.

Asking happens in a TUI on /dev/tty:

| key | |
|---|---|
| `l` `←` Enter | left comes first |
| `r` `→` | right comes first |
| `m` | no preference: coin flip, remembered |
| `t` then `l`/`r` | that side beats everything left in this pass |
| `b` then `l`/`r` | that side loses to everything left in this pass |
| `o` then `l`/`r` | open that item's link |
| `q` | quit; the next run resumes |

`--plain` asks on a plain prompt instead, and `--answers FILE` reads answers one
per line (`l r m lt lb rt rb ol or q`) for scripted runs.

## Step API

For agents and scripts: one process per question, the same session as the TUI.

```
vs place --next --json -f items.json    # {"pair": {...}} or {"done": true, "ranked": [...]}
vs compare A B --winner A               # or --either, --tops A, --bottoms B
```

`compare` exits nonzero if A B is not the pending pair (either order names it)
or the answer cannot be written.

## Profiles

Everything specific to one kind of item. `--profile NAME` reads
`$XDG_CONFIG_HOME/vs/profiles/NAME.json`; a value with a slash is a path.

```json
{
  "presenter": "json",                 // or "image"
  "store": "vs/default",               // answer store under $XDG_STATE_HOME, no .json
  "noun": "item",
  "question": "Which comes first?",
  "hint": null,
  "items": {
    "at": null,                        // key holding the array, if not the top level
    "id": "id",
    "title": "title",
    "fields": null,                    // card fields in order; null = all but id/title
    "names": {"sla": "SLA"},           // card labels that capitalizing gets wrong
    "deadlines": ["due"],              // shown as (in 5d), DUE TODAY, OVERDUE 3d
    "links": ["{url}", "https://linear.app/${WS}/issue/{id}"],   // first that resolves
    "finished": {"field": "status", "values": ["Done"]},        // for prune
    "image": null                      // image presenter: field with the path
  }
}
```

`profiles/wallpaper.json` is the image example. agent-rig keeps the ticket one
beside `bin/ticket-sort`.

Images use the terminal's graphics protocol when it answers the query (kitty,
sixel, iTerm2) and half-block characters otherwise. Rex answered none of them
when tried on 2026-12-11, so images there are half-blocks.

## How answers are kept

- The store is `{"A|B": {"w": "A", "at": "..."}}` with the pair key sorted,
  the same file format the bash ticket-sort wrote. Only answers are stored,
  never inferences, and every answer is written before the next question.
- Answers compose: A > B and B > C means A > C without asking. The newest
  answer wins a contradiction; the older edges that disagree with it drop.
- A run in progress is a session file beside the store
  (`<store>.session.json`). It holds the sort's state, including which `place`
  newcomers are mid-insertion, so a run stopped at any point resumes exactly
  where it was. A changed item list rebases the session.
- `--store-file none` keeps everything in memory.
