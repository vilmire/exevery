import Foundation
import Darwin

/// One conversion for every place that names or compares a device number.
///
/// macOS's `dev_t` is a signed 32-bit number, and exevery-core (Rust's `MetadataExt::dev()`)
/// sign-extends it. How Wine converts a negative one when it names `server-<dev>-<ino>` is
/// not certain, so only numbers without the high bit, the same either way, are used to
/// name a server directory.
public enum WineDeviceNumber {
    public static func signExtended(_ dev: dev_t) -> UInt64 {
        UInt64(bitPattern: Int64(dev))
    }

    public static func hasUnambiguousWineServerName(_ dev: dev_t) -> Bool {
        dev >= 0
    }

    /// `server-<dev>-<ino>` for an unambiguous device number, otherwise nil.
    public static func wineServerDirectoryName(dev: dev_t, ino: ino_t) -> String? {
        guard hasUnambiguousWineServerName(dev) else { return nil }
        return "server-" + String(signExtended(dev), radix: 16) + "-" + String(UInt64(ino), radix: 16)
    }

    /// Exact unsigned value of a JSON number, or nil when Foundation decoded
    /// it lossily (e.g. as a Double). Never rounds into a false match.
    public static func exactUInt64(_ value: Any?) -> UInt64? {
        guard let number = value as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID() else { return nil }
        return UInt64(number.stringValue)
    }
}
