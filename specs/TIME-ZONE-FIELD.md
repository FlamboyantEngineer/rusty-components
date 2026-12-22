# Time zone field

Reference: ui-components `specs/TIME-ZONE-FIELD.md`.

`TimeZoneField` chooses an IANA time zone, such as `Europe/Paris`: a single
[select field](SELECT-FIELD.md) whose options are the zones, each shown by its identifier with its
offset from UTC at a reference instant. ui-components reads the zones through the browser's
`Intl` data; this port reads them from the IANA zone database bundled through the `jiff` crate,
so every platform and the web build list the same zones and offsets.

Not ported: the zones' generic names in a locale (`Nepal Time`), which need locale data the
database does not hold, list virtualization and the sliced description ahead of the first open,
form values and locales other than English.

## RC-TIME-ZONE-FIELD-1 Field

- **1.1** The field is a single, always filterable select field whose value is a zone identifier
  or `None`; every select option applies (placeholder, description, required, size, width,
  read-only, disabled, `clearable`, error, validation mode). A required field is empty without a
  zone.
- **1.2** The options are `zones`, by default `time_zone_names()`: `UTC` and the database's
  geographic zones (Africa, America, Antarctica, Arctic, Asia, Atlantic, Australia, Europe, Indian
  and Pacific), each once: older names such as `US/Eastern`, and `Asia/Calcutta` for
  `Asia/Kolkata` (the links of the database's `backward` file, but for a country's own zone such
  as `Europe/Vatican`), are left out. Each option's label is the identifier with
  spaces for underscores and its description the offset at `reference_time` (seconds since 1970,
  UTC, read to the quarter hour) as `GMT`, `GMT+05:45` or `GMT-04:00`, so daylight saving time and
  half- and quarter-hour zones follow that instant. They are ordered by that offset, west to east,
  then by identifier; without a reference instant they show their identifiers alone, by
  identifier. The filter matches the identifier and the offset, and an older name finds the zone
  that replaced it. The options are described once
  per zone list and quarter hour and kept.
- **1.3** A zone in `zones` the database does not know is left out. A chosen zone outside
  `zones` that the database reads, such as an alias (`US/Eastern`), is kept as given and offered
  too; the field never replaces a value with another identifier. A value the database does not
  read shows as itself and is invalid ("Not a known time zone").
