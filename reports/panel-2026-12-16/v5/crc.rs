fn main() {
    for f in std::env::args().skip(1) {
        let mut c = 0u32;
        for b in std::fs::read(&f).unwrap() {
            c ^= (b as u32) << 24;
            for _ in 0..8 {
                c = if c >> 31 != 0 {
                    (c << 1) ^ 0x04c10db7
                } else {
                    c << 1
                }
            }
        }
        println!("{f} {c:08x}");
    }
}
