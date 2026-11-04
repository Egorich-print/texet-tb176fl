/*
 * A raw ADB handshake against the teXet, below the adb server.
 *
 * The host's adb client and the adb server both sit on top of this: the
 * server claims the device, talks to adbd over the bulk endpoints, and
 * presents it as "connected". If adbd is not answering, the device never
 * appears — and the host has no way to tell that apart from "the cable is
 * wrong".
 *
 * So this does the lowest-level thing there is: find the device, find its
 * bulk endpoints, and send the ADB connection packet ("CNXN") exactly as
 * the protocol specifies, then wait for the answer with a timeout. The
 * answer is a "CNXN" back; silence means adbd is not there.
 *
 * The packet: a command header (command, arg0, arg1, data_length,
 * data_crc32) followed by the payload. The connection string is
 * "host::features=...\0".
 *
 * Usage: adb-handshake [vendor] [product]
 */

#include <libusb.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

#define ADB_CNXN 0x4e584e43u /* "CNXN" little-endian */

static unsigned crc32_of(const unsigned char *data, size_t len)
{
	unsigned crc = 0;
	for (size_t i = 0; i < len; i++) {
		crc ^= data[i];
		for (int bit = 0; bit < 8; bit++) {
			crc = (crc >> 1) ^ (0xedb88320u & (unsigned)(-(int)(crc & 1)));
		}
	}
	return crc;
}

int main(int argc, char **argv)
{
	int vendor = argc > 1 ? (int)strtol(argv[1], NULL, 0) : 0x0bb4;
	int product = argc > 2 ? (int)strtol(argv[2], NULL, 0) : 0x0c02;

	libusb_context *ctx = NULL;
	if (libusb_init(&ctx) < 0) {
		fprintf(stderr, "cannot initialise libusb\n");
		return 2;
	}

	libusb_device **list = NULL;
	ssize_t count = libusb_get_device_list(ctx, &list);
	if (count < 0) {
		fprintf(stderr, "cannot list the USB devices\n");
		libusb_exit(ctx);
		return 2;
	}

	libusb_device *found = NULL;
	for (ssize_t i = 0; i < count; i++) {
		struct libusb_device_descriptor desc;
		if (libusb_get_device_descriptor(list[i], &desc) != 0)
			continue;
		if (desc.idVendor == vendor && desc.idProduct == product) {
			found = list[i];
			printf("found %04x:%04x  %s  bus %d device %d\n", desc.idVendor,
			       desc.idProduct, desc.iProduct ? "" : "", libusb_get_bus_number(list[i]),
			       libusb_get_device_address(list[i]));
			break;
		}
	}
	if (!found) {
		printf("no %04x:%04x on the bus\n", vendor, product);
		libusb_free_device_list(list, 1);
		libusb_exit(ctx);
		return 1;
	}

	libusb_device_handle *handle = NULL;
	if (libusb_open(found, &handle) != 0) {
		fprintf(stderr, "cannot open the device (another program may hold it)\n");
		libusb_free_device_list(list, 1);
		libusb_exit(ctx);
		return 2;
	}
	libusb_free_device_list(list, 1);

	/* The ADB interface: one bulk IN and one bulk OUT. */
	struct libusb_config_descriptor *config = NULL;
	libusb_get_active_config_descriptor(found, &config);
	if (!config) {
		fprintf(stderr, "no active configuration\n");
		libusb_close(handle);
		libusb_exit(ctx);
		return 2;
	}
	int in_ep = -1, out_ep = -1;
	for (int i = 0; i < config->bNumInterfaces; i++) {
		const struct libusb_interface *iface = &config->interface[i];
		for (int j = 0; j < iface->num_altsetting; j++) {
			const struct libusb_interface_descriptor *alt = &iface->altsetting[j];
			if (alt->bInterfaceClass != 0xff)
				continue;
			for (int k = 0; k < alt->bNumEndpoints; k++) {
				const struct libusb_endpoint_descriptor *ep = &alt->endpoint[k];
				if ((ep->bEndpointAddress & 0x80) && ep->bmAttributes == 0x02)
					in_ep = ep->bEndpointAddress;
				if (!(ep->bEndpointAddress & 0x80) && ep->bmAttributes == 0x02)
					out_ep = ep->bEndpointAddress;
			}
		}
	}
	libusb_free_config_descriptor(config);
	printf("bulk in=0x%02x out=0x%02x\n", in_ep, out_ep);
	if (in_ep < 0 || out_ep < 0) {
		fprintf(stderr, "the device has no bulk endpoints — it is not in ADB mode\n");
		libusb_close(handle);
		libusb_exit(ctx);
		return 2;
	}

	/* CNXN: "host::features=shell_v2,cmd,stat_v2\0" */
	const char *banner = "host::features=shell_v2,cmd,stat_v2";
	size_t banner_len = strlen(banner) + 1;
	unsigned char packet[24 + 256];
	memset(packet, 0, sizeof(packet));
	packet[0] = (unsigned char)(ADB_CNXN & 0xff);
	packet[1] = (unsigned char)((ADB_CNXN >> 8) & 0xff);
	packet[2] = (unsigned char)((ADB_CNXN >> 16) & 0xff);
	packet[3] = (unsigned char)((ADB_CNXN >> 24) & 0xff);
	/* The version is a little-endian u32: 0x01000000 -> 00 00 00 01. */
	packet[4] = 0x00;
	packet[5] = 0x00;
	packet[6] = 0x00;
	packet[7] = 0x01;
	packet[8] = (unsigned char)(banner_len & 0xff);
	packet[9] = (unsigned char)((banner_len >> 8) & 0xff);
	packet[10] = (unsigned char)((banner_len >> 16) & 0xff);
	packet[11] = (unsigned char)((banner_len >> 24) & 0xff);
	memcpy(packet + 24, banner, banner_len);
	unsigned crc = crc32_of(packet + 24, banner_len);
	packet[12] = (unsigned char)(crc & 0xff);
	packet[13] = (unsigned char)((crc >> 8) & 0xff);
	packet[14] = (unsigned char)((crc >> 16) & 0xff);
	packet[15] = (unsigned char)((crc >> 24) & 0xff);

	int sent = libusb_bulk_transfer(handle, (unsigned char)out_ep, packet,
					(int)(24 + banner_len), NULL, 5000);
	printf("sent CNXN: %d bytes written\n", sent);
	if (sent < 0) {
		printf("the write did not complete — the device is not reading its endpoint\n");
		libusb_close(handle);
		libusb_exit(ctx);
		return 1;
	}

	/* Now the answer. The device has ten seconds to say anything. */
	unsigned char reply[256];
	int got = libusb_bulk_transfer(handle, (unsigned char)in_ep, reply, sizeof(reply),
				       NULL, 10000);
	printf("read %d bytes\n", got);
	if (got >= 8) {
		unsigned cmd = reply[0] | (reply[1] << 8) | (reply[2] << 16) | ((unsigned)reply[3] << 24);
		printf("reply command: %c%c%c%c\n", reply[0] ? reply[0] : '?', reply[1],
		       reply[2], reply[3]);
		printf("  (0x%08x)\n", cmd);
	} else {
		printf("no answer — adbd is not talking\n");
	}
	libusb_close(handle);
	libusb_exit(ctx);
	return got >= 8 ? 0 : 1;
}
