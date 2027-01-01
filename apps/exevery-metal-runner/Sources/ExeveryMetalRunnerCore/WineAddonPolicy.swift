import Foundation
import CryptoKit

/// Wine's optional add-ons, Mono (.NET) and Gecko (HTML), when a prefix is set up and
/// when an installer needs one.
///
/// An add-on the runtime does not carry has its registration switched off for that one
/// Wine command, so Wine neither downloads it nor asks. A program that needs a missing
/// one is refused with `needs_dependency`: a .NET program by its header, any other by
/// `EXEVERY_REQUIRED_WINE_ADDONS` in its recipe's environment.
public enum WineAddonPolicy {
    public struct MissingDependency: Error, CustomStringConvertible {
        public let dependency: String
        public var description: String { "stage=prerequisite reason=needs_dependency dependency=\(dependency)" }
    }
    // Versions and digests as in the runtime's Wine (appwiz.cpl/addons.c), which
    // checks them again before it installs one.
    private static let packages: [(String, String, String)] = [
        ("mono", "wine-mono-10.4.1-x86.msi", "071f4b2887e1c97a11d791ff3d65be9429eed6dec4c2708888bfd546ba358e23"),
        ("gecko", "wine-gecko-2.47.4-x86.msi", "26cecc47706b091908f7f814bddb074c61beb8063318e9efc5a7f789857793d6"),
        ("gecko", "wine-gecko-2.47.4-x86_64.msi", "e590b7d988a32d6aa4cf1d8aa3aa3d33766fdd4cf4c89c2dcc2095ecb28d066f")
    ]
    private static let sharedMonoFrameworkRoot = #"C:\windows\Microsoft.NET\Framework\"#
    public static func validBundledAddon(_ kind: String, environment: [String: String]) -> Bool {
        guard let runtime = environment["EXEVERY_METAL_RUNTIME_DIR"] else { return false }
        let directory = environment["WINEDATADIR"] ?? runtime + "/wine/share/wine"
        if kind == "mono", sharedMono(in: directory) { return true }
        if kind == "gecko", sharedGecko(in: directory) { return true }
        return packages.filter { $0.0 == kind }.allSatisfy { entry in
            verifiedPackage(path: "\(directory)/\(entry.0)/\(entry.1)", sha256: entry.2)
        }
    }
    /// Wine Gecko unpacked where mshtml looks for a shared install
    /// (`gecko/wine-gecko-<version>-<arch>`). mshtml uses it in place: no prefix
    /// gets a copy and nothing is installed or downloaded. Both architectures must
    /// be there, since a 32-bit and a 64-bit program each load their own.
    public static func sharedGecko(in directory: String) -> Bool {
        let gecko = directory + "/gecko"
        guard let entries = try? FileManager.default.contentsOfDirectory(atPath: gecko) else { return false }
        return ["-x86", "-x86_64"].allSatisfy { arch in
            entries.contains { name in
                name.hasPrefix("wine-gecko-") && name.hasSuffix(arch)
                    && FileManager.default.fileExists(atPath: "\(gecko)/\(name)/xul.dll")
            }
        }
    }
    /// Wine Mono unpacked where mscoree looks for a shared install
    /// (`mono/wine-mono-<version>`). mscoree uses it in place, and wineboot installs
    /// only its small support MSI, which writes the .NET registration; so wineboot
    /// must keep mscoree on.
    public static func sharedMono(in directory: String) -> Bool {
        let mono = directory + "/mono"
        guard let entries = try? FileManager.default.contentsOfDirectory(atPath: mono) else { return false }
        return entries.contains { name in
            name.hasPrefix("wine-mono-")
                && FileManager.default.fileExists(atPath: "\(mono)/\(name)/support/winemono-support.msi")
                && FileManager.default.fileExists(atPath: "\(mono)/\(name)/bin/libmono-2.0-x86_64.dll")
        }
    }

    /// Wine's unpacked Mono does not write InstallRoot, which the custom actions of a
    /// .NET installer can need before any program has run. A native .NET installation
    /// that is registered in either view is left alone.
    public static func managedInstallerRegistryArguments(environment: [String: String]) -> [String]? {
        if let native = nativeDotnetRegistryArguments(environment: environment) { return native }
        guard let runtime = environment["EXEVERY_METAL_RUNTIME_DIR"],
              sharedMono(in: environment["WINEDATADIR"] ?? runtime + "/wine/share/wine") else { return nil }
        return frameworkRegistryArguments([("64", sharedMonoFrameworkRoot), ("32", sharedMonoFrameworkRoot)])
    }

    /// A prefix can have Microsoft's .NET and its mscoree.dll without InstallRoot,
    /// which that DLL needs before it can start a .NET program.
    public static func nativeDotnetRegistryArguments(environment: [String: String]) -> [String]? {
        guard let prefix = environment["WINEPREFIX"], !prefix.isEmpty else { return nil }
        let frameworks = [("64", "Framework64"), ("32", "Framework")]
        let installed = frameworks.compactMap { view, directory -> (String, String)? in
            let clr = "\(prefix)/drive_c/windows/Microsoft.NET/\(directory)/v4.0.30319/clr.dll"
            guard FileManager.default.fileExists(atPath: clr) else { return nil }
            return (view, "C:\\windows\\Microsoft.NET\\\(directory)\\")
        }
        guard !installed.isEmpty else { return nil }
        let repairMonoRoot = installed.contains { $0.0 == "64" } && hasSharedMonoRootIn64BitView(prefix: prefix)
        return frameworkRegistryArguments(installed, repairMonoRoot: repairMonoRoot)
    }

    /// mshtml registers itself (its classes and the `text/html` handler) when a prefix
    /// is made, unless Gecko was missing then, and embedded pages stay empty without
    /// it. Register it once, now that Gecko is there; the hive says whether that has
    /// been done.
    public static func mshtmlRegistrationArguments(environment: [String: String]) -> [String]? {
        guard validBundledAddon("gecko", environment: environment),
              let prefix = environment["WINEPREFIX"], !prefix.isEmpty,
              let data = try? Data(contentsOf: URL(fileURLWithPath: prefix).appendingPathComponent("system.reg"),
                                   options: .mappedIfSafe) else { return nil }
        let registered = Data(("\n" + #"[Software\\Classes\\MIME\\Database\\Content Type\\text/html]"#).utf8)
        return data.range(of: registered) == nil ? ["regsvr32.exe", "/s", "mshtml.dll"] : nil
    }

    private static func hasSharedMonoRootIn64BitView(prefix: String) -> Bool {
        // Wine keeps the 64-bit view of HKLM in system.reg and the 32-bit view under
        // Wow6432Node. Look only for the value this app writes.
        let hive = URL(fileURLWithPath: prefix).appendingPathComponent("system.reg")
        guard let data = try? Data(contentsOf: hive, options: .mappedIfSafe),
              let section = data.range(of: Data(("\n" + #"[Software\\Microsoft\\.NETFramework]"#).utf8)) else {
            return false
        }
        let start = section.upperBound
        let end = data.range(of: Data("\n[".utf8), in: start..<data.endIndex).map { $0.lowerBound + 1 } ?? data.endIndex
        let fallback = Data(("\n" + #""InstallRoot"="C:\\windows\\Microsoft.NET\\Framework\\""# + "\n").utf8)
        return data.range(of: fallback, in: start..<end) != nil
    }

    private static func frameworkRegistryArguments(_ roots: [(String, String)], repairMonoRoot: Bool = false) -> [String] {
        let key = #"HKLM\Software\Microsoft\.NETFramework"#
        let commands = roots.map { view, root -> String in
            let query = "reg.exe query \(key) /v InstallRoot /reg:\(view)"
            let write = "reg.exe add \(key) /v InstallRoot /t REG_SZ /d \(root) /reg:\(view) /f"
            if repairMonoRoot && view == "64" { return write }
            return "(\(query) >nul 2>&1 || \(write))"
        }
        return ["cmd.exe", "/d", "/c", commands.joined(separator: " && ")]
    }

    /// The command that makes an environment. The first Wine program in a new folder already
    /// sets it up, and `-u` would do all of it a second time. A folder that Wine has marked as
    /// set up but that lacks files needs `-u`, because Wine leaves it alone otherwise.
    public static func bootstrapArguments(prefix: String) -> [String] {
        let marked = FileManager.default.fileExists(atPath: prefix + "/.update-timestamp")
        return ["wineboot", marked ? "-u" : "--init"]
    }

    public static func verifiedPackage(path: String, sha256: String) -> Bool {
        guard let data = try? Data(contentsOf: URL(fileURLWithPath: path), options: .mappedIfSafe) else { return false }
        return SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined() == sha256
    }
    /// `EXEVERY_REQUIRED_WINE_ADDONS=mono,gecko` in a profile's environment names what it
    /// needs. An add-on or native .NET that is installed already counts.
    public static func validateDeclaredDependencies(environment: [String: String], executable: String? = nil) throws {
        var required = (environment["EXEVERY_REQUIRED_WINE_ADDONS"] ?? "").lowercased().split(separator: ",").map(String.init)
        let prefix = environment["WINEPREFIX"] ?? ""
        if let executable {
            let normalized = executable.replacingOccurrences(of: "\\", with: "/")
            let path: String
            if normalized.lowercased().hasPrefix("c:/") { path = prefix + "/drive_c/" + normalized.dropFirst(3) }
            else if normalized.lowercased().hasPrefix("z:/") { path = "/" + normalized.dropFirst(3) }
            else { path = normalized }
            if isManagedPE(path) { required.append("mono") }
        }
        for raw in required {
            let kind = raw.trimmingCharacters(in: .whitespaces)
            guard ["mono", "gecko"].contains(kind) else { throw MissingDependency(dependency: kind) }
            let installed = kind == "mono"
                ? FileManager.default.fileExists(atPath: prefix + "/drive_c/windows/mono/mono-2.0/bin/mono-2.0-x86.dll")
                    || FileManager.default.fileExists(atPath: prefix + "/drive_c/windows/Microsoft.NET/Framework/v4.0.30319/clr.dll")
                : FileManager.default.fileExists(atPath: prefix + "/drive_c/windows/system32/gecko/2.47.4/wine_gecko/xul.dll")
            guard installed || validBundledAddon(kind, environment: environment) else { throw MissingDependency(dependency: kind) }
        }
    }
    /// Read from the PE header's CLR directory. What a native program starts or unpacks is
    /// not seen, so its profile has to name it.
    public static func isManagedPE(_ path: String) -> Bool {
        guard let file = FileHandle(forReadingAtPath: path) else { return false }
        defer { try? file.close() }
        let dos = file.readData(ofLength: 64)
        guard dos.count == 64, dos.prefix(2) == Data([0x4d, 0x5a]) else { return false }
        func u32(_ data: Data, _ offset: Int) -> UInt32 {
            (0..<4).reduce(UInt32(0)) { $0 | UInt32(data[offset + $1]) << ($1 * 8) }
        }
        let offset = UInt64(u32(dos, 60))
        guard offset >= 64, offset < 64 * 1024 * 1024 else { return false }
        do { try file.seek(toOffset: offset) } catch { return false }
        let header = file.readData(ofLength: 24 + 240)
        guard header.count >= 24 + 224, header.prefix(4) == Data([0x50, 0x45, 0, 0]) else { return false }
        let magic = UInt16(header[24]) | UInt16(header[25]) << 8
        guard magic == 0x10b || magic == 0x20b else { return false }
        let directories = 24 + (magic == 0x20b ? 112 : 96)
        let clr = directories + 14 * 8
        guard clr + 8 <= header.count else { return false }
        return u32(header, directories - 4) > 14 && u32(header, clr) != 0 && u32(header, clr + 4) != 0
    }
    public static func bootstrapEnvironment(_ environment: [String: String]) -> [String: String] {
        // Without winemac.drv wineboot has no display driver, so Wine's "configuration is
        // being updated" window does not appear. The real display devices are recorded when
        // an app first starts with the driver.
        var disabled: Set<String> = ["winemenubuilder.exe", "winemac.drv"]
        if !validBundledAddon("mono", environment: environment) { disabled.insert("mscoree") }
        if !validBundledAddon("gecko", environment: environment) { disabled.insert("mshtml") }
        var result = disabling(disabled, in: environment)
        if validBundledAddon("mono", environment: environment) || validBundledAddon("gecko", environment: environment),
           result["WINEDATADIR"] == nil, let runtime = environment["EXEVERY_METAL_RUNTIME_DIR"] {
            result["WINEDATADIR"] = runtime + "/wine/share/wine"
        }
        return result
    }

    public static func installerEnvironment(_ environment: [String: String]) -> [String: String] {
        // Windows shortcuts stay in the prefix, where Exevery finds them. Exporting them
        // to the Mac's menus can hold an MSI's shortcut action open.
        disabling(["winemenubuilder.exe"], in: environment)
    }

    private static func disabling(_ disabled: Set<String>, in environment: [String: String]) -> [String: String] {
        var result = environment
        var tokens: [String] = []
        for raw in (environment["WINEDLLOVERRIDES"] ?? "").split(separator: ";") {
            let parts = raw.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
            guard parts.count == 2 else { tokens.append(String(raw)); continue }
            let names = parts[0].split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter {
                let lower = $0.lowercased()
                let stem = lower.hasSuffix(".dll") ? String(lower.dropLast(4)) : lower
                return !disabled.contains(stem)
            }
            if !names.isEmpty { tokens.append(names.joined(separator: ",") + "=" + parts[1]) }
        }
        tokens.append(disabled.sorted().joined(separator: ",") + "=d")
        result["WINEDLLOVERRIDES"] = tokens.joined(separator: ";")
        return result
    }
}
