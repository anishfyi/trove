import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

// MARK: - Client Configuration & Errors

public struct TroveClientConfiguration: Codable, Sendable, Equatable {
    public var baseURL: URL
    public var bearerToken: String?
    public var timeoutSeconds: TimeInterval
    public var deviceId: String

    public init(
        baseURL: URL = URL(string: "http://127.0.0.1:7370")!,
        bearerToken: String? = nil,
        timeoutSeconds: TimeInterval = 15.0,
        deviceId: String = "apple-client"
    ) {
        self.baseURL = baseURL
        self.bearerToken = bearerToken
        self.timeoutSeconds = timeoutSeconds
        self.deviceId = deviceId
    }
}

public enum TroveClientError: Error, Sendable, Equatable, LocalizedError {
    case invalidURL(String)
    case httpError(statusCode: Int, body: String)
    case decodingError(String)
    case networkUnavailable(String)

    public var errorDescription: String? {
        switch self {
        case .invalidURL(let path):
            return "Invalid Trove endpoint URL: \(path)"
        case .httpError(let code, let body):
            return "Trove server responded with HTTP \(code): \(body)"
        case .decodingError(let detail):
            return "Failed to decode Trove response: \(detail)"
        case .networkUnavailable(let detail):
            return "Unable to reach Trove server: \(detail)"
        }
    }
}

// MARK: - Transport Abstraction

public struct TroveHTTPResponse: Sendable {
    public let statusCode: Int
    public let data: Data

    public init(statusCode: Int, data: Data) {
        self.statusCode = statusCode
        self.data = data
    }
}

/// Mockable async HTTP transport so `TroveClient` works identically across Apple platforms, Linux, and tests.
public protocol TroveHTTPTransport: Sendable {
    func send(_ request: URLRequest) async throws -> TroveHTTPResponse
}

public struct URLSessionTransport: TroveHTTPTransport {
    private let timeout: TimeInterval

    public init(timeout: TimeInterval = 15.0) {
        self.timeout = timeout
    }

    public func send(_ request: URLRequest) async throws -> TroveHTTPResponse {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = timeout
        config.timeoutIntervalForResource = timeout * 2
        let session = URLSession(configuration: config)
        defer { session.invalidateAndCancel() }

        return try await withCheckedThrowingContinuation { continuation in
            let task = session.dataTask(with: request) { data, response, error in
                if let error {
                    continuation.resume(throwing: TroveClientError.networkUnavailable(error.localizedDescription))
                    return
                }
                guard let http = response as? HTTPURLResponse else {
                    continuation.resume(throwing: TroveClientError.networkUnavailable("Non-HTTP response"))
                    return
                }
                continuation.resume(returning: TroveHTTPResponse(statusCode: http.statusCode, data: data ?? Data()))
            }
            task.resume()
        }
    }
}

// MARK: - Envelope Helpers

private struct SearchResponseEnvelope: Codable {
    let hits: [HybridSearchHit]
}

private struct MemoriesResponseEnvelope: Codable {
    let memories: [MemoryNode]
}

private struct ForgetRequestBody: Codable {
    let hard: Bool
}

// MARK: - TroveClient

/// Async/await HTTP client for `trove-server` (`127.0.0.1:7370` or LAN/Tailscale self-hosted server).
public actor TroveClient {
    public private(set) var configuration: TroveClientConfiguration
    private let transport: any TroveHTTPTransport

    public init(
        configuration: TroveClientConfiguration = TroveClientConfiguration(),
        transport: (any TroveHTTPTransport)? = nil
    ) {
        self.configuration = configuration
        self.transport = transport ?? URLSessionTransport(timeout: configuration.timeoutSeconds)
    }

    public func updateConfiguration(_ newConfig: TroveClientConfiguration) {
        self.configuration = newConfig
    }

    // MARK: - Unified v1 Memory API

    public func health() async throws -> HealthStatus {
        do {
            return try await request(method: "GET", path: "/api/v1/health", queryItems: [], body: Optional<Int>.none)
        } catch TroveClientError.httpError(statusCode: 404, body: _) {
            return try await request(method: "GET", path: "/health", queryItems: [], body: Optional<Int>.none)
        }
    }

    public func listMemories(namespace: String? = nil) async throws -> [MemoryNode] {
        var items: [URLQueryItem] = []
        if let ns = namespace, !ns.isEmpty {
            items.append(URLQueryItem(name: "namespace", value: ns))
        }
        let raw = try await rawRequest(method: "GET", path: "/api/v1/memories", queryItems: items, body: Optional<Int>.none)
        let decoder = TroveJSON.makeDecoder()
        if let list = try? decoder.decode([MemoryNode].self, from: raw) {
            return list
        }
        if let envelope = try? decoder.decode(MemoriesResponseEnvelope.self, from: raw) {
            return envelope.memories
        }
        throw TroveClientError.decodingError("Expected [MemoryNode] or {memories: [...]}")
    }

    public func remember(_ payload: RememberRequest) async throws -> MemoryNode {
        try await request(method: "POST", path: "/api/v1/memories", queryItems: [], body: payload)
    }

    public func search(_ payload: SearchRequest) async throws -> [HybridSearchHit] {
        let raw = try await rawRequest(method: "POST", path: "/api/v1/search", queryItems: [], body: payload)
        let decoder = TroveJSON.makeDecoder()
        if let hits = try? decoder.decode([HybridSearchHit].self, from: raw) {
            return hits
        }
        if let envelope = try? decoder.decode(SearchResponseEnvelope.self, from: raw) {
            return envelope.hits
        }
        throw TroveClientError.decodingError("Expected [HybridSearchHit] or {hits: [...]}")
    }

    public func recall(_ payload: RecallRequest) async throws -> RecallPack {
        try await request(method: "POST", path: "/api/v1/recall", queryItems: [], body: payload)
    }

    public func profile(namespace: String = "default") async throws -> UserProfile {
        try await request(
            method: "GET",
            path: "/api/v1/profile",
            queryItems: [URLQueryItem(name: "namespace", value: namespace)],
            body: Optional<Int>.none
        )
    }

    public func graph(namespace: String = "default", includeSuperseded: Bool = false) async throws -> GraphView {
        try await request(
            method: "GET",
            path: "/api/v1/graph",
            queryItems: [
                URLQueryItem(name: "namespace", value: namespace),
                URLQueryItem(name: "include_superseded", value: includeSuperseded ? "true" : "false"),
            ],
            body: Optional<Int>.none
        )
    }

    public func dream(_ payload: DreamRequest = DreamRequest()) async throws -> DreamReport {
        try await request(method: "POST", path: "/api/v1/dream", queryItems: [], body: payload)
    }

    public func supersede(id: String, request payload: SupersedeRequest) async throws -> MemoryNode {
        let encodedId = id.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? id
        return try await request(
            method: "POST",
            path: "/api/v1/memories/\(encodedId)/supersede",
            queryItems: [],
            body: payload
        )
    }

    public func forget(id: String, hard: Bool = false) async throws -> MemoryNode {
        let encodedId = id.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? id
        return try await request(
            method: "POST",
            path: "/api/v1/memories/\(encodedId)/forget",
            queryItems: [],
            body: ForgetRequestBody(hard: hard)
        )
    }

    public func syncExport(since cursor: UInt64 = 0, namespace: String? = nil) async throws -> SyncDelta {
        var items = [URLQueryItem(name: "since", value: String(cursor))]
        if let ns = namespace, !ns.isEmpty {
            items.append(URLQueryItem(name: "namespace", value: ns))
        }
        return try await request(method: "GET", path: "/api/v1/sync/export", queryItems: items, body: Optional<Int>.none)
    }

    public func syncImport(_ delta: SyncDelta) async throws -> SyncImportResult {
        try await request(method: "POST", path: "/api/v1/sync/import", queryItems: [], body: delta)
    }

    // MARK: - Internal Request Pipeline

    private func request<Body: Encodable, Output: Decodable>(
        method: String,
        path: String,
        queryItems: [URLQueryItem],
        body: Body?
    ) async throws -> Output {
        let data = try await rawRequest(method: method, path: path, queryItems: queryItems, body: body)
        do {
            return try TroveJSON.makeDecoder().decode(Output.self, from: data)
        } catch {
            throw TroveClientError.decodingError(error.localizedDescription)
        }
    }

    private func rawRequest<Body: Encodable>(
        method: String,
        path: String,
        queryItems: [URLQueryItem],
        body: Body?
    ) async throws -> Data {
        guard var components = URLComponents(url: configuration.baseURL, resolvingAgainstBaseURL: true) else {
            throw TroveClientError.invalidURL(path)
        }
        let basePath = components.path.hasSuffix("/") ? String(components.path.dropLast()) : components.path
        components.path = basePath + path
        if !queryItems.isEmpty {
            components.queryItems = queryItems
        }
        guard let url = components.url else {
            throw TroveClientError.invalidURL(path)
        }

        var urlRequest = URLRequest(url: url)
        urlRequest.httpMethod = method
        urlRequest.timeoutInterval = configuration.timeoutSeconds
        urlRequest.setValue("application/json", forHTTPHeaderField: "Accept")
        urlRequest.setValue("TroveKit/0.2.0", forHTTPHeaderField: "User-Agent")
        urlRequest.setValue(configuration.deviceId, forHTTPHeaderField: "X-Trove-Device-Id")

        if let token = configuration.bearerToken?.trimmingCharacters(in: .whitespacesAndNewlines), !token.isEmpty {
            urlRequest.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }

        if let body {
            urlRequest.setValue("application/json", forHTTPHeaderField: "Content-Type")
            urlRequest.httpBody = try TroveJSON.makeEncoder().encode(body)
        }

        let response = try await transport.send(urlRequest)
        guard (200...299).contains(response.statusCode) else {
            let text = String(data: response.data, encoding: .utf8) ?? ""
            throw TroveClientError.httpError(statusCode: response.statusCode, body: text)
        }
        return response.data
    }
}
