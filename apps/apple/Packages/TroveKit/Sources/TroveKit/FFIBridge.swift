import Foundation
#if canImport(Darwin)
import Darwin
#elseif canImport(Glibc)
import Glibc
#endif

// MARK: - C-ABI Function Signatures matching `crates/trove-ffi/include/trove_ffi.h`

/// Opaque C pointer representing an open `TroveMemoryStore` handle from `libtrove_ffi.a` / `libtrove_ffi.dylib`.
public typealias TroveRawHandle = UnsafeMutableRawPointer

/// C-ABI function pointers exported by `crates/trove-ffi`.
public struct TroveFFISymbolTable: @unchecked Sendable {
    public typealias OpenFn = @convention(c) (UnsafePointer<CChar>?) -> TroveRawHandle?
    public typealias CloseFn = @convention(c) (TroveRawHandle?) -> Void
    public typealias UnaryJSONFn = @convention(c) (TroveRawHandle?, UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?
    public typealias BinaryJSONFn = @convention(c) (TroveRawHandle?, UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?
    public typealias SyncExportFn = @convention(c) (TroveRawHandle?, UInt64) -> UnsafeMutablePointer<CChar>?
    public typealias FreeStringFn = @convention(c) (UnsafeMutablePointer<CChar>?) -> Void
    public typealias VersionFn = @convention(c) () -> UnsafePointer<CChar>?

    public let open: OpenFn
    public let close: CloseFn
    public let remember: UnaryJSONFn
    public let search: UnaryJSONFn
    public let recall: UnaryJSONFn
    public let profile: UnaryJSONFn
    public let graph: UnaryJSONFn
    public let dream: UnaryJSONFn
    public let supersede: BinaryJSONFn
    public let forget: UnaryJSONFn
    public let syncExport: SyncExportFn
    public let syncImport: UnaryJSONFn
    public let freeString: FreeStringFn
    public let version: VersionFn?

    public init(
        open: @escaping OpenFn,
        close: @escaping CloseFn,
        remember: @escaping UnaryJSONFn,
        search: @escaping UnaryJSONFn,
        recall: @escaping UnaryJSONFn,
        profile: @escaping UnaryJSONFn,
        graph: @escaping UnaryJSONFn,
        dream: @escaping UnaryJSONFn,
        supersede: @escaping BinaryJSONFn,
        forget: @escaping UnaryJSONFn,
        syncExport: @escaping SyncExportFn,
        syncImport: @escaping UnaryJSONFn,
        freeString: @escaping FreeStringFn,
        version: VersionFn? = nil
    ) {
        self.open = open
        self.close = close
        self.remember = remember
        self.search = search
        self.recall = recall
        self.profile = profile
        self.graph = graph
        self.dream = dream
        self.supersede = supersede
        self.forget = forget
        self.syncExport = syncExport
        self.syncImport = syncImport
        self.freeString = freeString
        self.version = version
    }
}

public enum TroveFFIError: Error, Sendable, Equatable, LocalizedError {
    case libraryNotFound(String)
    case missingSymbol(String)
    case failedToOpenStore(String)
    case nullResponse(String)
    case encodingError(String)
    case decodingError(String)

    public var errorDescription: String? {
        switch self {
        case .libraryNotFound(let path): return "Could not load libtrove_ffi at \(path)"
        case .missingSymbol(let name): return "Missing required C-FFI symbol: \(name)"
        case .failedToOpenStore(let path): return "trove_open failed for path: \(path)"
        case .nullResponse(let op): return "FFI call \(op) returned null pointer"
        case .encodingError(let msg): return "FFI JSON encode error: \(msg)"
        case .decodingError(let msg): return "FFI JSON decode error: \(msg)"
        }
    }
}

// MARK: - Protocol for Pluggable Embedded Backends (XCFramework Static C-FFI, Dynamic dylib, or Swift Fallback)

public protocol TroveFFIBackend: Sendable {
    func abiVersion() async -> String
    func remember(_ request: RememberRequest) async throws -> MemoryNode
    func search(_ request: SearchRequest) async throws -> [HybridSearchHit]
    func recall(_ request: RecallRequest) async throws -> RecallPack
    func profile(namespace: String) async throws -> UserProfile
    func graph(namespace: String) async throws -> GraphView
    func dream(_ request: DreamRequest) async throws -> DreamReport
    func supersede(id: String, request: SupersedeRequest) async throws -> MemoryNode
    func forget(id: String) async throws -> MemoryNode
    func syncExport(since cursor: UInt64) async throws -> SyncDelta
    func syncImport(_ delta: SyncDelta) async throws -> SyncImportResult
}

// MARK: - C-FFI Native Backend (Static XCFramework or Dynamic `dlopen` Bridge)

/// Sendable box around raw C pointers owned exclusively by `NativeCFFIClient`.
private struct SendablePointerBox: @unchecked Sendable {
    let pointer: UnsafeMutableRawPointer
}

/// Wraps a `TroveFFISymbolTable` bound to statically-linked `libtrove_ffi.a` (via XCFramework on Apple)
/// or dynamically loaded `libtrove_ffi.dylib` / `libtrove_ffi.so`.
public actor NativeCFFIClient: TroveFFIBackend {
    private let symbols: TroveFFISymbolTable
    private let handleBox: SendablePointerBox
    private let dlHandleBox: SendablePointerBox?
    private var isClosed: Bool = false

    public init(databasePath: String, symbols: TroveFFISymbolTable, dlHandle: UnsafeMutableRawPointer? = nil) throws {
        self.symbols = symbols
        self.dlHandleBox = dlHandle.map(SendablePointerBox.init)
        let opened = databasePath.withCString { cPath in
            symbols.open(cPath)
        }
        guard let opened else {
            throw TroveFFIError.failedToOpenStore(databasePath)
        }
        self.handleBox = SendablePointerBox(pointer: opened)
    }

    /// Dynamically resolves `crates/trove-ffi` symbols from a `.dylib` (macOS) or `.so` (Linux) path.
    public static func loadDynamic(libraryPath: String, databasePath: String) throws -> NativeCFFIClient {
        guard let dl = dlopen(libraryPath, RTLD_NOW | RTLD_LOCAL) else {
            throw TroveFFIError.libraryNotFound(libraryPath)
        }

        func bind<T>(_ name: String, as type: T.Type) throws -> T {
            guard let ptr = dlsym(dl, name) else {
                dlclose(dl)
                throw TroveFFIError.missingSymbol(name)
            }
            return unsafeBitCast(ptr, to: T.self)
        }

        let symbols = TroveFFISymbolTable(
            open: try bind("trove_open", as: TroveFFISymbolTable.OpenFn.self),
            close: try bind("trove_close", as: TroveFFISymbolTable.CloseFn.self),
            remember: try bind("trove_remember", as: TroveFFISymbolTable.UnaryJSONFn.self),
            search: try bind("trove_search", as: TroveFFISymbolTable.UnaryJSONFn.self),
            recall: try bind("trove_recall", as: TroveFFISymbolTable.UnaryJSONFn.self),
            profile: try bind("trove_profile", as: TroveFFISymbolTable.UnaryJSONFn.self),
            graph: try bind("trove_graph", as: TroveFFISymbolTable.UnaryJSONFn.self),
            dream: try bind("trove_dream", as: TroveFFISymbolTable.UnaryJSONFn.self),
            supersede: try bind("trove_supersede", as: TroveFFISymbolTable.BinaryJSONFn.self),
            forget: try bind("trove_forget", as: TroveFFISymbolTable.UnaryJSONFn.self),
            syncExport: try bind("trove_sync_export", as: TroveFFISymbolTable.SyncExportFn.self),
            syncImport: try bind("trove_sync_import", as: TroveFFISymbolTable.UnaryJSONFn.self),
            freeString: try bind("trove_free_string", as: TroveFFISymbolTable.FreeStringFn.self),
            version: dlsym(dl, "trove_version").map { unsafeBitCast($0, to: TroveFFISymbolTable.VersionFn.self) }
        )

        return try NativeCFFIClient(databasePath: databasePath, symbols: symbols, dlHandle: dl)
    }

    public func close() {
        guard !isClosed else { return }
        isClosed = true
        symbols.close(handleBox.pointer)
        if let dl = dlHandleBox?.pointer {
            dlclose(dl)
        }
    }

    deinit {
        if !isClosed {
            symbols.close(handleBox.pointer)
            if let dl = dlHandleBox?.pointer {
                dlclose(dl)
            }
        }
    }

    public func abiVersion() async -> String {
        guard let fn = symbols.version, let ptr = fn() else { return "trove-ffi/c-abi" }
        return String(cString: ptr)
    }

    public func remember(_ request: RememberRequest) async throws -> MemoryNode {
        try invokeUnary(op: "trove_remember", fn: symbols.remember, payload: request)
    }

    public func search(_ request: SearchRequest) async throws -> [HybridSearchHit] {
        try invokeUnary(op: "trove_search", fn: symbols.search, payload: request)
    }

    public func recall(_ request: RecallRequest) async throws -> RecallPack {
        try invokeUnary(op: "trove_recall", fn: symbols.recall, payload: request)
    }

    public func profile(namespace: String) async throws -> UserProfile {
        try invokeStringArg(op: "trove_profile", fn: symbols.profile, arg: namespace)
    }

    public func graph(namespace: String) async throws -> GraphView {
        try invokeStringArg(op: "trove_graph", fn: symbols.graph, arg: namespace)
    }

    public func dream(_ request: DreamRequest) async throws -> DreamReport {
        try invokeUnary(op: "trove_dream", fn: symbols.dream, payload: request)
    }

    public func supersede(id: String, request: SupersedeRequest) async throws -> MemoryNode {
        guard !isClosed else { throw TroveFFIError.nullResponse("handle_closed") }
        let jsonString = try encodeJSONString(request)
        let rawString = try Self.callBinary(
            fn: symbols.supersede,
            freeFn: symbols.freeString,
            handle: handleBox,
            first: id,
            second: jsonString,
            op: "trove_supersede"
        )
        return try decodeJSON(rawString, op: "trove_supersede")
    }

    public func forget(id: String) async throws -> MemoryNode {
        try invokeStringArg(op: "trove_forget", fn: symbols.forget, arg: id)
    }

    public func syncExport(since cursor: UInt64) async throws -> SyncDelta {
        guard !isClosed else { throw TroveFFIError.nullResponse("handle_closed") }
        let rawString = try Self.callSyncExport(
            fn: symbols.syncExport,
            freeFn: symbols.freeString,
            handle: handleBox,
            cursor: cursor
        )
        return try decodeJSON(rawString, op: "trove_sync_export")
    }

    public func syncImport(_ delta: SyncDelta) async throws -> SyncImportResult {
        try invokeUnary(op: "trove_sync_import", fn: symbols.syncImport, payload: delta)
    }

    // MARK: - Marshaling Helpers

    private nonisolated static func callUnary(
        fn: TroveFFISymbolTable.UnaryJSONFn,
        freeFn: TroveFFISymbolTable.FreeStringFn,
        handle: SendablePointerBox,
        arg: String,
        op: String
    ) throws -> String {
        let ptr = arg.withCString { cArg in fn(handle.pointer, cArg) }
        guard let ptr else { throw TroveFFIError.nullResponse(op) }
        defer { freeFn(ptr) }
        return String(cString: ptr)
    }

    private nonisolated static func callBinary(
        fn: TroveFFISymbolTable.BinaryJSONFn,
        freeFn: TroveFFISymbolTable.FreeStringFn,
        handle: SendablePointerBox,
        first: String,
        second: String,
        op: String
    ) throws -> String {
        let ptr: UnsafeMutablePointer<CChar>? = first.withCString { cFirst in
            second.withCString { cSecond in
                fn(handle.pointer, cFirst, cSecond)
            }
        }
        guard let ptr else { throw TroveFFIError.nullResponse(op) }
        defer { freeFn(ptr) }
        return String(cString: ptr)
    }

    private nonisolated static func callSyncExport(
        fn: TroveFFISymbolTable.SyncExportFn,
        freeFn: TroveFFISymbolTable.FreeStringFn,
        handle: SendablePointerBox,
        cursor: UInt64
    ) throws -> String {
        guard let ptr = fn(handle.pointer, cursor) else {
            throw TroveFFIError.nullResponse("trove_sync_export")
        }
        defer { freeFn(ptr) }
        return String(cString: ptr)
    }

    private func encodeJSONString<T: Encodable>(_ value: T) throws -> String {
        let data = try TroveJSON.makeEncoder().encode(value)
        guard let str = String(data: data, encoding: .utf8) else {
            throw TroveFFIError.encodingError("UTF-8 conversion failed")
        }
        return str
    }

    private func invokeUnary<Input: Encodable, Output: Decodable>(
        op: String,
        fn: TroveFFISymbolTable.UnaryJSONFn,
        payload: Input
    ) throws -> Output {
        let jsonString = try encodeJSONString(payload)
        return try invokeStringArg(op: op, fn: fn, arg: jsonString)
    }

    private func invokeStringArg<Output: Decodable>(
        op: String,
        fn: TroveFFISymbolTable.UnaryJSONFn,
        arg: String
    ) throws -> Output {
        guard !isClosed else { throw TroveFFIError.nullResponse("handle_closed") }
        let rawString = try Self.callUnary(
            fn: fn,
            freeFn: symbols.freeString,
            handle: handleBox,
            arg: arg,
            op: op
        )
        return try decodeJSON(rawString, op: op)
    }

    private func decodeJSON<Output: Decodable>(_ string: String, op: String) throws -> Output {
        guard let data = string.data(using: .utf8) else {
            throw TroveFFIError.decodingError("Invalid UTF-8 from \(op)")
        }
        do {
            return try TroveJSON.makeDecoder().decode(Output.self, from: data)
        } catch {
            throw TroveFFIError.decodingError("\(op): \(error.localizedDescription)")
        }
    }
}

// MARK: - Swift-Native Fallback Backend & Unified Facade

/// Pure-Swift `TroveFFIBackend` backed by `LocalHybridEngine` when `libtrove_ffi` is not linked.
public struct LocalFallbackFFIBackend: TroveFFIBackend {
    public let engine: LocalHybridEngine

    public init(engine: LocalHybridEngine = LocalHybridEngine()) {
        self.engine = engine
    }

    public func abiVersion() async -> String {
        "trove-kit-swift-local/0.2.0"
    }

    public func remember(_ request: RememberRequest) async throws -> MemoryNode {
        await engine.remember(request)
    }

    public func search(_ request: SearchRequest) async throws -> [HybridSearchHit] {
        await engine.search(
            query: request.query,
            namespace: request.namespace,
            limit: request.limit,
            includeSuperseded: request.includeSuperseded
        )
    }

    public func recall(_ request: RecallRequest) async throws -> RecallPack {
        await engine.recall(
            query: request.query,
            namespace: request.namespace,
            tokenBudget: request.tokenBudget,
            limit: request.limit,
            includeProfile: request.includeProfile
        )
    }

    public func profile(namespace: String) async throws -> UserProfile {
        await engine.profile(namespace: namespace)
    }

    public func graph(namespace: String) async throws -> GraphView {
        await engine.graph(namespace: namespace)
    }

    public func dream(_ request: DreamRequest) async throws -> DreamReport {
        await engine.dream(namespace: request.namespace, dryRun: request.dryRun)
    }

    public func supersede(id: String, request: SupersedeRequest) async throws -> MemoryNode {
        guard let updated = await engine.supersede(targetId: id, request: request) else {
            throw TroveFFIError.nullResponse("supersede:\(id)")
        }
        return updated
    }

    public func forget(id: String) async throws -> MemoryNode {
        guard let forgotten = await engine.forget(id: id) else {
            throw TroveFFIError.nullResponse("forget:\(id)")
        }
        return forgotten
    }

    public func syncExport(since cursor: UInt64) async throws -> SyncDelta {
        await engine.exportSyncDelta(since: cursor)
    }

    public func syncImport(_ delta: SyncDelta) async throws -> SyncImportResult {
        await engine.applySyncDelta(delta)
    }
}

/// Unified embedded handle used by macOS and iOS apps: prefers `libtrove_ffi` XCFramework/dylib when available,
/// seamlessly falling back to `LocalHybridEngine`.
public struct TroveEmbeddedEngine: Sendable {
    public let backend: any TroveFFIBackend

    public init(backend: any TroveFFIBackend = LocalFallbackFFIBackend()) {
        self.backend = backend
    }

    /// Attempts to open a dynamic `libtrove_ffi` library, falling back to `LocalHybridEngine` if unavailable.
    public static func openAuto(libraryPath: String? = nil, databasePath: String) -> TroveEmbeddedEngine {
        if let libPath = libraryPath,
           let native = try? NativeCFFIClient.loadDynamic(libraryPath: libPath, databasePath: databasePath) {
            return TroveEmbeddedEngine(backend: native)
        }
        return TroveEmbeddedEngine(backend: LocalFallbackFFIBackend())
    }
}
