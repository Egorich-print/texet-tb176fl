E-177: CYTOPS touch protocol, from factory driver

- The controller’s 13‑byte report page is read in a single I²C transaction that performs a repeated‑START: the first message writes the 1‑byte page selector (0x00) without a STOP flag; the second message reads 13 bytes from the same address.  This is the only transaction that ever touches the touch controller, and the standby write (0x00 0x02) is a separate transaction that does not read data.
- The controller reports a 800×600 (landscape) raw coordinate space; the panel is 600×800 portrait, so the driver hands the raw X/Y pairs unchanged and the host input layer must rotate them. The rotation sense (clockwise or counter‑clockwise) cannot be deduced from the bytes.
- The driver never probes the chip for a part number; the firmware contains no identifier for the CYTOPS touch IC other than the fixed I²C address (0x71).  The part number thus remains unknown until the device is physically on hand.

Comments: Earlier report incorrectly described two separate transfers; this update corrects the description.
