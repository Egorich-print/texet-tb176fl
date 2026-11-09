#!/usr/bin/env python3
"""Reference implementation of the teXet TB-176FL factory-kernel "zip" codec.

Reverse-engineered from kernel_0.Image (ARM, kallsyms-recovered):
  zip_init   @ 0xC05A19F8  -- builds a 511-entry (2n-1, n=256) Huffman tree
                              over u32 weights into the static table at 0xC095D458.
  zip_decode @ 0xC05A1B8C  -- walks that tree over an MSB-first bitstream,
                              emitting one byte (the leaf index) per code.

Entry layout (16 bytes each), evidence in ZIP-ALGORITHM-DRAFT.md:
  +0x00 u32 weight   : leaf = weight (frequency) of symbol i
                       internal node = weight(child0) + weight(child1)
  +0x04 u32 parent   : index of parent entry, -1 while unattached
  +0x08 u32 child0   : internal = index of 1st (smaller/equal-weight) child
                       leaf = -1  (zip_decode's leaf test: this word == -1)
  +0x0C u32 child1   : internal = index of 2nd child; leaf = -1

Bit conventions (zip_decode):
  - bits consumed MSB-first within each input byte
  - bit 0 -> child0, bit 1 -> child1
  - after each emitted byte the walk restarts at root 0x1FE (=510, i.e. 2*256-2)
"""

INT_MAX = 0x7FFFFFFF          # zip_init initialises both minima via mvn r?, #0x80000000
N_SYMBOLS = 256               # kernel always builds with n = 0x100
ROOT = 0x1FE                  # hardcoded root (entry 510) in zip_decode (movw ip, #0x1fe)
TABLE_VA = 0xC095D458         # static tree table shared by zip_init / zip_decode


def _s32(x):
    """Interpret u32 as the signed int the ARM cmp/bge instructions see."""
    x &= 0xFFFFFFFF
    return x - 0x100000000 if x & 0x80000000 else x


def zip_init(weights):
    """Faithful port of zip_init @ 0xC05A19F8.

    weights: sequence of n u32 values (n = 256 in the kernel); weights[i] is
    the weight of symbol (leaf) i.  Returns a list of 2n-1 entries, each
    [weight, parent, child0, child1] (u32 weight; -1 == 0xFFFFFFFF links).
    """
    n = len(weights)
    total = 2 * n - 1
    # loop 1 @0xC05A1A1C..0xC05A1A38: entry[i] = {0, -1, -1, -1} for all 2n-1
    table = [[0, -1, -1, -1] for _ in range(total)]
    # loop 2 @0xC05A1A48..0xC05A1A5C: leaf weights copied from the input words
    for i in range(n):
        table[i][0] = weights[i] & 0xFFFFFFFF

    # outer loop @0xC05A1B48: k = 0 .. n-2, builds internal node n+k
    for k in range(n - 1):
        limit = n + k                      # sp[8] = r8_outer + n (scan bound, 0xC05A1B5C/0xC05A1B04)
        w1, i1 = INT_MAX, 0                # (r1, r3) minimum; init @0xC05A1B54..0xC05A1B6C
        w2, i2 = INT_MAX, 0                # (r6, ip) second minimum
        for i in range(limit):             # inner scan @0xC05A1A80..0xC05A1B08
            w = _s32(table[i][0])
            free = table[i][1] == -1       # cmn r8, #1 on entry.parent
            if w < w1 and free:            # 0xC05A1A8C bge / 0xC05A1A94..98 parent test
                w2, i2 = w1, i1            # 0xC05A1AE0/E4: old min shifts to second
                w1, i1 = w, i              # 0xC05A1AF0/F4: new min
            elif w < w2 and free:          # 0xC05A1AA4 bge / 0xC05A1AB0..B8 parent test
                w2, i2 = w, i              # via the r0/r1/r3/r6/ip shuffle 0xC05A1ABC..0xC05A1AF4

        node = n + k
        # node build @0xC05A1B0C..0xC05A1B44
        table[node][0] = (w1 + w2) & 0xFFFFFFFF     # str r1, [r4]  (u32 wrap like ARM)
        table[node][2] = i1                          # str r3, [r4, #8]  (min child)
        table[node][3] = i2                          # str ip, [r4, #0xc] (2nd child)
        table[i1][1] = node                          # str r1, [r2, #4]
        table[i2][1] = node                          # str r1, [r3, #4]
    # root = last internal node = 2n-2 (== 510 for n == 256; zip_decode hardcodes it)
    return table


def is_leaf(entry):
    """Leaf test used by zip_decode: child0 (word at +8) == -1."""
    return entry[2] == -1


def zip_decode(stream, out_len, table, root=ROOT):
    """Faithful port of zip_decode @ 0xC05A1B8C.

    stream: compressed bytes (bits consumed MSB-first)
    out_len: number of output bytes (r2; counted down per emitted byte)
    Returns the decompressed bytes.  Raises ValueError if the stream is
    exhausted first (the kernel would keep reading past the buffer instead).

    The count is tested at the LOOP HEAD, where the kernel tests it
    (`cmp r2, #0` @0xC05A1BF0), i.e. BEFORE the next symbol is decoded — not
    after a byte has been appended.  The difference matters for a record that
    declares zero phases: the driver asks for `(0 + 3) / 4 = 0` bytes there,
    and the kernel emits nothing and stops.  Testing only after the append
    made such a record an error instead of the empty table it is.
    """
    out = bytearray()
    if out_len == 0:                  # cmp r2, #0 at the loop head
        return bytes(out)
    node = root                       # movw ip, #0x1fe
    bitpos = 0                        # r5 = bit counter within current byte
    for byte in stream:               # r4 = ldrb [r1]; ldrbeq r4, [r1, #1]!
        while bitpos < 8:
            if len(out) == out_len:               # cmp r2, #0 at loop head
                return bytes(out)
            bit = (byte >> (7 - bitpos)) & 0xFF & 1   # tst r4, #0x80; lsl r4, r4, #1
            bitpos += 1
            # loop head @0xC05A1BF0: ip <<= 1; r7 = ip+1 -> word2/word3 pair
            node = table[node][3] if bit else table[node][2]
            if is_leaf(table[node]):  # ldr r7, [r7, #8]; cmn r7, #1
                out.append(node & 0xFF)               # strb ip, [r0], #1
                node = root                           # movweq ip, #0x1fe
                if len(out) == out_len:               # cmp r2, #0 at loop head
                    return bytes(out)
        bitpos = 0
    raise ValueError(
        "bitstream exhausted after %d of %d output bytes" % (len(out), out_len))


def _code_lengths_and_codes(table, n=N_SYMBOLS):
    """Derive root->leaf bit paths by walking parent links (encoder side)."""
    codes = [None] * n
    for sym in range(n):
        if not is_leaf(table[sym]):
            raise ValueError("symbol %d is not a leaf" % sym)
        bits = []
        node = sym
        while table[node][1] != -1:
            parent = table[node][1]
            bits.append(1 if table[parent][3] == node else 0)
            node = parent
        bits.reverse()   # collected leaf->root; stream is consumed root->leaf
        codes[sym] = bits
    return codes


def zip_encode(data, weights, table=None):
    """Reference encoder: produce a bitstream that zip_decode turns into data.

    Builds the same Huffman tree the kernel builds (zip_init) from the same
    weight array, then emits each byte's root->leaf code MSB-first, padding
    the final byte with zero bits (the kernel decoder stops after out_len
    bytes and never inspects trailing pad bits).
    """
    if table is None:
        table = zip_init(weights)
    n = len(weights)
    if n != N_SYMBOLS:
        raise ValueError("kernel codec always uses n=256 (root hardcoded 0x1fe)")
    codes = _code_lengths_and_codes(table, n)

    acc = 0
    nbits = 0
    out = bytearray()
    for b in data:
        for bit in codes[b]:
            acc = (acc << 1) | bit
            nbits += 1
            if nbits == 8:
                out.append(acc)
                acc = 0
                nbits = 0
    if nbits:                       # pad with zeros, MSB-aligned like the rest
        out.append(acc << (8 - nbits))
    return bytes(out)


# ---------------------------------------------------------------------------
# Kernel-facing record wrappers.
#
# Waveform records (epd_lut_data_get): record[0] (u8) = count, the bitstream
# starts at record+4, and the decompressed length is count * unit where the
# unit depends on the table:
#   0xC05A0990  len = (count+3)//4   (ceiling; then rst_format_change x64)
#   0xC05A0B6C  len = count*8        (then gray2_data_change x8)
#   0xC05A0C44  len = count*64       (direct into the 64x buffer)
#   0xC05A0CE4  len = count*8        (then inline 2-bit repack x8)
#   0xC05A0E00  len = count*64       (direct into the 64x buffer)
# ---------------------------------------------------------------------------

def make_record(payload, count, xor_seeds=(0, 0)):
    """count = the u8 the kernel record carries; payload = compressed bits."""
    if not 0 <= count <= 0xFF:
        raise ValueError("count must fit u8")
    return bytes([count, 0, 0, 0]) + payload


def parse_record(record):
    return record[0], record[4:]


def encode_bytes(data):
    """Convenience: frequency-weighted encode of a byte string (what the
    vendor tool must have done offline: weights = byte frequencies, embedded
    de-XORed at blob+0x6D0; see epd_lut_analying @0xC05A0E30)."""
    weights = [0] * N_SYMBOLS
    for b in data:
        weights[b] += 1
    weights = [min(w, 0xFFFFFFFF) for w in weights]
    return zip_encode(data, weights), weights


def decode_bytes(stream, out_len, weights):
    return zip_decode(stream, out_len, zip_init(weights))


# ---------------------------------------------------------------------------
# Self tests
# ---------------------------------------------------------------------------

def _corpora():
    import random
    rnd = random.Random(0x1FE)
    zero4k = bytes(4096)
    rand1k = bytes(rnd.randrange(256) for _ in range(1024))
    inc = b"".join(struct_inc(i) for i in range(256))          # incrementing u32 pattern
    text = (b"the quick brown fox jumps over the lazy dog " * 24)
    return [("all-zeros-4k", zero4k), ("random-1k", rand1k),
            ("incrementing-u32", inc), ("text-words", text)]


def struct_inc(i):
    return bytes((i >> s) & 0xFF for s in (0, 8, 16, 24))


def _adversarial_weights():
    w = []
    w.append(("all-equal", [7] * 256))                          # perfectly balanced tree
    w.append(("single-symbol", [0] * 256))
    w[-1][1][0x41] = 50000
    w.append(("two-symbol", [0] * 256))
    w[-1][1][0x00] = 1000
    w[-1][1][0xFF] = 3
    w.append(("power-ties", [2 ** i % 0x7FFFFFFF for i in range(256)]))
    w.append(("all-zero-weights", [0] * 256))
    w.append(("ties-everywhere", [(i * 7919) % 4 + 1 for i in range(256)]))
    w.append(("big-and-small", [0x7FFFFFFF] + [1] * 255))
    return w


def self_test(verbose=True):
    import random
    failures = 0

    # 1. round-trip on the four required corpora (frequency weights)
    for name, data in _corpora():
        comp, weights = encode_bytes(data)
        dec = decode_bytes(comp, len(data), weights)
        ok = dec == data
        failures += 0 if ok else 1
        if verbose:
            print("%-18s %5d -> %5d bytes  (%.2fx)  round-trip %s"
                  % (name, len(data), len(comp), len(data) / max(len(comp), 1),
                     "OK" if ok else "FAIL"))

    # 2. adversarial weight sets (ties, degenerate cases), round-trip via
    #    explicit weights and a fixed payload that exercises every symbol
    rnd = random.Random(1)
    payload = bytes(rnd.randrange(256) for _ in range(3000))
    for name, weights in _adversarial_weights():
        table = zip_init(weights)
        comp = zip_encode(payload, weights, table)
        dec = zip_decode(comp, len(payload), table)
        ok = dec == payload
        failures += 0 if ok else 1
        if verbose:
            print("%-18s adversarial round-trip %s" % (name, "OK" if ok else "FAIL"))

    # 3. structural sanity: Kraft inequality <= 1 and every weight honoured
    for name, weights in _adversarial_weights():
        table = zip_init(weights)
        codes = _code_lengths_and_codes(table)
        kraft = sum(2.0 ** -len(codes[s]) for s in range(256))
        if kraft > 1.0 + 1e-9:
            failures += 1
            if verbose:
                print("kraft %s = %.6f FAIL" % (name, kraft))
        elif verbose:
            print("kraft %-18s = %.6f OK (prefix-free)" % (name, kraft))

    # 4. record wrapper mirrors kernel call convention
    data = b"AB" * 64                                    # 128 bytes -> count*64 form
    comp, weights = encode_bytes(data)
    record = make_record(comp, count=len(data) // 64)    # site-3 style: count*64
    count, stream = parse_record(record)
    dec = zip_decode(stream, count * 64, zip_init(weights))
    ok = dec == data
    failures += 0 if ok else 1
    if verbose:
        print("record-wrapper      round-trip %s" % ("OK" if ok else "FAIL"))

    # 5. expander corpus: 2-symbol data with skewed frequencies compresses hard
    data = b"\x00" * 6000 + b"\xff" * 100
    comp, weights = encode_bytes(data)
    dec = decode_bytes(comp, len(data), weights)
    ok = dec == data
    failures += 0 if ok else 1
    if verbose:
        print("%-18s %5d -> %5d bytes  (%.1fx)  round-trip %s"
              % ("skewed-run", len(data), len(comp), len(data) / max(len(comp), 1),
                 "OK" if ok else "FAIL"))

    print("SELF-TEST: %s" % ("ALL PASSED" if failures == 0 else "%d FAILURES" % failures))
    return failures


if __name__ == "__main__":
    raise SystemExit(1 if self_test() else 0)
