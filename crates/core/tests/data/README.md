# Recorded module output

`tests/recorded.rs` runs each `*.nmea` file here through `Splitter` and `Merger`. None of these files comes from our
module. When the module arrives, a log from it joins them.

A file holds one NMEA sentence per line, with `\n` or `\r\n` line ends. The test feeds each line with `\r\n`, as the
module sends it. A burst ends after each GST (the last sentence of a burst of the configured module) and at the end
of the file. A log without GST still gives one update per second: each new time closes the previous second.

| File         | Source                                             | Licence                 | Receiver                                                                        |
| ------------ | -------------------------------------------------- | ----------------------- | ------------------------------------------------------------------------------- |
| `burst.nmea` | This repository: the `BURST` of `src/gnss/nmea.rs` | MIT, as this repository | None. Sentences written in the u-blox M10 NMEA 4.11 format, not from our module |

No public NMEA log of a u-blox M10 receiver (NMEA 4.11, at least 60 s, licence MIT, Apache-2.0, BSD, CC0 or CC-BY) was
found when M2 was built, so `burst.nmea` stands in for one.
