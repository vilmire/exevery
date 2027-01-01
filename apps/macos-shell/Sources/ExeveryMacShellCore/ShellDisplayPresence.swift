import Foundation

/// Which displays count as connected. macOS reports several changes at once, and a TV drops out for
/// a second or two when it changes its input or mode, or wakes: a short drop is no change at all.
public struct ShellDisplayPresence: Equatable, Sendable {
    /// Longer than a TV needs for a new mode (one to two seconds), and short enough that
    /// someone who pulled the cable does not wait for the game.
    public static let drop: TimeInterval = 3
    /// After the Mac slept a TV has to wake as well, often from its own standby.
    public static let wake: TimeInterval = 10

    /// What went away for good, and what came and stayed.
    public struct Change: Equatable, Sendable {
        public var gone: Set<String> = []
        public var back: Set<String> = []
        public init(gone: Set<String> = [], back: Set<String> = []) {
            self.gone = gone
            self.back = back
        }
    }

    private var steady: Set<String>?
    private var missing: [String: Date] = [:]
    private var arriving: [String: Date] = [:]
    private var present: Set<String> = []
    private var asleep = false
    private var awake: Date?

    public init() {}

    /// Out of sight for a moment, and still counted.
    public var dropped: Set<String> { Set(missing.keys) }

    /// The displays macOS names now. Returns those that are back from a short drop.
    @discardableResult
    public mutating func update(_ ids: Set<String>, at now: Date) -> Set<String> {
        guard let steady else {
            // What is there when the app starts did not come back from anywhere.
            guard !ids.isEmpty else { return [] }
            self.steady = ids
            present = ids
            return []
        }
        // Without any display (the lid closed and the cable pulled) nobody waited: count from here.
        if present.isEmpty, !ids.isEmpty { missing = missing.mapValues { _ in now } }
        present = ids
        let returned = ids.intersection(missing.keys)
        for id in returned { missing[id] = nil }
        for id in steady.subtracting(ids) where missing[id] == nil { missing[id] = now }
        arriving = arriving.filter { ids.contains($0.key) }
        for id in ids.subtracting(steady) where arriving[id] == nil { arriving[id] = now }
        return returned
    }

    public mutating func slept() { asleep = true }
    public mutating func woke(at now: Date) {
        asleep = false
        awake = now
        missing = missing.mapValues { _ in now }
    }

    /// The same display under another id, as on another port.
    public mutating func rename(_ old: String, to new: String) {
        guard let steady, steady.contains(old) else { return }
        self.steady = steady.subtracting([old]).union([new])
        missing[old] = nil
        arriving[new] = nil
    }

    private func due(_ since: Date) -> Date {
        max(since.addingTimeInterval(Self.drop), awake?.addingTimeInterval(Self.wake) ?? .distantPast)
    }

    /// When to call `settle` next; nil when all is settled, or nothing can be decided yet.
    public var next: Date? {
        guard !asleep, !present.isEmpty else { return nil }
        return (missing.values.map(due) + arriving.values.map { $0.addingTimeInterval(Self.drop) }).min()
    }

    public mutating func settle(at now: Date) -> Change {
        guard !asleep, !present.isEmpty, let steady else { return Change() }
        let change = Change(
            gone: Set(missing.filter { due($0.value) <= now }.keys),
            back: Set(arriving.filter { $0.value.addingTimeInterval(Self.drop) <= now }.keys))
        for id in change.gone { missing[id] = nil }
        for id in change.back { arriving[id] = nil }
        self.steady = steady.subtracting(change.gone).union(change.back)
        return change
    }
}
