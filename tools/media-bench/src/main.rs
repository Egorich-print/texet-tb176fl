use std::time::Instant;
use texet_common::{Dimensions, Gray};
use texet_media_core::DecodedFrame;

fn main() {
    let w=600u32; let h=800u32;
    let mut f = DecodedFrame::new(Dimensions::new(w,h), 0);
    for p in f.pixels.iter_mut() { *p = 0x80; }
    // gray8->gray4
    let iters=200;
    let t=Instant::now();
    for _ in 0..iters { let _ = f.to_gray4(); }
    let us = t.elapsed().as_micros() as f64 / iters as f64;
    println!("gray8->gray4 600x800: {:.1} us/frame", us);
    // scaling 640x480 -> 600x800
    let src = DecodedFrame::new(Dimensions::new(640,480),0);
    let t=Instant::now();
    for _ in 0..iters { let _ = src.scale(Dimensions::new(600,800)); }
    let us = t.elapsed().as_micros() as f64 / iters as f64;
    println!("scale 640x480->600x800: {:.1} us/frame", us);
    // dither (simple threshold) on 600x800
    let t=Instant::now();
    for _ in 0..iters {
        let mut out=vec![0u8; (w*h/8) as usize];
        for (i,p) in f.pixels.iter().enumerate() { if *p>127 { out[i/8] |= 1<<(7-(i%8)); } }
        std::hint::black_box(&out);
    }
    let us = t.elapsed().as_micros() as f64 / iters as f64;
    println!("1-bit threshold dither 600x800: {:.1} us/frame", us);
    // dirty detection: compare frames
    let mut prev = vec![0u8; (w*h) as usize];
    let t=Instant::now();
    for _ in 0..iters {
        let mut dirty=0usize;
        for i in 0..f.pixels.len() { if f.pixels[i]!=prev[i] { dirty+=1; } }
        std::hint::black_box(dirty);
    }
    let us = t.elapsed().as_micros() as f64 / iters as f64;
    println!("dirty pixel compare 600x800: {:.1} us/frame", us);
    // framebuffer memory cost
    println!("mem 1-bit 600x800: {} bytes", (w*h)/8);
    println!("mem 4-bit 600x800: {} bytes", (w*h)/2);
    println!("mem 8-bit 600x800: {} bytes", (w*h));
    // Display 2fps pixel throughput
    println!("pixels/sec at 2fps 600x800: {}", 600*800*2);
    let _ = Gray(0);
}
