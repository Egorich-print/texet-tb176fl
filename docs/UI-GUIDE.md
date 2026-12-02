# UI guide — the screens, the touch zones and the keys

This is the interaction contract the model and the application keep today.
It is a description of the tree, not a roadmap: a rule that is not here is
either not decided or not implemented. The screen geometry and the hit test
live in `crates/ui-model`; the content lives in `crates/reader-app` and
`crates/ui-kit`.

## The 13 screens

```
Home  Library  Reader  Search  Notes  Settings  Files
Network  Remote  System  Diagnostics  Firmware  Developer
```

The reader additionally has one **state** that is not a screen: the contents
menu drawn over the page. It is modal while it is open.

## Status bar

Every screen carries the same 48-pixel bar at the top, in three segments:

| Segment | Carries | Example |
|---|---|---|
| left | the screen's name | `READER` |
| centre | the page, the percentage and the chapter, when they exist | `12/345 3% Chapter two` |
| right | the count, the book's title, or the recent count | `1/20`, `Повесть с обложкой`, `3 recent` |

The bar is inverted: ink background, paper text. Text that does not fit is
cut at a character boundary; the middle segment is dropped rather than
clipped when the sides leave no room.

## Reader

The page panel is divided into thirds by the model's own tap rule:

| Where | What happens |
|---|---|
| left third | previous page |
| middle third | open the contents menu |
| right third | next page |

Keys: **Left/Right** turn the page, **Back** returns to the screen the book
was opened from, **Up/Down** move the list focus where the screen has a list.

### Contents menu

`CONTENTS` is an overlay: a bookmark row that reads `BOOKMARK THIS PAGE`
or, when the current page is already marked, `REMOVE BOOKMARK`; `NOTE`
opens a text editor; `SEARCH` opens the search screen; the book's headings
follow, indented by level with the page each starts on; and a `CLOSE` row
ends the list. The focus starts on the first chapter when there is one; on a plain
TXT without headings it starts on the bookmark row.

| Input | What happens |
|---|---|
| Up/Down | move the focus |
| OK | jump to the focused heading and close; on `CLOSE`, only close |
| Back | close |
| tap on a row | focus and jump, or close on `CLOSE` |
| tap outside | close |

While the menu is open it takes every input; the page behind it cannot be
turned. The page stays visible around the overlay: E-Ink has no dimming.

## Notes

The `NOTES` screen lists every bookmark in the reading history: the book,
the page, and the chapter label when the paginator knows one. A tap opens
that book at that page. A bookmark added from the reader's menu appears
here without a restart; the label is the chapter the page is in, or the
page number for a plain TXT.

`NOTE` opens a modal editor over the page: the same keyboard, a text buffer
that wraps in the panel, `OK` saves and `Back` cancels. A saved note is a
bookmark with a **quote** from the page, so it appears in `NOTES` as
`book.md p.5 <the note text>`. After a typography change the page number may
move; the note follows its quote to the page the quote now lives on, and a
quote that is split by a page boundary falls back to shorter prefixes.

## Search

The reader's menu has a `SEARCH` row. The `SEARCH` screen carries a query
line and a dark, rounded-key keyboard in the style of a phone keyboard:
Cyrillic by default, the `EN`/`RU` key switches the letters, `SHIFT`
changes case, `?123`/`ABC` opens a digits-and-punctuation page, and
`ПРОБЕЛ`, `DEL` and `OK` finish the row. Every key is a 64-pixel touch
target; the keys are ink on paper, the labels paper on ink.

`OK` searches **what is on the rendered pages**, case-insensitively, and
lists up to **two hundred** hits as `p.N` with a short window of the page
**around the match** (an ellipsis marks a cut). The panel shows as many rows
as fit and **scrolls**: the up and down keys move the focus, `OK` opens the
page the focused hit is on, and the status bar's right segment says which hit
of how many (`12/037`). A tap opens the hit it lands on, window or not.
`Back` leaves the screen. An empty query or no hits says `NOTHING FOUND`; the
query itself is shown as `> …`.

## Home

The `RECENT` panel lists the books the reader opened, most recent first,
with the page each was left on — `p.7/13` and a progress bar once the page
count is known. A tap reopens that book at that page. Books
removed from the store are not listed. The status bar's right segment shows
how many recent books there are.

The recent rows reserve the cover's width exactly as the library's do — on
every row of the screen when any of the listed books has a cover, on none
otherwise — and the cover is drawn in that space. "Continue reading" is a
book you recognise, not only a line of text.

The `CLOCK` panel shows the time the clock service last read, and `DEVICE`
shows the battery line, the supply state and the shelf's size. Until the
firmware has read the RTC or the ADC the panels say `--:--` and
`BATTERY --` / `NO BATTERY DATA` — never a made-up time or charge.

The `SYSTEM` panel is **one touch target**: the model routes a tap anywhere
in it to the settings screen, so the first thing it says is `SETTINGS ›`.
Under that row it carries what the device knows on the way in — whether a
card is mounted and how much room it has (`CARD 232K free`, or `NO CARD`),
and how full the store is (`STORE 149K OF 256K`).

## Library and Settings

Both are lists of touch-sized rows: a row is never shorter than **64 px**
(the model's `MIN_TOUCH`). The focused row is inverted; the value sits on
the right.

The library order is **NAME** (case-insensitive), **SIZE** (largest first)
or **RECENT** (reading history, then by name); the Settings row cycles the
same ladder and the choice travels in the reader state, so a restart keeps
it.

- When any book on the shelf has a cover, **every** row reserves its width at
  the left (45 px plus a gap) and the book's cover is drawn there; a shelf
  with no covers uses the full width for text. The reservation is per screen,
  not per row: labels that start at two different places read as a mistake.
- A row is labelled with the **title the book declares** when the card's
  import could read it (a markdown book's first heading, an EPUB's or FB2's
  own title), and with the file's name otherwise.
- A tap on a **library** row opens that book. An opened book shows its
  percentage and a progress bar; an unopened one shows its **format**
  (`EPUB`, `FB2`, `MD`, `TXT`, `CSV`, `DOCX`, `PNG`, `JPG`) — a byte count
  tells a reader nothing. A name whose extension names no format says `?`.
- A tap on a **settings** row applies it.
- A tap on a blank row area, or in the margin between the rows and the panel
  border, does nothing — it must not open the focused row by accident.
- **Back returns to the row you left**, not to the top of the list: the
  navigator remembers each screen's focus with the screen it came from.

Settings ladders:

| Row | Values |
|---|---|
| TEXT SIZE | SMALL, NORMAL, LARGE, HUGE (wrapping) |
| MARGIN | 16, 24, 32 px (wrapping) |
| LEADING | 2, 4, 6 px (wrapping) |
| FONT | information; one face |
| ABOUT | information |
| LIBRARY SORT | NAME, SIZE, RECENT (wrapping); stored in the reader state |
| CARD | opens the Files screen (information otherwise) |

Changing a reading setting re-lays out the open book **without leaving the
settings screen**; the page the reader returns to carries the new size,
margins and leading. The settings travel in the reader's state, so a restart
keeps them.

## Files

The card's browser, reached from **Settings → CARD**. It is a list of
touch-sized rows like the library's, and it browses the tree the last import
saw — the screen holds a snapshot of the card, not the card itself.

| Where | What happens |
|---|---|
| a **directory** row (marked `DIR`) | enters it; the status bar's middle segment shows the path |
| a **book** row (a reflowable format) | opens it — the book was imported into the store at boot |
| a **book** row the store could not take (marked `NOT LOADED`) | listed, and a tap does nothing: there was no room for it |
| any other file row (marked `FILE`) | listed, and not opened: this reader does not read it |
| **back** key | walks up one directory; at the card's root it leaves the screen |

An empty card says `THE CARD IS EMPTY` rather than showing nothing, and a card
that is not mounted at all says `NO CARD - INSERT A CARD` on both the Files
and Library screens — an empty library is not a missing one. The status bar's
right segment carries the card's free space (`232K free`). The rows come
directories first, then by name.

## The rules the page keeps

- A paragraph does not end on a line of one word: the word is pulled down
  from the line above when there is room (C-34).
- A heading is never the last thing on a page: the page breaks before it
  unless the space left holds the heading **and two lines of its text**
  (C-38).
- The page's lines are at least as tall as the glyphs they hold; a heading
  at twice the body's scale gets the taller line it needs.

## The rules the drawing keeps

- Two tones for panels and rows — ink and paper; **text** uses the panel's
  sixteen grey levels for an anti-aliased edge (every scale the reader uses,
  from the 4-bit coverage atlas). No animation.
- A panel's border is 2 px; a focused row is inverted rather than outlined.
- A panel's label is drawn by `ui-render`; the content starts below it, so a
  row never leaves half a glyph of the label in the margin.
- The font is the same bitmap face the book uses; a row and a line of a book
  look alike.
- The screens in `apps/ui-harness` are host renders with pinned hashes, not
  photographs of the glass.
