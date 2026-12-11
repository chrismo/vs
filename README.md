# vs

Rank anything by asking which of two comes first. A Rust rewrite of
agent-rig's `bin/ticket-sort`, generalized past tickets
(chrismo/agent-rig#26).

**Status: interface draft.** Signatures are real; most bodies are `todo!()`.
`tests/place_resume.rs` (issue 26, bug 1) is red on purpose.

## Shape

- **Engine** (`knowledge`, `session`, `store`, `report`) works on item ids
  only and never talks to a person.
- **Presenters** are generic: `json` shows an item's fields, `image` shows a
  picture with those fields under it.
- **Profiles** (`profiles/*.json`) hold everything specific to one kind of
  item: which presenter, which field is the id, which fields are deadlines,
  how to build a link, what "finished" means for `prune`, which answer store,
  and the question to ask.

  ```
  vs place --profile ticket --top 10 < tickets.json
  vs full --profile wallpaper -f ~/modev/wallpaper/images.json
  ```

- **Frontends**: the TUI, and the step API for agents and scripts:

  ```
  vs place --next --json -f items.json    # {"pair": ...} or {"done": true, "ranked": [...]}
  vs compare A B --winner A               # nonzero if A B isn't pending or the write fails
  ```

  Both drive the same session file, so a run started in the TUI can be
  finished with `--next`, and the other way round.

## Decisions carried from the bash version

- The answer store format is unchanged (`{"A|B": {"w", "at"}}`), and the
  ticket profile points at the existing file, so current rankings carry over.
- Only answers are stored, never inferences. Newest wins a contradiction.

## Open

- One session per profile, or named sessions?
- Whether Rex supports a terminal graphics protocol. Without one, image cards
  fall back to text blocks.
