import Foundation

/// The programs a prefix runs as Windows services.
///
/// Launchers install some, and Windows keeps them running after the launcher is
/// closed. A service without a window is no reason to consider the app open.
public enum WindowsServices {
    /// Files of the services in a `system.reg`, with `/` and links resolved.
    public static func programs(systemRegistry text: String, prefixPath: String) -> Set<String> {
        var found: Set<String> = []
        var inServices = false
        text.enumerateLines { line, _ in
            if line.hasPrefix("[") {
                let key = line.lowercased()
                inServices = key.hasPrefix("[system\\\\controlset001\\\\services\\\\")
                    || key.hasPrefix("[system\\\\currentcontrolset\\\\services\\\\")
                return
            }
            guard inServices, line.lowercased().hasPrefix("\"imagepath\"="),
                  let colonOrQuote = line.range(of: "=")?.upperBound else { return }
            let value = line[colonOrQuote...].drop { $0 != "\"" }.dropFirst()
                .replacingOccurrences(of: "\\\\", with: "/").replacingOccurrences(of: "\\\"", with: "\"")
            if let path = LauncherCloser.programPath(commandLine: value, prefixPath: prefixPath, workingDirectory: nil) {
                found.insert(path.lowercased())
            }
        }
        return found
    }

    /// `pids` without the services among them that have no window.
    static func withoutServices(_ pids: [pid_t], prefixPath: String, wineLoaderPath: String?) -> [pid_t] {
        guard !pids.isEmpty,
              let data = try? Data(contentsOf: URL(fileURLWithPath: prefixPath + "/system.reg")) else { return pids }
        let services = programs(systemRegistry: String(decoding: data, as: UTF8.self), prefixPath: prefixPath)
        guard !services.isEmpty else { return pids }
        let windows = Set(LauncherCloser.windowsOnScreen(atLeast: CGSize(width: 1, height: 1)).keys)
        let running = LauncherCloser.programs(prefixPath: prefixPath, wineLoaderPath: wineLoaderPath)
        let idle = Set(running.filter { program in
            program.path.map { services.contains($0.lowercased()) } == true && !windows.contains(program.pid)
        }.map(\.pid))
        return pids.filter { !idle.contains($0) }
    }
}
