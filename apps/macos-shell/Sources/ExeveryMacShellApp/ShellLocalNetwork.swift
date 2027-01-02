import Darwin
import Foundation

/// macOS has no general preflight for Local Network. Remember the request, never assume a grant.
enum ShellLocalNetwork {
    private static let key = "Exevery.LocalNetworkRequested"

    static var requested: Bool { UserDefaults.standard.bool(forKey: key) }

    static func request() {
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0, let list else { return }
        defer { freeifaddrs(list) }
        var seen = Set<UInt32>()
        for node in sequence(first: list, next: { $0.pointee.ifa_next }) {
            let item = node.pointee
            let flags = Int32(bitPattern: item.ifa_flags)
            guard flags & IFF_UP != 0, flags & IFF_BROADCAST != 0, flags & IFF_LOOPBACK == 0,
                  let address = item.ifa_addr, Int32(address.pointee.sa_family) == AF_INET6 else { continue }
            let link = UnsafeRawPointer(address).load(as: sockaddr_in6.self)
            guard link.sin6_addr.__u6_addr.__u6_addr8.0 == 0xfe,
                  link.sin6_addr.__u6_addr.__u6_addr8.1 & 0xc0 == 0x80 else { continue }
            let index = if_nametoindex(item.ifa_name)
            guard index != 0, seen.insert(index).inserted else { continue }
            if request(on: index) {
                UserDefaults.standard.set(true, forKey: key)
                return
            }
        }
    }

    // Apple TN3179. A UDP connect checks the local route without sending a datagram.
    static func request(
        on index: UInt32,
        connectTo: (Int32, UnsafePointer<sockaddr>, socklen_t) -> Int32 = Darwin.connect
    ) -> Bool {
        guard index != 0 else { return false }
        let fd = socket(AF_INET6, SOCK_DGRAM, IPPROTO_UDP)
        guard fd >= 0 else { return false }
        defer { close(fd) }
        var peer = sockaddr_in6()
        peer.sin6_len = UInt8(MemoryLayout<sockaddr_in6>.size)
        peer.sin6_family = sa_family_t(AF_INET6)
        peer.sin6_scope_id = index
        peer.sin6_port = UInt16(9).bigEndian
        withUnsafeMutableBytes(of: &peer.sin6_addr) { bytes in
            bytes[0] = 0xfe
            bytes[1] = 0x80
            bytes.storeBytes(of: UInt64.random(in: 1...UInt64.max), toByteOffset: 8, as: UInt64.self)
        }
        let size = socklen_t(peer.sin6_len)
        return withUnsafePointer(to: &peer) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { address in
                connectTo(fd, address, size) == 0 || errno == EACCES || errno == EPERM || errno == EHOSTUNREACH
            }
        }
    }
}
