// Minimal goose parser/checksum kernel for bare-metal evaluation.
import std;

fn parse_ints(buf: u8[:], out: i64[>..]&) -> i64, bool {
    var i: i64 = 0;
    var n: i64 = 0;
    while i < buf.len {
        while i < buf.len && buf[i] == (',' as u8) { i += 1; }
        if i >= buf.len { break; }
        var v: i64 = 0;
        var had: bool = false;
        while i < buf.len && buf[i] >= ('0' as u8) && buf[i] <= ('9' as u8) {
            v = v * 10 + (buf[i] - ('0' as u8)) as i64;
            had = true;
            i += 1;
        }
        if !had { return n, false; }
        out.push(v);
        n += 1;
    }
    return n, true;
}

fn checksum(buf: u8[:]) -> u64 {
    var c: u64 = 0xcbf29ce484222325;
    var i: i64 = 0;
    while i < buf.len {
        c ^= buf[i] as u64;
        c = c * 0x100000001b3;
        i += 1;
    }
    return c;
}

fn main() {
    var b: u8[..32] = [];
    let s = "1,2,3,4,5";
    for c in s { b.push(c); }
    var out: i64[>..] = [];
    let n, ok = parse_ints(b[..], out);
    print("parsed ", n, " ok=", ok);
    print("checksum=", checksum(b[..]));
}
