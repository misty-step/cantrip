/// Starting the microphone and finalizing a take both suspend. Decide what the
/// next press means only after the previous press has finished. A failed start
/// must not turn an already queued Stop into another attempt to record.
@MainActor final class RecordingShortcuts {
    private var pending: Task<Void, Error>?

    func perform(_ toggle: @escaping @MainActor () async throws -> Void) async throws {
        let previous = pending
        let press = Task {
            try await previous?.value
            try await toggle()
        }
        pending = press
        defer { if pending == press { pending = nil } }
        try await press.value
    }
}
