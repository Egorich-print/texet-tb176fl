#!/usr/bin/env python3
"""Checks the XML pull-parser against **expat** — Python's own XML.

Why this exists
---------------

The reader opens an EPUB, an FB2 book and a Word document, and all three
go through the same hand-written XML pull-parser
(`crates/document-formats/src/epub/xml.rs`). That parser was checked by its
**own** unit tests — and a test that compares our parser with our parser
compares the code with itself: it cannot see a wrong constant. The JPEG
decoder's cosine table carried **two** wrong constants for a whole release
and every test in the crate passed, because the picture it produced still
looked like a photograph (E-342). Only an **outside** implementation can
see a wrong constant.

So the rule is: our parser's event stream must agree with **expat** — the
XML parser inside Python, reached through `xml.etree.ElementTree` — event
by event, over a corpus of XML documents. Nobody in this repository wrote
expat.

What the rule asks
------------------

* For every document **both** parsers accept, the two event streams must be
  **the same**: the same elements in the same order, the same attribute
  names and values, the same text.
* For every document one parser **refuses** and the other accepts, the
  difference is one of **acceptance policy**, not of content. It is
  reported in its own section and has to be **approved**: named in
  `ACCEPTANCE_ALLOWLIST` together with the reason it is allowed. An
  unapproved divergence fails the check.
* The corpus carries at least one document per feature the parser claims to
  support, and at least one malformed document per rejection rule.

The check can be wrong in one way only, and it is guarded: if the reference
or our binary cannot be produced, the script **says so and fails**. It never
reports "passed" for a comparison it did not make (E-341).

What is normalised, and why
---------------------------

Three things are put into the same shape on both sides, and every one of
them is a property of the **reference**, not of our parser:

* **Text runs are coalesced.** Our parser returns one `Text` event per run
  of character data; expat hands the same run out in several pieces.
* **A self-closing tag is a start and an end.** Our parser has an `Empty`
  event for `<a/>`; expat reports that tag as a start followed by an end.
* **Names keep their prefix.** Our parser does not resolve namespaces —
  `dc:title` is one name, and that is a documented design choice, not a
  defect. Expat's namespace view rewrites the name to `{uri}title` and drops
  the prefix, so the oracle puts the prefix back from the document's own
  namespace declarations. The attributes are compared the same way, and the
  namespace declarations themselves are compared as a set: expat's view
  does not keep their place among the other attributes.

Usage: scripts/check-xml-reference.py [--self-test]
"""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import sys
import tempfile

try:
    import xml.etree.ElementTree as ET
except ImportError as error:  # pragma: no cover - the reference is missing
    print(
        f"    FAIL: Python has no xml.etree.ElementTree here ({error}).\n"
        "  The XML parser then has **no** independent check on this machine,\n"
        "  and this script refuses to report a pass it did not earn.",
        file=sys.stderr,
    )
    print("==> XML reference: FAILED", file=sys.stderr)
    raise SystemExit(1)

ROOT = pathlib.Path(__file__).resolve().parent.parent
CRATE = ROOT / "crates/document-formats"
CORPUS = CRATE / "tests/fixtures/xml"
EXAMPLE_SOURCE = CRATE / "examples/xml_dump.rs"
EXAMPLE_NAME = "xml_dump"
XML_SOURCE = CRATE / "src/epub/xml.rs"

# The namespace the `xml` prefix is bound to by the specification itself.
# Expat never reports it as a declaration, so the oracle has to know it.
XML_NAMESPACE = "http://www.w3.org/XML/1998/namespace"

# The divergences in **acceptance policy** — one parser accepts a document
# the other refuses. They are not content: they are the two parsers'
# contracts, and each of them has to be named here, with the reason it is
# allowed. The list starts empty; an entry is a decision, not a default,
# and a divergence that is not in it fails the check.
ACCEPTANCE_ALLOWLIST = {
    ("digit-leading-name.xml", "ours-accepts"): (
        "our parser accepts a name that starts with a digit; XML's "
        "NameStartChar does not. The parser is deliberately lenient here "
        "(E-351)."
    ),
    ("mismatched-end-tag.xml", "ours-accepts"): (
        "our parser does not check that an end tag matches the open start "
        "tag; expat refuses the document. The parser is deliberately lenient "
        "here (E-351)."
    ),
    ("duplicate-attribute.xml", "ours-accepts"): (
        "our parser accepts the same attribute twice; expat refuses the "
        "document. The parser is deliberately lenient here (E-351)."
    ),
    ("undeclared-prefix.xml", "ours-accepts"): (
        "our parser accepts a prefixed name whose prefix was never "
        "declared; expat refuses the document. The parser does not resolve "
        "namespaces at all, so it has no way to know (E-351)."
    ),
    ("text-after-root.xml", "ours-accepts"): (
        "our parser accepts character data after the root element; expat "
        "refuses the document (E-351)."
    ),
    ("too-many-attributes.xml", "ours-rejects"): (
        "our parser caps an element at 256 attributes and refuses the "
        "257th; expat has no such cap. The cap is the parser's bound on "
        "untrusted input (E-351)."
    ),
    ("nesting-too-deep.xml", "ours-rejects"): (
        "our parser caps the nesting at 64 and refuses a deeper document; "
        "expat has no such cap. The cap is the parser's bound on untrusted "
        "input (E-351)."
    ),
    ("token-too-long.xml", "ours-rejects"): (
        "our parser caps a token at 64 KiB and refuses a longer one; expat "
        "has no such cap. The cap is the parser's bound on untrusted input "
        "(E-351)."
    ),
}


# The corpus's file names: the documents the parser is asked about, and the
# ones it is asked to refuse. The EPUB's own documents are in it under
# **their** names — `container.xml`, `content.opf`, `chapter.xhtml` — so the
# corpus is not read by one extension but by three.
CORPUS_PATTERNS = ("*.xml", "*.opf", "*.xhtml")

# The corpus must not be quietly emptied: a check that compares less than it
# did is still a green check, and nobody would notice.
MINIMUM_DOCUMENTS = 20


class CheckError(Exception):
    """The check could not be made at all."""


# --- The reference ----------------------------------------------------------


class Oracle:
    """Python's own XML — expat, reached through `xml.etree.ElementTree`.

    ElementTree hands the events to a *target* in document order, and this
    class is that target: it records what the parser says and changes
    nothing. The work is expat's, which is the point — nobody in this
    repository wrote it.

    Expat resolves namespaces, so the names arrive as `{uri}local`. Our
    parser does not resolve them and keeps the prefix, so the prefix is put
    back from the document's own declarations.
    """

    def __init__(self) -> None:
        self.events: list[tuple] = []
        # The namespace declarations in scope: (prefix, uri).
        self.scope: list[tuple[str, str]] = []
        # The declarations expat announced for the element being started.
        self.pending: list[tuple[str, str]] = []

    # --- the target's interface --------------------------------------------

    def start_ns(self, prefix: str, uri: str) -> None:
        self.pending.append((prefix, uri))

    def end_ns(self, prefix: str) -> None:
        for index in range(len(self.scope) - 1, -1, -1):
            if self.scope[index][0] == prefix:
                del self.scope[index]
                return
        raise CheckError(
            f"expat ended a namespace declaration that was never made: {prefix!r}"
        )

    def start(self, tag: str, attrib: dict) -> None:
        # The element's own declarations are in scope for the element and
        # for its attributes, so they are taken into the scope first.
        declarations = []
        for prefix, uri in self.pending:
            self.scope.append((prefix, uri))
            name = "xmlns" if prefix == "" else f"xmlns:{prefix}"
            declarations.append((name, uri))
        self.pending.clear()
        attributes = [(self.qualified(key), value) for key, value in attrib.items()]
        ordered, declared = split_attributes(attributes + declarations)
        self.events.append(("start", self.qualified(tag), ordered, declared))

    def end(self, tag: str) -> None:
        self.events.append(("end", self.qualified(tag)))

    def data(self, text: str) -> None:
        self.events.append(("text", text))

    def close(self) -> None:
        return None

    # --- the names ----------------------------------------------------------

    def qualified(self, name: str) -> str:
        """The name as the document wrote it — prefix and all."""
        if not name.startswith("{"):
            return name
        uri, _, local = name[1:].partition("}")
        prefix = self.prefix_for(uri)
        return f"{prefix}:{local}" if prefix else local

    def prefix_for(self, uri: str) -> str:
        """The prefix the document bound to `uri`."""
        if uri == XML_NAMESPACE:
            return "xml"
        prefixes: list[str] = []
        for prefix, bound in self.scope:
            if bound == uri and prefix not in prefixes:
                prefixes.append(prefix)
        if len(prefixes) > 1:
            raise CheckError(
                "the document binds two prefixes to the same namespace "
                f"({', '.join(repr(p) for p in prefixes)}), so the oracle "
                "cannot tell which of them the document itself used"
            )
        return prefixes[0] if prefixes else ""


def reference_events(document: pathlib.Path) -> tuple[bool, list]:
    """The oracle's answer for one document: (accepted, events).

    A document expat **refuses** is a verdict, not a failure: the rule
    compares the two parsers' verdicts. A file the oracle cannot process at
    all — unreadable, or a name it cannot reproduce — is a failure of the
    check, and it is raised.
    """
    oracle = Oracle()
    parser = ET.XMLParser(target=oracle)
    try:
        parser.feed(document.read_bytes())
        parser.close()
    except ET.ParseError:
        return False, []
    except CheckError:
        raise
    except Exception as error:
        # Any failure here is the check's own: the oracle could not reach a
        # verdict about this document, and the check must say so rather than
        # quietly skip it.
        raise CheckError(
            f"the oracle could not read {document.name}: {error}\n"
            "  The XML parser then has **no** independent check on this\n"
            "  document, and this script refuses to report a pass it did not earn."
        )
    return True, coalesce(oracle.events)


# --- Our own implementation -------------------------------------------------


def build_example(manifest: pathlib.Path | None = None) -> pathlib.Path:
    """Builds the example that prints our parser's events, and returns it.

    The binary is built **from this tree**, so the comparison is against
    the parser that is in the tree now — not against a copy of it, and not
    against a stale build.
    """
    cargo = shutil.which("cargo")
    if cargo is None:
        raise CheckError(
            "cargo is not on the PATH, so our parser cannot be run.\n"
            "  The XML parser then has **no** independent check on this\n"
            "  machine, and this script refuses to report a pass it did not earn."
        )
    if manifest is None:
        command = [
            cargo,
            "build",
            "-p",
            "texet-document-formats",
            "--example",
            EXAMPLE_NAME,
            "--message-format=json",
        ]
        cwd = ROOT
    else:
        command = [
            cargo,
            "build",
            "--example",
            EXAMPLE_NAME,
            "--manifest-path",
            str(manifest),
            "--message-format=json",
        ]
        cwd = manifest.parent
    result = subprocess.run(
        command,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        timeout=1800,
    )
    if result.returncode != 0:
        raise CheckError(
            f"the example did not build (exit {result.returncode}):\n"
            + (result.stderr.strip() or result.stdout.strip())
        )
    for line in result.stdout.splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        if message.get("reason") != "compiler-artifact":
            continue
        if message.get("target", {}).get("name") != EXAMPLE_NAME:
            continue
        executable = message.get("executable")
        if executable:
            return pathlib.Path(executable)
    raise CheckError(
        "cargo did not report the example's binary, so our parser cannot be run.\n"
        "  The XML parser then has **no** independent check on this machine,\n"
        "  and this script refuses to report a pass it did not earn."
    )


def unescape(field: str) -> str:
    """The example's escaping, read back."""
    out: list[str] = []
    index = 0
    while index < len(field):
        character = field[index]
        if character != "\\":
            out.append(character)
            index += 1
            continue
        index += 1
        if index >= len(field):
            raise CheckError("the dump ends with a lone backslash")
        marker = field[index]
        index += 1
        if marker == "\\":
            out.append("\\")
        elif marker == "s":
            out.append(" ")
        elif marker == "=":
            out.append("=")
        elif marker == '"':
            out.append('"')
        elif marker == "n":
            out.append("\n")
        elif marker == "r":
            out.append("\r")
        elif marker == "t":
            out.append("\t")
        elif marker == "u":
            digits = field[index : index + 4]
            index += 4
            try:
                out.append(chr(int(digits, 16)))
            except ValueError:
                raise CheckError(f"the dump carries a broken escape: \\u{digits}")
        else:
            raise CheckError(f"the dump carries an unknown escape: \\{marker}")
    return "".join(out)


def our_events(binary: pathlib.Path, document: pathlib.Path) -> tuple[bool, list]:
    """Our parser's answer for one document: (accepted, events)."""
    result = subprocess.run(
        [str(binary), str(document)],
        capture_output=True,
        text=True,
        timeout=300,
    )
    if result.returncode != 0:
        raise CheckError(
            f"the example failed on {document.name} (exit {result.returncode}):\n"
            + (result.stderr.strip() or result.stdout.strip())
        )
    events: list[tuple] = []
    for number, line in enumerate(result.stdout.splitlines(), start=1):
        fields = line.split(" ")
        kind = fields[0]
        if kind == "ERROR":
            # The parser refused the document: that is an outcome, not a
            # failure of the tool.
            return False, []
        if kind in ("START", "EMPTY"):
            if len(fields) < 2:
                raise CheckError(
                    f"the dump's line {number} carries no name: {line!r}"
                )
            name = unescape(fields[1])
            attributes = []
            for field in fields[2:]:
                key, separator, value = field.partition("=")
                if not separator:
                    raise CheckError(
                        f"the dump's line {number} is not machine-readable: {line!r}"
                    )
                attributes.append((unescape(key), unescape(value)))
            ordered, declared = split_attributes(attributes)
            events.append(("start", name, ordered, declared))
            if kind == "EMPTY":
                events.append(("end", name))
        elif kind == "END":
            if len(fields) < 2:
                raise CheckError(
                    f"the dump's line {number} carries no name: {line!r}"
                )
            events.append(("end", unescape(fields[1])))
        elif kind == "TEXT":
            events.append(("text", unescape(fields[1]) if len(fields) > 1 else ""))
        else:
            raise CheckError(
                f"the dump's line {number} is not machine-readable: {line!r}"
            )
    return True, coalesce(events)


# --- The comparison ---------------------------------------------------------


def split_attributes(attributes: list[tuple[str, str]]) -> tuple[tuple, tuple]:
    """The attributes split into the content ones and the declarations.

    The namespace declarations are compared as a set: expat's namespace view
    does not keep their place among the other attributes, so their position
    cannot be compared — their names and values can.
    """
    ordered = []
    declarations = []
    for name, value in attributes:
        if name == "xmlns" or name.startswith("xmlns:"):
            declarations.append((name, value))
        else:
            ordered.append((name, value))
    return tuple(ordered), tuple(sorted(declarations))


def coalesce(events: list[tuple]) -> list[tuple]:
    """Consecutive text events are one run of character data."""
    out: list[tuple] = []
    for event in events:
        if event[0] == "text" and out and out[-1][0] == "text":
            out[-1] = ("text", out[-1][1] + event[1])
        else:
            out.append(event)
    return out


def show(event: tuple | None) -> str:
    """One event, written out for a person to read."""
    if event is None:
        return "<no event>"
    kind = event[0]
    if kind == "start":
        attributes = [f"{name}={value!r}" for name, value in event[2]]
        attributes += [f"{name}={value!r}" for name, value in event[3]]
        return f"START {event[1]}" + ("".join(f" {a}" for a in attributes))
    if kind == "end":
        return f"END {event[1]}"
    return f"TEXT {event[1]!r}"


def compare(ours: list[tuple], theirs: list[tuple]) -> list[str]:
    """The two streams, compared event by event."""
    mismatches = []
    for index in range(max(len(ours), len(theirs))):
        mine = ours[index] if index < len(ours) else None
        other = theirs[index] if index < len(theirs) else None
        if mine != other:
            mismatches.append(
                f"event {index}: ours {show(mine)}, expat {show(other)}"
            )
    return mismatches


class Verdict:
    """What the comparison found."""

    def __init__(self) -> None:
        self.compared = 0
        self.events = 0
        self.content: list[tuple[str, list[str]]] = []
        self.unapproved: list[tuple[str, str, str]] = []
        self.approved: list[tuple[str, str, str]] = []
        self.both_refused: list[str] = []

    def ok(self) -> bool:
        return not self.content and not self.unapproved

    def why(self) -> str:
        lines = []
        for document, mismatches in self.content:
            lines.append(f"{document}: {mismatches[0]}")
            for extra in mismatches[1:3]:
                lines.append(f"  {extra}")
        for document, direction, reason in self.unapproved:
            lines.append(
                f"{document}: {direction.replace('-', ' ')} — not approved: {reason}"
            )
        return "; ".join(lines)


def check_document(
    binary: pathlib.Path, document: pathlib.Path, allowlist: dict
) -> Verdict:
    """One document through both parsers."""
    verdict = Verdict()
    ours_accepted, ours = our_events(binary, document)
    theirs_accepted, theirs = reference_events(document)

    if ours_accepted and theirs_accepted:
        verdict.compared += 1
        verdict.events += len(theirs)
        mismatches = compare(ours, theirs)
        if mismatches:
            verdict.content.append((document.name, mismatches))
        return verdict

    if ours_accepted == theirs_accepted:
        # Both refused the document: the two parsers agree.
        verdict.both_refused.append(document.name)
        return verdict

    direction = "ours-accepts" if ours_accepted else "ours-rejects"
    reason = allowlist.get((document.name, direction))
    if reason is None:
        verdict.unapproved.append(
            (
                document.name,
                direction,
                "the divergence is not in ACCEPTANCE_ALLOWLIST, so the two "
                "parsers' contracts differ without anybody having said so",
            )
        )
    else:
        verdict.approved.append((document.name, direction, reason))
    return verdict


def run_check(binary: pathlib.Path, allowlist: dict) -> Verdict:
    """The whole corpus through both parsers."""
    if not CORPUS.is_dir():
        raise CheckError(
            f"the corpus is missing: {CORPUS}\n"
            "  The XML parser then has **no** independent check on this\n"
            "  machine, and this script refuses to report a pass it did not earn."
        )
    documents = []
    for pattern in CORPUS_PATTERNS:
        documents.extend(CORPUS.glob(pattern))
    documents = sorted(set(documents))
    if not documents:
        raise CheckError(
            f"the corpus is empty: {CORPUS}\n"
            "  The XML parser then has **no** independent check on this\n"
            "  machine, and this script refuses to report a pass it did not earn."
        )
    if len(documents) < MINIMUM_DOCUMENTS:
        raise CheckError(
            f"the corpus carries {len(documents)} documents, and the rule asks "
            f"for at least {MINIMUM_DOCUMENTS}\n"
            "  A corpus that has been quietly emptied still compares cleanly,\n"
            "  and this script refuses to report a pass it did not earn."
        )

    total = Verdict()
    for document in documents:
        part = check_document(binary, document, allowlist)
        total.compared += part.compared
        total.events += part.events
        total.content.extend(part.content)
        total.unapproved.extend(part.unapproved)
        total.approved.extend(part.approved)
        total.both_refused.extend(part.both_refused)
    return total


def report(verdict: Verdict) -> None:
    """What the comparison found, said plainly."""
    if verdict.approved:
        print("    ACCEPTANCE POLICY — divergences that are approved:")
        for document, direction, reason in verdict.approved:
            print(f"      - {document}: {direction.replace('-', ' ')} — {reason}")
    if verdict.both_refused:
        print(
            "    both parsers refuse "
            f"{len(verdict.both_refused)} malformed documents: "
            + ", ".join(verdict.both_refused)
        )


# --- Breaking the parser on purpose (the self-test's tool) -----------------


def decode_cdata_again(text: str) -> str:
    """The parser as it was before 2026-11-12: CDATA content decoded.

    This is the defect the check was written for, and the self-test has to
    be able to put it back — in the *binary*, not in a list inside this
    script — so that the whole path (the build, the parser, the
    comparison) is what refuses it.
    """
    literal = "copy_literal(raw, &mut text);"
    decoded = "decode_entities(raw, &mut text)?;"
    if text.count(literal) != 1:
        raise CheckError(
            "the parser does not copy CDATA literally in exactly one place "
            f"(found {text.count(literal)}) — the self-test cannot break it"
        )
    return text.replace(literal, decoded)


def report_the_prolog_as_text(text: str) -> str:
    """The parser as it was before 2026-11-12: the prolog handed out as text.

    The whitespace between the XML declaration and the root element is
    "misc", not content, and expat does not report it as text. The parser
    used to, and the oracle is what showed it.
    """
    guard = "if self.depth == 0 {"
    if text.count(guard) != 1:
        raise CheckError(
            "the parser does not drop the character data outside the root in "
            f"exactly one place (found {text.count(guard)}) — the self-test "
            "cannot break it"
        )
    return text.replace(guard, "if self.depth == usize::MAX {")


def probe_crate(work: pathlib.Path, xml_text: str) -> pathlib.Path:
    """A throw-away crate carrying a **copy** of our parser and our example.

    The self-test needs a parser that is wrong *in the binary*, so the copy
    is built into a crate of its own and read through the same example.
    """
    if not XML_SOURCE.exists():
        raise CheckError(f"the parser's source is missing: {XML_SOURCE}")
    if not EXAMPLE_SOURCE.exists():
        raise CheckError(f"the example is missing: {EXAMPLE_SOURCE}")

    (work / "src" / "epub").mkdir(parents=True, exist_ok=True)
    (work / "examples").mkdir(parents=True, exist_ok=True)
    (work / "src" / "lib.rs").write_text(
        "#![no_std]\nextern crate alloc;\n\npub mod epub;\n", encoding="utf-8"
    )
    (work / "src" / "epub" / "mod.rs").write_text("pub mod xml;\n", encoding="utf-8")
    (work / "src" / "epub" / "xml.rs").write_text(xml_text, encoding="utf-8")

    example = EXAMPLE_SOURCE.read_text(encoding="utf-8")
    rewritten = example.replace("texet_document_formats::", "xml_probe::")
    if rewritten == example:
        raise CheckError(
            "the example does not name the crate it belongs to, so the self-test\n"
            "  cannot build its copy — and a check that cannot be broken cannot\n"
            "  be shown to have teeth."
        )
    (work / "examples" / f"{EXAMPLE_NAME}.rs").write_text(rewritten, encoding="utf-8")

    (work / "Cargo.toml").write_text(
        "[package]\n"
        'name = "xml_probe"\n'
        'version = "0.0.0"\n'
        'edition = "2024"\n'
        "\n"
        "[workspace]\n",
        encoding="utf-8",
    )
    return work / "Cargo.toml"


# --- The self-test ----------------------------------------------------------


def self_test() -> int:
    """Proves the rule can fail — a check that cannot fail is not a check."""
    failures: list[str] = []

    # 1. The honest comparison passes.
    binary = build_example()
    verdict = run_check(binary, ACCEPTANCE_ALLOWLIST)
    if not verdict.ok():
        failures.append(f"the honest comparison failed: {verdict.why()}")
    else:
        print(
            f"    PASS: our parser and Python's own expat agree on "
            f"{verdict.compared} documents ({verdict.events} events)"
        )

    # 2. A parser that decodes CDATA — the defect this check was written for
    #    — must be refused. The change is made in a copy of our own parser
    #    and read through the same example, so the whole path refuses it.
    with tempfile.TemporaryDirectory(prefix="xml-reference-") as raw:
        work = pathlib.Path(raw)
        broken = probe_crate(
            work / "cdata-decoded",
            decode_cdata_again(XML_SOURCE.read_text(encoding="utf-8")),
        )
        broken_binary = build_example(broken)
        broken_verdict = run_check(broken_binary, ACCEPTANCE_ALLOWLIST)
        if broken_verdict.ok():
            failures.append("a parser that decodes CDATA was accepted")
        else:
            print(
                "    PASS: a parser that decodes CDATA is refused "
                f"({broken_verdict.why()})"
            )

        # 3. And a parser that hands out the prolog's whitespace as text —
        #    the second defect the oracle found — must be refused too.
        prolog = probe_crate(
            work / "prolog-as-text",
            report_the_prolog_as_text(XML_SOURCE.read_text(encoding="utf-8")),
        )
        prolog_binary = build_example(prolog)
        prolog_verdict = run_check(prolog_binary, ACCEPTANCE_ALLOWLIST)
        if prolog_verdict.ok():
            failures.append("a parser that reports the prolog as text was accepted")
        else:
            print(
                "    PASS: a parser that reports the prolog as text is refused "
                f"({prolog_verdict.why()})"
            )

    # 4. The same corpus with an **empty** allowlist: the divergences of
    #    acceptance policy are then unapproved, and the check has to say so.
    unapproved = run_check(binary, {})
    if unapproved.ok():
        failures.append("the acceptance divergences were accepted without approval")
    else:
        print(
            "    PASS: the acceptance divergences are refused when they are not "
            f"approved ({len(unapproved.unapproved)} of them)"
        )

    if failures:
        for failure in failures:
            print(f"    FAIL: {failure}", file=sys.stderr)
        print("==> XML reference: FAILED", file=sys.stderr)
        return 1
    print("==> XML reference: OK")
    return 0


# --- The entry point --------------------------------------------------------


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        try:
            return self_test()
        except CheckError as error:
            print(f"    FAIL: {error}", file=sys.stderr)
            print("==> XML reference: FAILED", file=sys.stderr)
            return 1

    try:
        binary = build_example()
        verdict = run_check(binary, ACCEPTANCE_ALLOWLIST)
    except CheckError as error:
        print(f"    FAIL: {error}", file=sys.stderr)
        print("==> XML reference: FAILED", file=sys.stderr)
        return 1

    if not verdict.ok():
        print(f"    FAIL: {verdict.why()}", file=sys.stderr)
        print("==> XML reference: FAILED", file=sys.stderr)
        return 1

    report(verdict)
    print(
        f"    PASS: our XML parser and Python's own expat agree on "
        f"{verdict.compared} documents ({verdict.events} events); "
        f"{len(verdict.both_refused)} malformed documents are refused by both"
    )
    print("==> XML reference: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
