# Recorded module output

`tests/recorded.rs` runs each `*.nmea` file here through `Splitter` and `Merger`. None of these files comes from our
module. When the module arrives, a log from it joins them.

A file holds one NMEA sentence per line, with `\n` or `\r\n` line ends. The test feeds each line with `\r\n`, as the
module sends it. The same burst-end rule applies to each file: a burst ends before each RMC (a u-blox burst starts with
its RMC) and at the end of the file. It suits logs with GST (our set-up) and without it (the module's default output).
If a second lacks its RMC, the sentence with the new time closes the previous second.

## `burst.nmea`

- Source: this repository, the `BURST` of `src/gnss/nmea.rs`.
- Licence: MIT, as this repository.
- Receiver: none. The sentences are written in the u-blox M10 NMEA 4.11 format and are not from our module. They are
  the sentence set that our set-up produces (RMC, GGA, GSA, GSV and GST).
- Length: one second, one burst. The burst ends at the end of the file.

## `max-m10s-esp32-to-gps.nmea`

- Source:
  <https://github.com/mithro/esp32-to-gps/blob/f2b782fba70028e7effeddba303f6fd8e2c8f841/firmware/fixtures/max-m10s-nmea.bin>
  (commit `f2b782fba70028e7effeddba303f6fd8e2c8f841`, the bytes unchanged).
- Licence: Apache-2.0, text in [`LICENSE-APACHE-2.0`](LICENSE-APACHE-2.0) (the upstream `LICENSE`). The upstream
  repository has no `NOTICE` file.
- Receiver: u-blox MAX-M10S, firmware SPG 5.10 (PROTVER 34.10), its default NMEA 4.11 output at 38400 Bd, captured
  with `gpspipe -R`. Not from our module.
- The author's anonymiser moved every position to Victoria Square, Adelaide.
- Length: about 32 s (07:14:35 to 07:15:06 UTC; the RMC of 07:14:55 is missing from the capture). No GST. Each burst
  ends before the next RMC.
- It is shorter than the 60 s that M2 asked for. The user decided on 2026-12-14 to accept it: no longer public M10 log
  under a suitable licence was found when M2 was built.
