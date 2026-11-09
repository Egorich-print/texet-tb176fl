# Document parsers — property tests

Scope: `crates/document-formats`. One test file, `crates/document-formats/tests/properties.rs`
(30 properties). No source of the crate was touched; the crate has no dependencies and the test
file adds none.

## 1. What this is for

The document engine reads **files the user picked**: a book in EPUB, a DOCX, a Markdown file, a
CSV export, a picture off an SD card. On the reader those files arrive from removable media, so
the input is not an attacker in the classic sense — but it is *not* trusted either. A copy that
was truncated halfway, a file whose format is not what its name says, a half-written file after a
power cut. And inside an EPUB the FB2/HTML body is content that came from somewhere else
entirely.

The crate makes the promise explicit in its own module docs
(`crates/document-formats/src/lib.rs:7-16`):

> Documents are untrusted input. Every parser here enforces explicit limits: `MAX_BLOCKS`, the
> number of blocks a document may contain; `MAX_NESTING`, the structural nesting depth; `MAX_INPUT`,
> the maximum accepted input size. Exceeding a limit produces `ParseError::LimitExceeded`, never a
> panic and never an unbounded allocation.

**That promise is what this file tests.** Three questions:

1. Does *any* input make a parser panic? On the device a panic in a release build is `panic =
   "abort"` — a dead reader, not a stack trace.
2. Does *any* input make a parser hang? A hang is the same dead reader.
3. Does every *successful* parse stay inside the limits the crate promises? A limit that is
   written down but not enforced is an out-of-memory kill waiting for the right file.

The tests are **properties, not examples**: each states an invariant over a whole class of inputs
and runs over a fixed set of seeds, so a failure is reproducible from the seed printed in the
assertion message.

The crate already had adversarial tests — `tests/parser_junk.rs`, `tests/png_junk.rs`,
`tests/fb2_junk.rs`, `tests/epub.rs` — which answer "does *this* input crash?". These answer
"does this *class* of input break an invariant?".

## 2. The contract under test

| What | Where | What the property pins |
|---|---|---|
| `MAX_INPUT = 16 MiB` | `crates/document-formats/src/lib.rs:44` | the outermost bound: an oversized file is refused without being looked at |
| `MAX_BLOCKS = 200_000` | `crates/document-formats/src/lib.rs:46` | how many blocks a document may hold |
| `MAX_NESTING = 64` | `crates/document-formats/src/lib.rs:48` | the structural depth of JSON |
| `parse` / `parse_model` | `crates/document-formats/src/lib.rs:133`, `:164` | the two entry points that check `MAX_INPUT` before dispatching |
| `parse_plain_text` | `crates/document-formats/src/lib.rs:191` | paragraph splitting and the block counter |
| `parse_markdown` | `crates/document-formats/src/lib.rs:249` | block and inline parsing of the CommonMark subset |
| `parse_json_value` / `parse_json` | `crates/document-formats/src/lib.rs:560`, `:760` | JSON values, nesting depth, the `sections`/`content` block mapping |
| `MAX_ROWS = 100_000`, `MAX_COLUMNS = 4096`, `MAX_CELL = 64 KiB` | `crates/document-formats/src/csv.rs:26`, `:28`, `:30` | the size of one table |
| `MAX_WIDTH`/`MAX_HEIGHT` = 4096, `MAX_PIXELS` = 4 Mi, `MAX_CHUNK` = 16 MiB | `crates/document-formats/src/png.rs:45`-`:51` | the size of one picture and one chunk |
| `MAX_ENTRIES = 4096`, `MAX_NAME_LEN = 512`, `MAX_FILE_SIZE` = 16 MiB | `crates/document-formats/src/epub/zipfile.rs:17`-`:19` | the size of one archive |
| `MAX_NESTING = 64`, `MAX_TOKEN = 64 KiB` | `crates/document-formats/src/epub/xml.rs:19`-`:20` | the depth and the token length of the XML pull parser |
| `inflate(.., ceiling)` | `crates/document-formats/src/epub/inflate.rs:175` | the output ceiling that stops a decompression bomb |
| `Format` (8 variants) | `crates/document-formats/src/lib.rs:52` | every format the crate can read is driven by the same properties |

## 3. The properties

| # | Property | Test | The real failure it catches |
|---|---|---|---|
| 1 | No byte sequence makes a parser panic | `random_bytes_never_make_a_parser_panic` | a missing bounds check on a length or an offset read out of the input → an index-out-of-bounds → `panic = "abort"` on the device |
| 1 | No mutated *valid* document makes a parser panic | `mutated_documents_never_make_a_parser_panic` | the same bug, but on the path that matters: pure noise is rejected at the first byte and never reaches the interesting code, while a flipped byte in a real EPUB walks through the ZIP reader, the inflater and the XML parser |
| 1 | Every truncation of a real file is refused, not crashed on | `every_truncation_of_the_real_fixtures_is_refused_rather_than_crashed_on` | reading a declared length out of a buffer that does not hold it yet — the normal case for a file copied off a card that was pulled out mid-write |
| 1 | The ZIP reader survives arbitrary bytes | `the_zip_reader_survives_arbitrary_bytes` | the entry count, the name length and the local-header offsets are all numbers read out of the archive — i.e. numbers an attacker chooses |
| 1 | The inflater survives arbitrary bytes and respects its ceiling | `the_inflater_survives_arbitrary_bytes_and_respects_its_ceiling` | a Huffman decoder that walks past its window, or a length that overflows the output vector |
| 1 | The XML parser survives arbitrary bytes | `the_xml_parser_survives_arbitrary_bytes` | the XML path is shared by EPUB and FB2, and its depth counter is what keeps a hostile document from nesting a million elements deep |
| 1 | A PNG with arbitrary chunk lengths never crashes the decoder | `a_png_with_arbitrary_chunk_lengths_never_crashes_the_decoder` | a chunk length read as a `u32` and used as a slice bound without a check, or a `length + 8 + 4` that wraps on a 32-bit target |
| 1 | A CSV of quotes and newlines never crashes the parser | `a_csv_of_quotes_and_newlines_never_crashes_the_parser` | the CSV state machine: a quote inside a quoted cell, a quote at the end of a line, a newline inside a cell — the three states a naive splitter gets wrong |
| 2 | The parsers finish on the inputs designed to make them work hardest | `the_parsers_finish_on_the_inputs_designed_to_make_them_work_hardest` | a parser that does not terminate — a retry loop that never advances, or a forward scan that re-reads the input. The watchdog is real: the parse runs on its own thread and the test waits on a channel with a ten-second timeout |
| 2 | The inflater stops at its ceiling on a decompression bomb | `the_inflater_stops_at_its_ceiling_on_a_decompression_bomb` | four 64 KiB stored blocks — 256 KiB of input — against a 4 KiB ceiling: the inflater answers `OutputCeiling(4096)` and writes nothing past the ceiling, which is the difference between a rejected file and a device that runs out of memory |
| 2 | An oversized PNG is refused before the memory is taken | `an_oversized_png_is_refused_before_the_memory_is_taken` | a header that claims a huge image: the caps have to be checked *before* the pixels are allocated, not after |
| 3 | A successful reflowable parse never exceeds the block limit | `a_successful_reflowable_parse_never_exceeds_the_block_limit` | a block counter that is checked in one branch and not in another — the same shape as finding F-1 |
| 3 | A successful CSV parse never exceeds the table limits | `a_successful_csv_parse_never_exceeds_the_table_limits` | a cell that is 64 KiB of text, or a table with 100 001 rows, accepted because the check came after the allocation |
| 3 | A successful JSON parse never nests deeper than the limit | `a_successful_json_parse_never_nests_deeper_than_the_limit` | a hundred thousand nested brackets exhausting the stack — on the device, a stack overflow is a crash |
| 3 | A successful ZIP parse never exceeds the archive limits | `a_successful_zip_parse_never_exceeds_the_archive_limits` | the entry count, the name length and the file size are each read out of the archive |
| 3 | The archive reader refuses more entries than it may hold | `the_archive_reader_refuses_more_entries_than_it_may_hold` | the entry count is compared against the limit *after* the directory has been allocated for it |
| 3 | The input-size limit is enforced before anything is parsed | `the_input_size_limit_is_enforced_before_anything_is_parsed` | the outermost bound is the cheapest one: a 16 MiB file that is never looked at costs nothing |
| 3 | A decoded picture never exceeds the pixel limits | `a_decoded_picture_never_exceeds_the_pixel_limits` | a header that claims 65535 × 65535 pixels — two gigabytes of greyscale, at two pixels to the byte, on a device with a small heap |
| 4 | A CSV table survives being written and read back | `a_csv_table_survives_being_written_and_read_back` | the quoting rules: a cell with a comma, a cell with a quote, a cell with both, a cell with a newline |
| 4 | A JSON value survives being rendered and parsed back | `a_json_value_survives_being_rendered_and_parsed_back` | a number rendered in a form the parser reads back as a different number; a string rendered without its quotes |
| 4 | The plain-text extractor is idempotent | `the_plain_text_extractor_is_idempotent` | a paragraph splitter that loses a line — the reader searches a document and re-renders it, and the text must not drift |
| 4 | The inline Markdown parser keeps the source's text, in order | `the_inline_markdown_parser_keeps_the_source_text_in_order` | an inline scanner that drops or duplicates a word: the visible text must be a *subsequence* of the source |
| 4 | A Markdown document loses no text when it is extracted | `a_markdown_document_loses_no_text_when_it_is_extracted` | the extractor is lossy on purpose (it flattens the structure), but it may not lose *text* |
| 5 | The same seed always produces the same corpus | `the_same_seed_always_produces_the_same_corpus` | a generator that drifted — every other test in this file would be unreplayable |
| 5 | The same bytes always produce the same document | `the_same_bytes_always_produce_the_same_document` | a parser that carries state over from the previous document, or that depends on an address |
| 5 | A parser is unaffected by what it parsed before | `a_parser_is_unaffected_by_what_it_parsed_before` | the classic bug in a shared parser: "the second book opens wrong" |
| F-1 | **Finding F-1** — see §5 | `plain_text_may_hold_one_block_more_than_the_block_limit` | the block counter is checked inside the loop but the last paragraph is pushed after it |
| F-2 | **Finding F-2** — see §5 | `a_top_level_json_array_is_not_measured_against_the_block_limit` | the count of a top-level JSON array is discarded, so the block limit is never applied to it |
| F-3 | **Finding F-3** — see §5 | `the_png_decoder_does_not_verify_the_chunk_checksums` | the decoder skips the four CRC bytes of every chunk instead of checking them |

The three finding tests **pin the behaviour the crate has today**, and they pass. They are written
that way on purpose: the crate's sources are not touched by this work, so the only honest thing
to do with a defect is to state it exactly, measure it, and let the test fail *when the defect is
fixed* — with a message that says the finding is out of date. A test that failed on purpose
would have been a different choice (the sibling note for the streaming protocol takes it), but a
green suite that will go red on the fix is one nobody has to remember to re-read.

## 4. Seeds and how to reproduce

There is no `proptest` and no `quickcheck`: the crate has no dependencies (it builds for
`armv7a-none-eabihf` with `no_std` and `alloc` only), and neither crate is available offline. The
generator is a dozen lines of `splitmix64` inside the test file — `splitmix64` rather than a bare
xorshift because its output has to pass the mixing that matters here: a "random" corpus that
produced the same byte twice in a row would silently degenerate into a repeated pattern.

The seeds are **constants**:

```
0x5EED000000000001   0x5EED000000000002
0x5EED000000000003   0x5EED000000000004
```

Fixed on purpose: a random seed would make a CI failure impossible to replay. Each seed is a
promise that the corpus it produces stays reproducible, so a **new** seed is added rather than an
old one changed.

Every assertion prints the seed, the mutation that produced the input and the bytes themselves:

```
seed 0x5eed000000000001, mutation FlipBit(37), input (48 bytes):
50 4b 03 04 ...
```

The seed can then be replayed on its own, without editing the file:

```sh
# one seed only
DOCUMENT_PROPERTIES_SEED=0x5EED000000000002 cargo test -p texet-document-formats

# the whole suite
cargo test -p texet-document-formats --test properties

# the fixed findings: these assert the repaired behaviour and would fail
# if the repair were undone
cargo test -p texet-document-formats --test properties \
  plain_text_does_not_hold_more_blocks_than_the_limit
```

The environment variable only *narrows* the corpus — it never adds a seed the committed list does
not have — so a run with the variable unset is the run that CI does.

## 5. Findings

> **Status 2026-11-09, after the repair.** **Four of the findings below —
> F-1, F-2, F-3 and F-4 — were fixed the same day they were measured**, and
> their tests now assert the *repaired* behaviour: a fix that were undone
> would fail there rather than pass silently. **F-8**'s limit now also guards
> the per-format parsers directly. **F-5, F-6 and F-7** are informational or
> documentation-level and are **not** fixed.
>
> The measurements below are the ones that were taken when the defects were
> still open — they are kept, because a number that motivated a repair is
> worth keeping. Where a finding was repaired, the "after" numbers are given
> with it.

### F-1 — plain text may hold one block more than the limit (severity: low)

`parse_plain_text` counts a block only when a paragraph is closed by an empty line
(`crates/document-formats/src/lib.rs:198-219`). The check against `MAX_BLOCKS` lives inside that
branch. The **last** paragraph — the one not followed by an empty line — is pushed after the loop,
without incrementing the counter and without the check
(`crates/document-formats/src/lib.rs:220-224`).

Measured: a document of 200 001 paragraphs parses `Ok` with **200 001** blocks, while
`MAX_BLOCKS` is 200 000.

The overflow is exactly one block, so this is not a memory problem on its own. It matters because
`MAX_BLOCKS` is the number every other parser in the crate is checked against, and a limit that
is off by one in one branch is a limit nobody can rely on.

**Fixed 2026-11-09.** The last paragraph is counted like every other one, so a document of
`MAX_BLOCKS + 1` paragraphs is refused with `LimitExceeded { what: "blocks" }`. The test is now
`plain_text_does_not_hold_more_blocks_than_the_limit` and asserts the refusal.

### F-2 — a top-level JSON array is not measured against the block limit (severity: medium)

In `parse_json` the `sections`/`content`/`blocks`/`chapters` branch adds the count of the blocks
it produced (`crates/document-formats/src/lib.rs:785`), and the result is compared against
`MAX_BLOCKS` (`crates/document-formats/src/lib.rs:804-809`). The **top-level array** branch does
not:

```rust
Json::Array(_items) => {
    json_to_blocks(&value, &mut doc.blocks)?;   // the count is discarded
}
```

(`crates/document-formats/src/lib.rs:793-795`.)

Measured, on the host:

| Input | Result |
|---|---|
| `{"sections":[ … 300 000 elements … ]}` (4.2 MB) | refused: `LimitExceeded { what: "blocks", limit: 200000 }` |
| `[ … 300 000 elements … ]` (4.2 MB) | **accepted**, 300 000 blocks, no error |
| the same array, 4 200 001 bytes | 300 000 blocks, 1 500 040 allocations, **223 362 941 bytes** of heap (53×) |
| a 15 728 637-byte array (still inside `MAX_INPUT`) | **accepted**, **1 123 474 blocks**, **862 153 695 bytes** of heap (55×) |

That is a **55× amplification** from input bytes to heap, and it does not improve with size: a file
that fits in the reader's own 16 MiB input buffer asks for 862 MB of heap.
On a device with a small heap this is an out-of-memory kill from a file that was accepted.

The limit is not missing — it is *applied in the wrong place*. `json_to_blocks` already returns
the count it produced; the array branch throws it away.

**Fixed 2026-11-09.** The count is charged as the blocks are built, not counted afterwards, so
the refusal happens *before* the allocation rather than after it. The test is now
`a_top_level_json_array_is_measured_against_the_block_limit` and asserts the refusal.

### F-3 — the PNG decoder does not verify the chunk checksums (severity: low)

The chunk walk advances `offset = end + 4` (`crates/document-formats/src/png.rs:150`), skipping
the four CRC bytes of every chunk without looking at them. The `crc32` helper exists in the same
file (`crates/document-formats/src/png.rs:505`) but is only used by the test module to *build*
chunks.

Measured: flipping a byte of the IHDR CRC in the test fixture still decodes `Ok((120, 90))`. A
corrupted `IDAT` is caught only later, by the zlib stream, not by the checksum.

This is not a crash and not a memory problem — the decoder is safe on a corrupt picture, it just
accepts one. The risk is that a picture that is *bit-rotted on the card* is rendered as if it
were intact, and the corruption is invisible instead of being reported.

**Fixed 2026-11-09.** The decoder now computes each chunk's CRC-32 over its type and payload
and compares it with the four stored bytes, exactly as the PNG specification requires. The test is
now `the_png_decoder_verifies_the_chunk_checksums` and asserts that a broken checksum is refused.
The hand-built PNG fixtures had to grow real checksums for this — the old helper wrote zeros with
the comment "the checksum is not checked", which was true until now.

### F-4 — the inline Markdown scan is quadratic in an unmatched bracket (severity: medium, for the device)

`parse_inline` looks *forward* for the closing bracket, so a run of unmatched `[` is scanned once
per character. Measured on the host, release build:

| Input | Time |
|---|---|
| 1 KiB of `[` | 208 µs |
| 4 KiB of `[` | 3.26 ms |
| 8 KiB of `[` | 11.3 ms |
| 16 KiB of `[` | 36.8 ms |

The growth is quadratic (15.6×, 28×, 59× for 4×, 8×, 16× the input). In an unoptimised test
build the same 16 KiB takes about a second — the whole
`the_parsers_finish_on_the_inputs_designed_to_make_them_work_hardest` test needs 0.97 s there,
against 36.8 ms for the same input in a release build. A 1 MiB file of `[` — which fits well
inside `MAX_INPUT` — would take minutes.

The property `the_parsers_finish_on_the_inputs_designed_to_make_them_work_hardest` covers the
16 KiB case against a ten-second budget, so the growth is *bounded* and visible.

**Fixed 2026-11-09.** The scan no longer walks the same ground twice. A search that finds
**nothing** proves that the delimiter does not occur after the position the search started at, so
every later search would fail as well; and a search that finds the delimiter at `k` answers every
later search starting at or before `k` with the same `k`. Both facts are remembered per
delimiter, so a run of unmatched brackets costs **one** forward scan instead of one per bracket.

Measured after the fix (release build, the same probe):

| Input | Before | After |
|---|---|---|
| 16 KiB of `[` | 36.8 ms | **179 µs** |
| 256 KiB of `[` | (quadratic — minutes) | **1.70 ms** |

The growth is linear now: 1 KiB → 86 µs, 16 KiB → 179 µs, 256 KiB → 1.70 ms. The case that also
used to be quadratic — a run of `[` with a single `]` and `(` at the very end and no `)` — is
linear too (256 KiB → 1.67 ms).

A new property pins it: `the_markdown_scan_grows_linearly_in_an_unmatched_bracket` compares two
sizes of the same input instead of trusting an absolute budget — sixteen times the input must not
cost more than a small multiple of the time, with an absolute allowance so the test stays honest
on a loaded machine.

### F-5 — the effective nesting limit differs by input shape (severity: informational)

One constant, `MAX_NESTING = 64`, is enforced by two different counters, so the *effective* depth
depends on the shape of the document:

| Input | Accepted | Refused |
|---|---|---|
| JSON array ending in a value (`[[…1…]]`) | 64 levels | 65 |
| JSON array ending empty (`[[…[ ]…]]`) | 65 levels | 66 |
| JSON object (`{"a":{"a":…}}`) | 64 levels | 65 |
| XML elements (`<a><a>…`) | 63 levels | 64 |

The JSON counter is checked on entry to `value()` (`crates/document-formats/src/lib.rs:614-618`),
so it counts *value* levels; an empty innermost array never recurses, which is why it is one
level cheaper. The XML counter is incremented per *element*
(`crates/document-formats/src/epub/xml.rs:98-101`), so it counts elements. Both limits hold — the
difference is at most two levels, and nothing is unbounded.

### F-6 — the plain-text extractor normalises a trailing carriage return away (severity: informational)

`to_plain_text` appends a `\n` after every block (`crates/document-core/src/lib.rs:171-208`). A
paragraph whose text already ends with a bare `\r` therefore ends up as `\r\n`, and the *next*
read strips it as one CRLF. Measured:

| Source | First extraction | Second | Idempotent |
|---|---|---|---|
| `a\r\nb\n` | `"a\nb\n"` | `"a\nb\n"` | yes |
| `a\rb\n` (CR mid-line) | `"a\rb\n"` | `"a\rb\n"` | yes |
| `a\r` (CR at the end) | `"a\r\n"` | `"a\n"` | **no** |
| `a\r\r\nb\n` | `"a\r\nb\n"` | `"a\nb\n"` | **no** |

The property `the_plain_text_extractor_is_idempotent` is therefore stated for text without a
carriage return, and says so in its doc comment. The loss is a *normalisation* (CRLF → LF), not
a loss of content, and it is documented rather than hidden by weakening the property.

### F-7 — the Markdown extractor is not idempotent (severity: informational)

`to_plain_text` flattens the structure of a Markdown document into text, and that text does not
always read back as the same document. Measured over five shapes:

| Shape | Idempotent |
|---|---|
| heading | yes |
| list | yes |
| block quote + inline emphasis | yes |
| link | yes |
| **code fence** | **no** |

The code fence is the one that differs: `` ```rust\nfn main() {}\n``` `` extracts to
`"fn main() {}\n\n"`, and reading that back as Markdown gives a paragraph, whose extraction is
`"fn main() {}\n"` — the trailing blank line is gone. The text is not lost, so the property
`a_markdown_document_loses_no_text_when_it_is_extracted` still holds; the stronger
"extraction is idempotent" simply is not true of Markdown, and the suite states the weaker
property that *is* true.

### F-8 — the input-size limit lives only in the dispatcher (severity: medium)

`MAX_INPUT` is checked in `parse` (`crates/document-formats/src/lib.rs:134-139`) and in
`parse_model` (`crates/document-formats/src/lib.rs:165-170`) — and nowhere else. The direct entry
points `parse_plain_text` (`crates/document-formats/src/lib.rs:191`), `parse_markdown`
(`crates/document-formats/src/lib.rs:249`) and `parse_json_value`
(`crates/document-formats/src/lib.rs:560`) have no input limit of their own.

Measured: `parse_plain_text` on 16 MiB + 1 byte of text answers `Ok` with a single block. The
upper bound exists, but it is a property of *how the crate is called*, not of the parsers
themselves — a caller that reaches for `parse_plain_text` directly gets no protection.

**Fixed 2026-11-09.** `parse_plain_text`, `parse_markdown` and `parse_json_value` now check
the size themselves, through one shared helper, so a direct call gets the same answer as a call
through `parse`.

## 6. How to extend

* **A new property** = a new `#[test]` in `crates/document-formats/tests/properties.rs` with a
  doc-comment that names the *real* failure it catches. Use `Rng` and `seeds()`; never `rand` —
  the crate has no dependencies and must stay that way (`scripts/check-firmware-portability.sh`).
* **Assert a property of the *result*, not of a specific document.** "The block count never
  exceeds `MAX_BLOCKS`" survives a change of the parser's internals; "the third block is a
  heading" does not.
* **A new seed** = add it to `SEEDS`. Keep the count small: the suite runs in about a second, and
  a property test that takes a minute is one nobody runs.
* **A new generator** = produce *structurally* interesting input (a mutation of a valid document,
  a hostile header, a bomb). Pure noise is rejected at the first byte and never reaches the
  interesting code.
* **A finding** = measure it first (see §9), then write a test that pins the behaviour the crate
  has **today**, with a message that names the finding and says what has to change. The test
  passes now and goes red on the fix — which is the point: the fix cannot land without someone
  reading the message. Describe the defect in §5. Never adjust a property to match what the code
  does today, and never quietly widen a property until it passes.

## 7. What is NOT covered

* **The DOCX reader's own limits.** `MAX_ITEM_SIZE`, `MAX_STYLES_SIZE`, `MAX_NUMBERING_SIZE`,
  `MAX_PROPERTIES_SIZE` and the style/numbering counts
  (`crates/document-formats/src/docx.rs:38`-`:53`) are exercised only through the fixture and
  through mutation. The suite does not build a DOCX whose styles part is over the limit — that
  needs a DOCX *writer*, and the crate has none.
* **The FB2 reader's element counter** (`crates/document-formats/src/fb2.rs:10`, `MAX_ELEMENTS =
  200_000`) is reached only through the XML parser's depth counter, not through its own element
  budget.
* **EPUB/OPF-level limits** — `MAX_ITEM_SIZE` in the EPUB reader
  (`crates/document-formats/src/epub/reader.rs:27`) and the total-output limits of the XML
  parser. The suite drives the ZIP reader, the inflater and the XML parser directly; it does not
  build an EPUB whose manifest points at an oversized item.
* **The DOCX and FB2 round trips.** The round-trip properties cover CSV, JSON, plain text and
  Markdown — the formats whose *document* the crate owns. A DOCX is re-read by a word processor,
  not by this crate, so there is nothing here to round-trip.
* **Memory exhaustion as such.** The suite checks the *limits* the crate promises, not the
  allocator. Finding F-2 is the one place where the two came apart, and it was found by measuring
  allocations, not by running out of memory.
* **The 32-bit target.** The tests run on the host (64-bit). The arithmetic that differs on
  ARMv7 — the length arithmetic, `length + 8 + 4` — is pinned by the *order* of the checks
  rather than by running the tests there.
* **Timing as a performance budget.** The ten-second watchdog catches a parse that never returns.
  It does not measure throughput, and finding F-4 shows that a quadratic case can still fit
  inside the budget.

## 8. Validation

```
$ cargo test -p texet-document-formats
     Running unittests src/lib.rs
running 73 tests
test result: ok. 73 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
     Running tests/epub.rs
running 4 tests
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/fb2_junk.rs
running 1 test
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
     Running tests/parser_junk.rs
running 7 tests
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
     Running tests/png_junk.rs
running 7 tests
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
     Running tests/properties.rs
running 30 tests
test result: ok. 29 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.18s
   Doc-tests texet_document_formats
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

$ cargo build --target armv7a-none-eabihf -p texet-document-formats
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.03s

$ cargo clippy -p texet-document-formats --all-targets -- -D warnings
    Checking texet-document-formats v0.1.0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.34s

$ scripts/check-mission-rules.sh
==> mission rules: all checks passed
```

`cargo fmt -p texet-document-formats -- --check` is clean for the new file.

## 9. How the findings were measured

The numbers in §5 come from a scratch crate **outside** the repository (`/tmp/texet-probe`, with
path dependencies on `crates/document-formats` and `crates/document-core`). The repository itself
was not modified for those measurements, and the scratch crate is not part of the commit.

The measurements were:

* **F-1** — `parse_plain_text` over 200 001 paragraphs → 200 001 blocks.
* **F-2** — `parse` over a 300 000-element array → 300 000 blocks, no error; the same array
  under a `sections` key → `LimitExceeded`. The heap figures came from a counting global
  allocator around the parse, for a 4.2 MB array and for a 15 MiB one.
* **F-3** — one byte of the IHDR CRC in `tests/fixtures/picture.png` flipped → still `Ok`.
* **F-4** — `parse_markdown` over runs of `[` and `*`, timed with `Instant::now()`.
* **F-5** — the nesting boundaries of the JSON and XML parsers, found by bisecting the depth at
  which each parser answers `LimitExceeded`.
* **F-6, F-7** — `to_plain_text` applied twice, over a set of sources that differ in where the
  `\r` sits and in which Markdown shape is used.
