/* Minimal read-only /dev/mem probe: ARM Linux syscalls, no libc.
 * Build with zig cc -nostdlib; the only output syscall writes to stdout.
 */
typedef unsigned int u32;
typedef unsigned long usize;

static inline long syscall6(long n, long a0, long a1, long a2, long a3,
                            long a4, long a5) {
    register long r0 __asm__("r0") = a0;
    register long r1 __asm__("r1") = a1;
    register long r2 __asm__("r2") = a2;
    register long r3 __asm__("r3") = a3;
    register long r4 __asm__("r4") = a4;
    register long r5 __asm__("r5") = a5;
    register long r7 __asm__("r7") = n;
    __asm__ volatile("svc 0" : "+r"(r0)
                     : "r"(r1), "r"(r2), "r"(r3), "r"(r4), "r"(r5), "r"(r7)
                     : "memory");
    return r0;
}

static u32 read32(volatile const u32 *page, u32 offset) {
    __asm__ volatile("" ::: "memory");
    return page[offset / 4];
}

struct out { usize used; char bytes[1024]; };
static void ch(struct out *o, char c) { o->bytes[o->used++] = c; }
static void text(struct out *o, const char *s) { while (*s) ch(o, *s++); }
static void hex(struct out *o, u32 v) {
    static const char digits[] = "0123456789abcdef";
    int shift;
    text(o, "0x");
    for (shift = 28; shift >= 0; shift -= 4) ch(o, digits[(v >> shift) & 15]);
}
static void field(struct out *o, const char *name, u32 value) {
    text(o, name); ch(o, '='); hex(o, value); ch(o, '\n');
}

void _start(void) {
    static const char path[] = "/dev/mem";
    struct out o;
    volatile const u32 *cru, *grf, *gpio1, *i2c1;
    u32 mux, pull, ext, gate;
    long fd = syscall6(5, (long)path, 0, 0, 0, 0, 0); /* open, O_RDONLY */
    o.used = 0;
    if (fd < 0) { text(&o, "open failed\n"); goto print; }
#define MAP(base) (volatile const u32 *)syscall6(192, 0, 4096, 1, 1, fd, (base) >> 12)
    cru = MAP(0x20000000);      /* mmap2: PROT_READ, MAP_SHARED */
    grf = MAP(0x20008000);
    gpio1 = MAP(0x20080000);
    i2c1 = MAP(0x20054000);
#undef MAP
    if ((usize)cru >= (usize)-4095 || (usize)grf >= (usize)-4095 ||
        (usize)gpio1 >= (usize)-4095 || (usize)i2c1 >= (usize)-4095) {
        text(&o, "mmap failed\n"); goto print;
    }
    gate = read32(cru, 0x64);
    mux = read32(grf, 0x50);
    pull = read32(grf, 0x7c);
    field(&o, "CRU_CLKGATE2", gate);
    field(&o, "GRF_GPIO1L_CON", mux);
    field(&o, "GRF_GPIO1_PULL", pull);
    field(&o, "GPIO1_DR", read32(gpio1, 0x00));
    field(&o, "GPIO1_DDR", read32(gpio1, 0x04));
    ext = read32(gpio1, 0x50);
    field(&o, "GPIO1_EXT", ext);
    field(&o, "I2C1_EVENTS", read32(i2c1, 0x18));
    field(&o, "I2C1_CMD", read32(i2c1, 0x1c));
    field(&o, "I2C1_STATUS", read32(i2c1, 0x20));
    field(&o, "I2C1_CTRL", read32(i2c1, 0x24));
    field(&o, "I2C1_ENABLE", read32(i2c1, 0x28));
    text(&o, "decoded gate_open="); ch(&o, (gate & (1u << 12)) ? '0' : '1');
    text(&o, " sda_fn="); ch(&o, (char)('0' + ((mux >> 12) & 3)));
    text(&o, " scl_fn="); ch(&o, (char)('0' + ((mux >> 14) & 3)));
    text(&o, " sda_high="); ch(&o, (char)('0' + ((ext >> 6) & 1)));
    text(&o, " scl_high="); ch(&o, (char)('0' + ((ext >> 7) & 1)));
    text(&o, " sda_pull_set="); ch(&o, (char)('0' + ((pull >> 6) & 1)));
    text(&o, " scl_pull_set="); ch(&o, (char)('0' + ((pull >> 7) & 1)));
    ch(&o, '\n');
print:
    syscall6(4, 1, (long)o.bytes, o.used, 0, 0, 0); /* write stdout */
    syscall6(1, 0, 0, 0, 0, 0, 0);                 /* exit */
    for (;;) { }
}
