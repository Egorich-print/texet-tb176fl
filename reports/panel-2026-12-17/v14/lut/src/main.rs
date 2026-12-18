use std::io::Read;
use texet_platform_rk29::{
    dspram::{self, DspRamPort},
    waveform::WaveformBlob,
};
struct Ram([u8; 4096], usize);
impl DspRamPort for Ram {
    type Error = std::convert::Infallible;
    fn write_word(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        assert_eq!(offset as usize, self.1);
        self.0[self.1..self.1 + 4].copy_from_slice(&value.to_le_bytes());
        self.1 += 4;
        Ok(())
    }
}
fn main() {
    let raw = std::fs::read("research/eink/artifacts/waveform-tb176fl-board.rkf").unwrap();
    let blob = WaveformBlob::parse(&raw).unwrap();
    let image = dspram::image_for(&blob, 1, 22).unwrap();
    assert_eq!(image.phases(), 54);
    assert!(image.page(1).is_none());
    let mut ram = Ram([0xa5; 4096], 0);
    dspram::write_page(&mut ram, &image.page(0).unwrap()).unwrap();
    let mut reference = Vec::new();
    std::io::stdin().read_to_end(&mut reference).unwrap();
    assert_eq!(reference.len(), 3456);
    assert_eq!(ram.1, 3456);
    assert!(ram.0[3456..].iter().all(|&x| x == 0xa5));
    let mismatches = reference
        .iter()
        .zip(ram.0)
        .filter(|(a, b)| **a != *b)
        .count();
    assert_eq!(mismatches, 0);
    println!(
        "PASS: mode1 22C 54 phases, 864 consecutive LE32 writes, 3456/3456 bytes equal, 640 bytes untouched"
    );
}
