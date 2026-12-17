# Criminal profile (game build 1.0.2.1)

A larp mod. The game keeps a criminal profile for each player character (Jason and Lucia): a score that
crimes push down, which the game names in bands (Professional, Hardened, Violent, Psycho), and a condition that can
turn a character "cracked" or Irredeemable. This mod lets you play without it counting.

## Modes

Set it with the *Criminal profile* setting on the launcher's Mods page (default: *Crimes don't count*). The mode is
read once when the game starts, so a change applies from the next start.

| Mode | What it does |
|---|---|
| Game's own (`0`) | Nothing is placed; the game works as it does. |
| Crimes don't count (`1`) | The score may rise (good behaviour still improves it) but never drops. |
| Frozen (`2`) | The score never changes, through crime events or scripts. |

Both of the last two also stop the game making a character cracked or Irredeemable: a change of the condition to
anything but 0 is refused. Clearing it to 0 is allowed.

It only works on game build **1.0.2.1** (BLAKE3 `b99f876b...239e93`). On any other build nothing is read or changed.

## How it works

Three hooks, at the entries of:

- the game's crime and temperament event, which applies a change to a character's entry. When it returns, the score
  is put back where it was before, if the mode says the change is not wanted;
- the script function that sets a score, the same way;
- the script function that sets a condition: a refused value is replaced by the character's current one before the
  game's own code runs.

Before any hook is placed, the instructions of the game that reach these functions, their first bytes, and the
instructions that store and read the score and the condition are compared with build 1.0.2.1's. One difference
places nothing, and the log says what it was. If a hook cannot be made after another has been placed, the placed
ones stay (they cannot be taken back) and the mod reports a failure in the log.

Not touched: loading or resetting a save writes the score and condition directly, so a save's own values come
back as they were saved. No file is written and no save is edited. Turning the mod off puts nothing back: the
score stays where it is.

## Known risk

The score is restored after the game has stored its change, so the game may briefly show a "profile changed"
notification before the old value returns.

## Log

Lines under `criminal-profile` in larp's log: what was placed (or why not), `... moved a score from X to Y: put
back` (once; later ones are at debug level) and `kept N, refused condition M (3 is Irredeemable)`.

## Credits

The addresses of the temperament entry, its fields and the script functions come from the research of the
[Kerosene](https://github.com/ACDevkit/Kerosene) mod menu (MIT): `research/temperament` by lixiangwuxian (PR #35)
and `research/criminal` by Gamen0ut (PR #55), after oakboat/gta6master (MIT). The crime-event function and the
hooks are this project's own; no code was taken from them.
