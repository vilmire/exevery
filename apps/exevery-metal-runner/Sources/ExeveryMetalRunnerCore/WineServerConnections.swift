import Darwin

/// A connected Unix socket can identify the Wine session of a client whose
/// environment has disappeared from ps and whose working directory is shared.
enum WineServerConnections {
    static func clientSockets(serverPID: pid_t) -> Set<UInt64> {
        Set(sockets(pid: serverPID).map { $0.soi_proto.pri_un.unsi_conn_so }.filter { $0 != 0 })
    }

    static func contains(clientPID: pid_t, in clientSockets: Set<UInt64>) -> Bool {
        !clientSockets.isEmpty && sockets(pid: clientPID).contains { clientSockets.contains($0.soi_so) }
    }

    private static func sockets(pid: pid_t) -> [socket_info] {
        let size = proc_pidinfo(pid, PROC_PIDLISTFDS, 0, nil, 0)
        guard size > 0 else { return [] }
        let stride = MemoryLayout<proc_fdinfo>.stride
        var fds = Array(repeating: proc_fdinfo(), count: Int(size) / stride + 16)
        let bytes = fds.withUnsafeMutableBytes { buffer in
            proc_pidinfo(pid, PROC_PIDLISTFDS, 0, buffer.baseAddress, Int32(buffer.count))
        }
        guard bytes > 0 else { return [] }
        return fds.prefix(Int(bytes) / stride).compactMap { fd in
            guard fd.proc_fdtype == PROX_FDTYPE_SOCKET else { return nil }
            var info = socket_fdinfo()
            let size = Int32(MemoryLayout<socket_fdinfo>.size)
            let result = proc_pidfdinfo(pid, fd.proc_fd, PROC_PIDFDSOCKETINFO, &info, size)
            guard result == size, info.psi.soi_family == AF_UNIX,
                  info.psi.soi_type == SOCK_STREAM else { return nil }
            return info.psi
        }
    }
}
