//! The Windows-1251 (CP1251) table — all 256 bytes.
//!
//! Why a table and not a match
//! ----------------------------
//!
//! Russian books arrive in Windows-1251, and the decoder used to cover only
//! the **letters**: 65 of the 127 non-ASCII bytes. Every byte of the
//! punctuation block — « » „ “ ” – — … № and forty more — became `U+FFFD`,
//! so a Russian reader saw replacement boxes where the punctuation should
//! be. The letters were never the hard part; the punctuation is what a book
//! is made of.
//!
//! Where the table comes from
//! -------------------------
//!
//! The mapping is **Microsoft's** CP1251.TXT — the table Windows and
//! Python's own `cp1251` codec ship — with one documented exception:
//! byte `0x98`, which Microsoft leaves **undefined** and which is
//! therefore the replacement character here. The WHATWG index (and .NET)
//! map that single byte to `U+0098` instead, by the rule that an
//! undefined code point in `0x80..=0x9F` stands for the control character
//! of the same value; it is the only byte where the authorities differ,
//! and the oracle in `scripts/check-cp1251-reference.py` refuses `U+0098`
//! there for exactly that reason.
//!
//! The table **is** the implementation
//! ----------------------------------
//!
//! `cp1251_char` indexes this array, so the decoder carries no second copy
//! of the mapping that could drift away from it. And the array is checked
//! against **Python's own codec** — an implementation nobody in this
//! repository wrote — because a test that compares our table with our own
//! table cannot see a wrong constant: the JPEG decoder's cosine table
//! carried two of them and every unit test passed (E-342, E-347).
//!
//! Every line names its byte, so a script can find any entry without
//! parsing Rust.

/// Every byte of Windows-1251 and the character it stands for.
///
/// The array is **the** mapping: [`cp1251_char`] indexes it, and the
/// decoder uses nothing else. It is laid out one entry per line, each line
/// naming its byte, so that a machine can read it without parsing Rust.
#[rustfmt::skip]
pub const CP1251: [char; 256] = [
    '\u{0000}', // 0x00
    '\u{0001}', // 0x01
    '\u{0002}', // 0x02
    '\u{0003}', // 0x03
    '\u{0004}', // 0x04
    '\u{0005}', // 0x05
    '\u{0006}', // 0x06
    '\u{0007}', // 0x07
    '\u{0008}', // 0x08
    '\u{0009}', // 0x09
    '\u{000A}', // 0x0A
    '\u{000B}', // 0x0B
    '\u{000C}', // 0x0C
    '\u{000D}', // 0x0D
    '\u{000E}', // 0x0E
    '\u{000F}', // 0x0F
    '\u{0010}', // 0x10
    '\u{0011}', // 0x11
    '\u{0012}', // 0x12
    '\u{0013}', // 0x13
    '\u{0014}', // 0x14
    '\u{0015}', // 0x15
    '\u{0016}', // 0x16
    '\u{0017}', // 0x17
    '\u{0018}', // 0x18
    '\u{0019}', // 0x19
    '\u{001A}', // 0x1A
    '\u{001B}', // 0x1B
    '\u{001C}', // 0x1C
    '\u{001D}', // 0x1D
    '\u{001E}', // 0x1E
    '\u{001F}', // 0x1F
    '\u{0020}', // 0x20
    '\u{0021}', // 0x21
    '\u{0022}', // 0x22
    '\u{0023}', // 0x23
    '\u{0024}', // 0x24
    '\u{0025}', // 0x25
    '\u{0026}', // 0x26
    '\u{0027}', // 0x27
    '\u{0028}', // 0x28
    '\u{0029}', // 0x29
    '\u{002A}', // 0x2A
    '\u{002B}', // 0x2B
    '\u{002C}', // 0x2C
    '\u{002D}', // 0x2D
    '\u{002E}', // 0x2E
    '\u{002F}', // 0x2F
    '\u{0030}', // 0x30
    '\u{0031}', // 0x31
    '\u{0032}', // 0x32
    '\u{0033}', // 0x33
    '\u{0034}', // 0x34
    '\u{0035}', // 0x35
    '\u{0036}', // 0x36
    '\u{0037}', // 0x37
    '\u{0038}', // 0x38
    '\u{0039}', // 0x39
    '\u{003A}', // 0x3A
    '\u{003B}', // 0x3B
    '\u{003C}', // 0x3C
    '\u{003D}', // 0x3D
    '\u{003E}', // 0x3E
    '\u{003F}', // 0x3F
    '\u{0040}', // 0x40
    '\u{0041}', // 0x41
    '\u{0042}', // 0x42
    '\u{0043}', // 0x43
    '\u{0044}', // 0x44
    '\u{0045}', // 0x45
    '\u{0046}', // 0x46
    '\u{0047}', // 0x47
    '\u{0048}', // 0x48
    '\u{0049}', // 0x49
    '\u{004A}', // 0x4A
    '\u{004B}', // 0x4B
    '\u{004C}', // 0x4C
    '\u{004D}', // 0x4D
    '\u{004E}', // 0x4E
    '\u{004F}', // 0x4F
    '\u{0050}', // 0x50
    '\u{0051}', // 0x51
    '\u{0052}', // 0x52
    '\u{0053}', // 0x53
    '\u{0054}', // 0x54
    '\u{0055}', // 0x55
    '\u{0056}', // 0x56
    '\u{0057}', // 0x57
    '\u{0058}', // 0x58
    '\u{0059}', // 0x59
    '\u{005A}', // 0x5A
    '\u{005B}', // 0x5B
    '\u{005C}', // 0x5C
    '\u{005D}', // 0x5D
    '\u{005E}', // 0x5E
    '\u{005F}', // 0x5F
    '\u{0060}', // 0x60
    '\u{0061}', // 0x61
    '\u{0062}', // 0x62
    '\u{0063}', // 0x63
    '\u{0064}', // 0x64
    '\u{0065}', // 0x65
    '\u{0066}', // 0x66
    '\u{0067}', // 0x67
    '\u{0068}', // 0x68
    '\u{0069}', // 0x69
    '\u{006A}', // 0x6A
    '\u{006B}', // 0x6B
    '\u{006C}', // 0x6C
    '\u{006D}', // 0x6D
    '\u{006E}', // 0x6E
    '\u{006F}', // 0x6F
    '\u{0070}', // 0x70
    '\u{0071}', // 0x71
    '\u{0072}', // 0x72
    '\u{0073}', // 0x73
    '\u{0074}', // 0x74
    '\u{0075}', // 0x75
    '\u{0076}', // 0x76
    '\u{0077}', // 0x77
    '\u{0078}', // 0x78
    '\u{0079}', // 0x79
    '\u{007A}', // 0x7A
    '\u{007B}', // 0x7B
    '\u{007C}', // 0x7C
    '\u{007D}', // 0x7D
    '\u{007E}', // 0x7E
    '\u{007F}', // 0x7F
    '\u{0402}', // 0x80 CYRILLIC CAPITAL LETTER DJE
    '\u{0403}', // 0x81 CYRILLIC CAPITAL LETTER GJE
    '\u{201A}', // 0x82 SINGLE LOW-9 QUOTATION MARK
    '\u{0453}', // 0x83 CYRILLIC SMALL LETTER GJE
    '\u{201E}', // 0x84 DOUBLE LOW-9 QUOTATION MARK
    '\u{2026}', // 0x85 HORIZONTAL ELLIPSIS
    '\u{2020}', // 0x86 DAGGER
    '\u{2021}', // 0x87 DOUBLE DAGGER
    '\u{20AC}', // 0x88 EURO SIGN
    '\u{2030}', // 0x89 PER MILLE SIGN
    '\u{0409}', // 0x8A CYRILLIC CAPITAL LETTER LJE
    '\u{2039}', // 0x8B SINGLE LEFT-POINTING ANGLE QUOTATION MARK
    '\u{040A}', // 0x8C CYRILLIC CAPITAL LETTER NJE
    '\u{040C}', // 0x8D CYRILLIC CAPITAL LETTER KJE
    '\u{040B}', // 0x8E CYRILLIC CAPITAL LETTER TSHE
    '\u{040F}', // 0x8F CYRILLIC CAPITAL LETTER DZHE
    '\u{0452}', // 0x90 CYRILLIC SMALL LETTER DJE
    '\u{2018}', // 0x91 LEFT SINGLE QUOTATION MARK
    '\u{2019}', // 0x92 RIGHT SINGLE QUOTATION MARK
    '\u{201C}', // 0x93 LEFT DOUBLE QUOTATION MARK
    '\u{201D}', // 0x94 RIGHT DOUBLE QUOTATION MARK
    '\u{2022}', // 0x95 BULLET
    '\u{2013}', // 0x96 EN DASH
    '\u{2014}', // 0x97 EM DASH
    '\u{FFFD}', // 0x98 UNDEFINED IN MICROSOFT'S TABLE
    '\u{2122}', // 0x99 TRADE MARK SIGN
    '\u{0459}', // 0x9A CYRILLIC SMALL LETTER LJE
    '\u{203A}', // 0x9B SINGLE RIGHT-POINTING ANGLE QUOTATION MARK
    '\u{045A}', // 0x9C CYRILLIC SMALL LETTER NJE
    '\u{045C}', // 0x9D CYRILLIC SMALL LETTER KJE
    '\u{045B}', // 0x9E CYRILLIC SMALL LETTER TSHE
    '\u{045F}', // 0x9F CYRILLIC SMALL LETTER DZHE
    '\u{00A0}', // 0xA0 NO-BREAK SPACE
    '\u{040E}', // 0xA1 CYRILLIC CAPITAL LETTER SHORT U
    '\u{045E}', // 0xA2 CYRILLIC SMALL LETTER SHORT U
    '\u{0408}', // 0xA3 CYRILLIC CAPITAL LETTER JE
    '\u{00A4}', // 0xA4 CURRENCY SIGN
    '\u{0490}', // 0xA5 CYRILLIC CAPITAL LETTER GHE WITH UPTURN
    '\u{00A6}', // 0xA6 BROKEN BAR
    '\u{00A7}', // 0xA7 SECTION SIGN
    '\u{0401}', // 0xA8 CYRILLIC CAPITAL LETTER IO
    '\u{00A9}', // 0xA9 COPYRIGHT SIGN
    '\u{0404}', // 0xAA CYRILLIC CAPITAL LETTER UKRAINIAN IE
    '\u{00AB}', // 0xAB LEFT-POINTING DOUBLE ANGLE QUOTATION MARK
    '\u{00AC}', // 0xAC NOT SIGN
    '\u{00AD}', // 0xAD SOFT HYPHEN
    '\u{00AE}', // 0xAE REGISTERED SIGN
    '\u{0407}', // 0xAF CYRILLIC CAPITAL LETTER YI
    '\u{00B0}', // 0xB0 DEGREE SIGN
    '\u{00B1}', // 0xB1 PLUS-MINUS SIGN
    '\u{0406}', // 0xB2 CYRILLIC CAPITAL LETTER BYELORUSSIAN-UKRAINIAN I
    '\u{0456}', // 0xB3 CYRILLIC SMALL LETTER BYELORUSSIAN-UKRAINIAN I
    '\u{0491}', // 0xB4 CYRILLIC SMALL LETTER GHE WITH UPTURN
    '\u{00B5}', // 0xB5 MICRO SIGN
    '\u{00B6}', // 0xB6 PILCROW SIGN
    '\u{00B7}', // 0xB7 MIDDLE DOT
    '\u{0451}', // 0xB8 CYRILLIC SMALL LETTER IO
    '\u{2116}', // 0xB9 NUMERO SIGN
    '\u{0454}', // 0xBA CYRILLIC SMALL LETTER UKRAINIAN IE
    '\u{00BB}', // 0xBB RIGHT-POINTING DOUBLE ANGLE QUOTATION MARK
    '\u{0458}', // 0xBC CYRILLIC SMALL LETTER JE
    '\u{0405}', // 0xBD CYRILLIC CAPITAL LETTER DZE
    '\u{0455}', // 0xBE CYRILLIC SMALL LETTER DZE
    '\u{0457}', // 0xBF CYRILLIC SMALL LETTER YI
    '\u{0410}', // 0xC0 CYRILLIC CAPITAL LETTER A
    '\u{0411}', // 0xC1 CYRILLIC CAPITAL LETTER BE
    '\u{0412}', // 0xC2 CYRILLIC CAPITAL LETTER VE
    '\u{0413}', // 0xC3 CYRILLIC CAPITAL LETTER GHE
    '\u{0414}', // 0xC4 CYRILLIC CAPITAL LETTER DE
    '\u{0415}', // 0xC5 CYRILLIC CAPITAL LETTER IE
    '\u{0416}', // 0xC6 CYRILLIC CAPITAL LETTER ZHE
    '\u{0417}', // 0xC7 CYRILLIC CAPITAL LETTER ZE
    '\u{0418}', // 0xC8 CYRILLIC CAPITAL LETTER I
    '\u{0419}', // 0xC9 CYRILLIC CAPITAL LETTER SHORT I
    '\u{041A}', // 0xCA CYRILLIC CAPITAL LETTER KA
    '\u{041B}', // 0xCB CYRILLIC CAPITAL LETTER EL
    '\u{041C}', // 0xCC CYRILLIC CAPITAL LETTER EM
    '\u{041D}', // 0xCD CYRILLIC CAPITAL LETTER EN
    '\u{041E}', // 0xCE CYRILLIC CAPITAL LETTER O
    '\u{041F}', // 0xCF CYRILLIC CAPITAL LETTER PE
    '\u{0420}', // 0xD0 CYRILLIC CAPITAL LETTER ER
    '\u{0421}', // 0xD1 CYRILLIC CAPITAL LETTER ES
    '\u{0422}', // 0xD2 CYRILLIC CAPITAL LETTER TE
    '\u{0423}', // 0xD3 CYRILLIC CAPITAL LETTER U
    '\u{0424}', // 0xD4 CYRILLIC CAPITAL LETTER EF
    '\u{0425}', // 0xD5 CYRILLIC CAPITAL LETTER HA
    '\u{0426}', // 0xD6 CYRILLIC CAPITAL LETTER TSE
    '\u{0427}', // 0xD7 CYRILLIC CAPITAL LETTER CHE
    '\u{0428}', // 0xD8 CYRILLIC CAPITAL LETTER SHA
    '\u{0429}', // 0xD9 CYRILLIC CAPITAL LETTER SHCHA
    '\u{042A}', // 0xDA CYRILLIC CAPITAL LETTER HARD SIGN
    '\u{042B}', // 0xDB CYRILLIC CAPITAL LETTER YERU
    '\u{042C}', // 0xDC CYRILLIC CAPITAL LETTER SOFT SIGN
    '\u{042D}', // 0xDD CYRILLIC CAPITAL LETTER E
    '\u{042E}', // 0xDE CYRILLIC CAPITAL LETTER YU
    '\u{042F}', // 0xDF CYRILLIC CAPITAL LETTER YA
    '\u{0430}', // 0xE0 CYRILLIC SMALL LETTER A
    '\u{0431}', // 0xE1 CYRILLIC SMALL LETTER BE
    '\u{0432}', // 0xE2 CYRILLIC SMALL LETTER VE
    '\u{0433}', // 0xE3 CYRILLIC SMALL LETTER GHE
    '\u{0434}', // 0xE4 CYRILLIC SMALL LETTER DE
    '\u{0435}', // 0xE5 CYRILLIC SMALL LETTER IE
    '\u{0436}', // 0xE6 CYRILLIC SMALL LETTER ZHE
    '\u{0437}', // 0xE7 CYRILLIC SMALL LETTER ZE
    '\u{0438}', // 0xE8 CYRILLIC SMALL LETTER I
    '\u{0439}', // 0xE9 CYRILLIC SMALL LETTER SHORT I
    '\u{043A}', // 0xEA CYRILLIC SMALL LETTER KA
    '\u{043B}', // 0xEB CYRILLIC SMALL LETTER EL
    '\u{043C}', // 0xEC CYRILLIC SMALL LETTER EM
    '\u{043D}', // 0xED CYRILLIC SMALL LETTER EN
    '\u{043E}', // 0xEE CYRILLIC SMALL LETTER O
    '\u{043F}', // 0xEF CYRILLIC SMALL LETTER PE
    '\u{0440}', // 0xF0 CYRILLIC SMALL LETTER ER
    '\u{0441}', // 0xF1 CYRILLIC SMALL LETTER ES
    '\u{0442}', // 0xF2 CYRILLIC SMALL LETTER TE
    '\u{0443}', // 0xF3 CYRILLIC SMALL LETTER U
    '\u{0444}', // 0xF4 CYRILLIC SMALL LETTER EF
    '\u{0445}', // 0xF5 CYRILLIC SMALL LETTER HA
    '\u{0446}', // 0xF6 CYRILLIC SMALL LETTER TSE
    '\u{0447}', // 0xF7 CYRILLIC SMALL LETTER CHE
    '\u{0448}', // 0xF8 CYRILLIC SMALL LETTER SHA
    '\u{0449}', // 0xF9 CYRILLIC SMALL LETTER SHCHA
    '\u{044A}', // 0xFA CYRILLIC SMALL LETTER HARD SIGN
    '\u{044B}', // 0xFB CYRILLIC SMALL LETTER YERU
    '\u{044C}', // 0xFC CYRILLIC SMALL LETTER SOFT SIGN
    '\u{044D}', // 0xFD CYRILLIC SMALL LETTER E
    '\u{044E}', // 0xFE CYRILLIC SMALL LETTER YU
    '\u{044F}', // 0xFF CYRILLIC SMALL LETTER YA
];

/// The character a byte stands for in Windows-1251.
///
/// An undefined byte — `0x98`, the only one Microsoft leaves out — is the
/// replacement character, which is what every Windows decoder shows for it.
pub const fn cp1251_char(b: u8) -> char {
    CP1251[b as usize]
}
