import Foundation

/// A display connected now. Mirrored ones are one: they show the same picture.
public struct ShellDisplay: Equatable, Sendable {
    /// `CGDisplayCreateUUIDFromDisplayID`: the same after it was away.
    public let id: String
    public let name: String
    /// The Mac's own, or one that mirrors it.
    public let isBuiltIn: Bool
    public let isMain: Bool
    public let make: Make?

    /// What the display says about itself, for when its id changes, as on another port.
    public struct Make: Codable, Equatable, Hashable, Sendable {
        public let vendor, model, serial: UInt32
        public init(vendor: UInt32, model: UInt32, serial: UInt32) {
            self.vendor = vendor
            self.model = model
            self.serial = serial
        }
        /// Many displays have none, or the same one on every piece.
        var hasSerial: Bool { ![0, 1, 0x0101_0101, .max].contains(serial) }
    }

    public init(id: String, name: String, isBuiltIn: Bool, isMain: Bool, make: Make? = nil) {
        self.make = make
        self.id = id
        self.name = name
        self.isBuiltIn = isBuiltIn
        self.isMain = isMain
    }
}

/// Which display games open on.
/// It only answers when something is started: connecting a display moves nothing.
public struct ShellDisplayPolicy: Codable, Equatable, Sendable {
    public enum Use: String, Codable, CaseIterable, Sendable { case always, ask, never }

    public struct Known: Codable, Equatable, Sendable {
        public var id: String
        public var name: String
        public var seen: Date
        public var use: Use
        public var make: ShellDisplay.Make?
    }

    public enum Answer: Equatable, Sendable {
        case use(ShellDisplay)
        /// One question about all of these; the other choice is to stay at `home`.
        case ask([ShellDisplay])
    }

    /// "This Mac's display", in a game's choice and in an answer.
    public static let mac = "mac"

    /// The other displays, in the player's order. The Mac's own is not listed: it is always there, last.
    public private(set) var known: [Known] = []
    /// A game's own choice: a display's id or `mac`. A game not here follows the settings.
    public private(set) var games: [String: String] = [:]
    /// Until its display goes away; never stored.
    private var choice: Choice? = nil

    private struct Choice: Equatable, Sendable {
        var display: String
        let isHome: Bool
        /// The displays there were: a new one is asked about again after "stay here".
        var beside: Set<String>
        /// Switched by hand, not an answer to the question: it also comes before a game's own choice.
        let byHand: Bool
    }

    private enum CodingKeys: String, CodingKey { case known, games }

    public init() {}

    /// Where things are without a choice: the Mac's own display. With the lid closed, and on
    /// a Mac without a display, it is the main one.
    public static func home(_ displays: [ShellDisplay]) -> ShellDisplay? {
        displays.first(where: \.isBuiltIn) ?? displays.first(where: \.isMain) ?? displays.first
    }

    // MARK: What is connected

    /// Returns the ids that changed, old to new: a display that is surely the same under another id
    /// keeps its place and its choice. One that only looks the same is new, and asked about.
    @discardableResult
    public mutating func saw(_ displays: [ShellDisplay], at now: Date) -> [String: String] {
        var renamed: [String: String] = [:]
        for display in displays where !display.isBuiltIn {
            if let i = known.firstIndex(where: { $0.id == display.id }) {
                known[i].name = display.name
                known[i].seen = now
                known[i].make = display.make ?? known[i].make
                continue
            }
            let alike = known.indices.filter { known[$0].make != nil && known[$0].make == display.make && known[$0].name == display.name }
            if display.make?.hasSerial == true, alike.count == 1, displays.filter({ $0.make == display.make }).count == 1 {
                let i = alike[0], old = known[i].id
                known[i].id = display.id
                known[i].seen = now
                games = games.mapValues { $0 == old ? display.id : $0 }
                if choice?.display == old { choice?.display = display.id }
                if choice?.beside.remove(old) != nil { choice?.beside.insert(display.id) }
                renamed[old] = display.id
            } else {
                let place = alike.last.map { $0 + 1 } ?? known.count
                known.insert(Known(id: display.id, name: display.name, seen: now, use: .ask, make: display.make), at: place)
            }
        }
        return renamed
    }

    /// Call when displays went away or came for good (`ShellDisplayPresence`): a choice ends with its
    /// display and does not come back with it.
    public mutating func settled(_ displays: [ShellDisplay]) {
        guard let choice else { return }
        let ids = Set(displays.map(\.id))
        if !ids.contains(choice.display) || (choice.isHome && ids != choice.beside) { self.choice = nil }
    }

    /// As if it had never been seen.
    public mutating func forget(_ id: String) {
        known.removeAll { $0.id == id }
        games = games.filter { $0.value != id }
    }

    // MARK: Where to

    /// Nil only without any display.
    public func answer(game: String? = nil, among displays: [ShellDisplay]) -> Answer? {
        guard let home = Self.home(displays) else { return nil }
        guard displays.count > 1 else { return .use(home) }
        let find = { (id: String) in displays.first { $0.id == id } }
        let chosen = choice.flatMap { find($0.display) }
        if let chosen, choice?.byHand == true { return .use(chosen) }
        if let own = game.flatMap({ games[$0] }) {
            if own == Self.mac { return .use(home) }
            // Not there: the order decides.
            if let display = find(own) { return .use(display) }
        }
        if let chosen { return .use(chosen) }
        for (i, entry) in known.enumerated() {
            guard let display = find(entry.id) else { continue }
            switch entry.use {
            case .always: return .use(display)
            case .never: continue
            case .ask:
                // Staying needs no question.
                if display.id == home.id { continue }
                return .ask(known[i...].filter { $0.use != .never && $0.id != home.id }.compactMap { find($0.id) })
            }
        }
        return .use(home)
    }

    /// The display chosen for now, by hand or as an answer.
    public func chosen(among displays: [ShellDisplay]) -> ShellDisplay? {
        choice.flatMap { choice in displays.first { $0.id == choice.display } }
    }

    // MARK: What the player says

    /// The answer to the question about `asked`; `mac` is to stay. False when that display is gone.
    public mutating func answered(_ id: String, asked: [String], remember: Bool, among displays: [ShellDisplay]) -> Bool {
        guard let display = target(id, displays) else { return false }
        if remember {
            let stays = display.id == Self.home(displays)?.id
            for i in known.indices {
                if known[i].id == display.id, !stays { known[i].use = .always }
                if stays, asked.contains(known[i].id), known[i].use == .ask { known[i].use = .never }
            }
        }
        choose(display, byHand: false, displays)
        return true
    }

    public mutating func switched(to id: String, among displays: [ShellDisplay]) -> Bool {
        guard let display = target(id, displays) else { return false }
        choose(display, byHand: true, displays)
        return true
    }

    /// A newer word than what was chosen for now, as are the order and a game's own choice.
    public mutating func set(_ use: Use, for id: String) -> Bool {
        guard let i = known.firstIndex(where: { $0.id == id }) else { return false }
        known[i].use = use
        choice = nil
        return true
    }

    /// Those not named keep their order, after the others.
    public mutating func order(_ ids: [String]) {
        let place = Dictionary(ids.enumerated().map { ($1, $0) }, uniquingKeysWith: { first, _ in first })
        known = known.enumerated().sorted {
            (place[$0.element.id] ?? .max, $0.offset) < (place[$1.element.id] ?? .max, $1.offset)
        }.map(\.element)
        choice = nil
    }

    /// Nil follows the settings again.
    public mutating func setGame(_ game: String, to id: String?) -> Bool {
        guard let id else {
            games[game] = nil
            return true
        }
        guard id == Self.mac || known.contains(where: { $0.id == id }) else { return false }
        games[game] = id
        return true
    }

    private func target(_ id: String, _ displays: [ShellDisplay]) -> ShellDisplay? {
        id == Self.mac ? Self.home(displays) : displays.first { $0.id == id }
    }

    private mutating func choose(_ display: ShellDisplay, byHand: Bool, _ displays: [ShellDisplay]) {
        choice = Choice(
            display: display.id, isHome: display.id == Self.home(displays)?.id, beside: Set(displays.map(\.id)), byHand: byHand)
    }
}
