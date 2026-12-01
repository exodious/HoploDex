# Contract: command changes

No command is added or removed.

- **`FirearmInput`, `Firearm`, `AccessoryInput`, `Accessory`**: gain `acquisitionType: "bought" | "traded" | "gifted" | "inherited" | "built" | "other" | null` (`get_*`, `create_*`, `update_*`). An unknown value is refused when the input is read, as an unknown `dispositionType` is.
- **`fieldErrors.acquisitionSource`**: now also "Acquired from can't contain control characters." (`VALIDATION_ERROR`).
- **`suggest_entries`, `settle_entry`**: `field` also takes `"acquisitionSource"`: values of firearms and accessories, no built-in entries; text up to 200 characters.
- **`list_firearms`**: `groupBy` also takes `"acquisition_type"` and `"acquisition_source"`; the search also matches Acquired from and the How acquired label.
- **`list_accessories`**: `groupBy` also takes `"acquisition_type"` and `"acquisition_source"`; the search also matches the How acquired label.
- **Import report**: `snappedValues[].field` may be `"acquisitionSource"`.
