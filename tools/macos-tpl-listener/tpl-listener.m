// tpl-listener — a macOS IOKit Task-Port-Layer listener for USB devices.
//
// WHY THIS EXISTS
// The teXet TB-176FL in ROCKCHIP LOADER/MASKROM mode enumerates on USB but has
// no driver on Windows — the vendor manual literally says "install the driver
// for the unknown device". On macOS there is no such driver at all, and the
// device may therefore sit on the bus without any user-visible node.
//
// A TPL listener is the macOS equivalent of Device Manager's "show unknown
// devices": it registers a matching notification against the USB plane and
// prints every device as the kernel publishes it — whether or not any driver
// binds to it. It is the right tool for answering "is the book actually
// there?", because it does not depend on a driver, a /dev node or a
// user-space binding existing.
//
// WHAT IT PRINTS
// For each device: the IORegistry path, the class, the vendor/product id, the
// USB class/subclass/protocol, the product and vendor strings, the serial
// number and the bcdDevice revision. Rockchip's ids are recognised and called
// out, as are the Android debug (ADB) and mass-storage/MTP interfaces.
//
// USAGE
//   tpl-listener              # stream to stdout
//   tpl-listener --log FILE   # append to FILE (for unattended watching)
//
// Runs until killed.

#import <Foundation/Foundation.h>
#import <string.h>
#import <IOKit/IOKitLib.h>
#import <IOKit/usb/IOUSBLib.h>
#import <unistd.h>

static FILE *g_log = NULL;

static void emit(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    if (g_log) {
        vfprintf(g_log, fmt, ap);
        fflush(g_log);
    } else {
        vprintf(fmt, ap);
        fflush(stdout);
    }
    va_end(ap);
}

static const char *vendorName(int vid) {
    switch (vid) {
        case 0x2207: return "Rockchip";
        case 0x0DD8: return "Netac";
        case 0x18D1: return "Google (Android)";
        case 0x04E8: return "Samsung";
        case 0x12D1: return "Huawei";
        default: return NULL;
    }
}

static int intProp(io_service_t s, CFStringRef key) {
    CFTypeRef v = IORegistryEntryCreateCFProperty(s, key, kCFAllocatorDefault, 0);
    if (!v) return -1;
    int out = -1;
    if (CFGetTypeID(v) == CFNumberGetTypeID()) {
        int32_t n = 0;
        CFNumberGetValue((CFNumberRef)v, kCFNumberSInt32Type, &n);
        out = (int)n;
    }
    /* NOTE: the value is intentionally NOT released. Some IOKit drivers
     * publish bridged Objective-C objects, and releasing those through
     * CFRelease crashes the process. The tool is a short-lived diagnostic
     * that polls a handful of properties, so leaking them is harmless. */
    return out;
}

// Read a string property into a caller-provided, strictly bounded buffer.
//
// The buffer is sized for the worst case (4 bytes per UTF-16 unit plus a
// terminator) and the conversion is length-checked, so a long or non-ASCII
// value can never overrun it.
static int strProp(io_service_t s, CFStringRef key, char *out, size_t outLen) {
    out[0] = 0;
    CFTypeRef v = IORegistryEntryCreateCFProperty(s, key, kCFAllocatorDefault, 0);
    if (!v) return 0;
    int ok = 0;
    if (CFGetTypeID(v) == CFStringGetTypeID()) {
        CFStringRef cs = (CFStringRef)v;
        CFIndex units = CFStringGetLength(cs);
        size_t need = (size_t)units * 4 + 1;
        if (need <= outLen) {
            if (CFStringGetCString(cs, out, (CFIndex)outLen, kCFStringEncodingUTF8)) ok = 1;
        } else {
            // Too long for the buffer: truncate by taking the prefix.
            CFIndex maxUnits = (CFIndex)((outLen - 1) / 4);
            CFStringRef prefix = CFStringCreateWithSubstring(NULL, cs, CFRangeMake(0, maxUnits));
            if (prefix) {
                if (CFStringGetCString(prefix, out, (CFIndex)outLen, kCFStringEncodingUTF8)) ok = 1;
                CFRelease(prefix);
            }
        }
    }
    /* Not released - see the note in strProp(). */
    return ok;
}

static void describe(io_service_t service, const char *plane) {
    int vid = intProp(service, CFSTR("idVendor"));
    int pid = intProp(service, CFSTR("idProduct"));
    int rev = intProp(service, CFSTR("bcdDevice"));
    int cls = intProp(service, CFSTR("bInterfaceClass"));
    int sub = intProp(service, CFSTR("bInterfaceSubClass"));
    int proto = intProp(service, CFSTR("bInterfaceProtocol"));

    char product[512], vendor[256], serial[256], name[256];
    strProp(service, CFSTR("USB Product Name"), product, sizeof(product));
    strProp(service, CFSTR("USB Vendor Name"), vendor, sizeof(vendor));
    strProp(service, CFSTR("USB Serial Number"), serial, sizeof(serial));
    strProp(service, CFSTR("name"), name, sizeof(name));

    char path[1024];
    path[0] = 0;
    // The plane argument is a plane NAME ("IOService"), not a mach port.
    if (IORegistryEntryGetPath(service, "IOService", path) == KERN_SUCCESS) {
        /* path filled */
    }

    emit("\n[USB] %s\n", plane);
    emit("     path     : %s\n", path);
    emit("     name     : %s\n", name[0] ? name : "(unnamed)");
    emit("     VID:PID  : %04x:%04x", vid, pid);
    const char *vn = vendorName(vid);
    if (vn) emit("   (%s)", vn);
    emit("   bcdDevice %04x\n", rev);
    emit("     interface: class %d / sub %d / proto %d\n", cls, sub, proto);
    if (vendor[0])  emit("     vendor   : %s\n", vendor);
    if (product[0]) emit("     product  : %s\n", product);
    if (serial[0])  emit("     serial   : %s\n", serial);

    if (vid == 0x2207) {
        if (pid == 0x350B) emit("  *** Rockchip MASKROM/LOADER mode ***\n");
        else if (pid == 0x350C) emit("  *** Rockchip MASKROM mode ***\n");
        else emit("  (Rockchip)\n");
    }
    if (cls == 8 && (proto == 98 || proto == 80)) {
        emit("  *** mass-storage / MTP interface: usable without any driver ***\n");
    }
    if (cls == 255 && proto == 1) {
        emit("  *** vendor-specific interface (Rockchip ADB/loader often looks like this) ***\n");
    }

}

// The registry is polled rather than subscribed to.
//
// IOServiceAddMatchingNotification() with kIOMatchedNotification traps inside
// CoreFoundation on this macOS build (CFDataGetLength on the class-name
// CFData), and the callback-based API buys little here: the device we care
// about stays connected for minutes, so a half-second poll sees it just as
// reliably. Polling also keeps the tool free of run-loop and notification-port
// lifetime subtleties.
//
// Devices already published are reported once, keyed by their IORegistry
// path; later polls only report paths that have not been seen before, which
// is exactly "attached" semantics.
#define MAX_SEEN 128
static char g_seen[MAX_SEEN][1024];
static int g_seenCount = 0;

static int isSeen(const char *p) {
    for (int i = 0; i < g_seenCount; i++) {
        if (strcmp(g_seen[i], p) == 0) return 1;
    }
    return 0;
}

static void addSeen(const char *p) {
    if (g_seenCount >= MAX_SEEN) return;
    strncpy(g_seen[g_seenCount], p, 1023);
    g_seen[g_seenCount][1023] = 0;
    g_seenCount++;
}

static void describe(io_service_t service, const char *plane);

static void pollOnce(const char *className, const char *plane) {
    CFMutableDictionaryRef matching = IOServiceMatching(className);
    if (!matching) return;

    io_iterator_t iterator = 0;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, matching, &iterator) == KERN_SUCCESS) {
        io_service_t service;
        while ((service = IOIteratorNext(iterator))) {
            char path[1024];
            path[0] = 0;
            if (IORegistryEntryGetPath(service, "IOService", path) == KERN_SUCCESS) {
                if (!isSeen(path)) {
                    addSeen(path);
                    describe(service, plane);
                }
            }
            IOObjectRelease(service);
        }
        IOObjectRelease(iterator);
    }
    /* The matching dictionary is intentionally leaked: the tool polls for the
     * lifetime of the process. */
}

int main(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--log") == 0 && i + 1 < argc) {
            g_log = fopen(argv[i + 1], "a");
            if (!g_log) {
                fprintf(stderr, "tpl-listener: cannot open %s\n", argv[i + 1]);
                return 1;
            }
            break;
        }
    }

    emit("[tpl] macOS USB Task-Port-Layer listener\n");
    emit("[tpl] reports EVERY usb device the kernel publishes, bound or not\n");
    emit("[tpl] the teXet in Rockchip mode has no macOS driver; this sees it anyway\n");

    // Report what is already attached.
    pollOnce("IOUSBDevice", "present");
    pollOnce("IOUSBHostDevice", "present");

    emit("[tpl] polling every 500 ms for new devices\n");

    while (1) {
        usleep(500 * 1000);
        pollOnce("IOUSBDevice", "attached");
        pollOnce("IOUSBHostDevice", "attached");
    }
    return 0;
}
