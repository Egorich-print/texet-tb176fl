# REMOTE-RENDERING-PROTOCOL.md

Wire protocol (binary, little-endian) over TCP or WSS. Messages:

HELLO { client_id, protocol_version }
DISPLAY_CAPABILITIES { width, height, dpi, gray_levels, partial_refresh: bool, max_tile_bytes }
FRAME_BEGIN { frame_id, full_refresh: bool }
RECT_UPDATE { frame_id, x,y,w,h, format: PackedGray4 | Png | Raw1Bit, payload_len, payload, text_runs?: [ {x,y,w,h, font_id, size, color, text} ] }
FRAME_END { frame_id, refresh_hint: FULL | PARTIAL | FAST }
REFRESH_HINT { mode }
ACK { frame_id, status, bytes_received }
INPUT_EVENT { kind: TAP|LONGPRESS|SCROLL|KEY, x,y, key_code, timestamp }
PING { seq }
ERROR { code, message }

Flow: client HELLO + caps; server streams FRAME_BEGIN/RECT_UPDATE/FRAME_END per page; client ACK; input events forwarded. Tiles for unchanged regions omitted (dirty rect). Text runs allow device to re-typeset/reflow. Caching by (url, viewport) hash. Session state held server-side; auth via token in HELLO. Privacy: server sees all visited URLs; mitigate with user-controlled server. Offline: local book cache + lite reader fallback.

Source idea: project E-Ink streaming protocol; details invented here (mark as design, not verified).
