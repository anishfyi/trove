#ifndef TROVE_FFI_H
#define TROVE_FFI_H

#ifdef __cplusplus
extern "C" {
#endif

/**
 * Opaque thread-safe handle to a Trove MemoryStore instance.
 * Created with trove_open() and released with trove_close().
 */
typedef struct TroveHandle TroveHandle;

/**
 * Open a Trove SQLite WAL database at `db_path`.
 * Pass NULL or ":memory:" to open an ephemeral in-memory database.
 * Returns NULL if opening fails.
 */
TroveHandle* trove_open(const char* db_path);

/**
 * Close and release a TroveHandle created by trove_open().
 * Safe to call with NULL (no-op).
 */
void trove_close(TroveHandle* handle);

/**
 * Store a memory node from a JSON-serialized MemoryInput payload.
 * Returns a heap-allocated UTF-8 JSON envelope:
 *   {"ok": true, "data": <MemoryNode>}
 *   {"ok": false, "error": {"code": "...", "status": 400, "message": "..."}}
 * Caller MUST free the returned string with trove_free_string().
 */
char* trove_remember_json(TroveHandle* handle, const char* input_json);

/**
 * Execute hybrid RRF search from a JSON-serialized HybridSearchQuery payload.
 * Returns a JSON envelope with "data": [<HybridSearchHit>, ...].
 * Caller MUST free the returned string with trove_free_string().
 */
char* trove_search_json(TroveHandle* handle, const char* query_json);

/**
 * Build a budgeted prompt-ready RecallPack from JSON:
 *   {"namespace": "default", "query": "...", "max_chars": 4000}
 * Returns a JSON envelope with "data": <RecallPack>.
 * Caller MUST free the returned string with trove_free_string().
 */
char* trove_recall_json(TroveHandle* handle, const char* req_json);

/**
 * Fetch the always-on synthesized UserProfile for `namespace_name`.
 * Pass NULL or empty string for the "default" namespace.
 * Returns a JSON envelope with "data": <UserProfile>.
 * Caller MUST free the returned string with trove_free_string().
 */
char* trove_profile_json(TroveHandle* handle, const char* namespace_name);

/**
 * Fetch the full GraphView (nodes, edges, stats) for `namespace_name`.
 * Pass NULL or empty string for the "default" namespace.
 * Returns a JSON envelope with "data": <GraphView>.
 * Caller MUST free the returned string with trove_free_string().
 */
char* trove_graph_json(TroveHandle* handle, const char* namespace_name);

/**
 * Run dreaming & consolidation from JSON:
 *   {"namespace": "default", "text": "...(optional)...", "source_title": "...(optional)..."}
 * Returns a JSON envelope with "data": <DreamReport>.
 * Caller MUST free the returned string with trove_free_string().
 */
char* trove_dream_json(TroveHandle* handle, const char* req_json);

/**
 * Export Lamport sync changelog entries from JSON:
 *   {"since_seq": 0, "namespace": "...(optional)..."}
 * Returns a JSON envelope with "data": <SyncDelta>.
 * Caller MUST free the returned string with trove_free_string().
 */
char* trove_sync_export_json(TroveHandle* handle, const char* req_json);

/**
 * Apply an incoming SyncDelta JSON payload idempotently.
 * Returns a JSON envelope with "data": <SyncApplyResult>.
 * Caller MUST free the returned string with trove_free_string().
 */
char* trove_sync_import_json(TroveHandle* handle, const char* delta_json);

/**
 * Free a UTF-8 JSON string returned by any trove_*_json() function.
 * Safe to call with NULL (no-op).
 */
void trove_free_string(char* ptr);

#ifdef __cplusplus
}
#endif

#endif /* TROVE_FFI_H */
