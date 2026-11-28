import SwiftUI
import TroveKit
import UIKit
import UniformTypeIdentifiers

/// Real iOS Share Sheet Extension (`TroveShareExtension`) capturing URLs and text from Safari
/// or any iOS app into the shared App Group (`group.co.velofy.trove`) queue for immediate ingestion + dreaming.
@MainActor
final class ShareViewController: UIViewController {
    private var capturedTitle: String = ""
    private var capturedText: String = ""
    private var capturedURL: String?

    override func viewDidLoad() {
        super.viewDidLoad()
        extractSharedItems { [weak self] title, text, urlString in
            guard let self else { return }
            self.capturedTitle = title
            self.capturedText = text
            self.capturedURL = urlString
            self.mountSwiftUIComposer()
        }
    }

    private func mountSwiftUIComposer() {
        let composer = ShareComposerView(
            initialTitle: capturedTitle,
            initialContent: capturedText,
            initialURL: capturedURL,
            onCancel: { [weak self] in
                self?.extensionContext?.cancelRequest(
                    withError: NSError(domain: "co.velofy.trove.share", code: 0, userInfo: nil)
                )
            },
            onSave: { [weak self] title, content, urlString, memoryClass, tags in
                let item = QueuedCaptureItem(
                    title: title,
                    content: content,
                    urlString: urlString,
                    memoryClass: memoryClass,
                    tags: tags
                )
                try? TroveAppGroupStore.enqueue(item)
                self?.extensionContext?.completeRequest(returningItems: nil)
            }
        )
        let host = UIHostingController(rootView: composer)
        addChild(host)
        host.view.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(host.view)
        NSLayoutConstraint.activate([
            host.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            host.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            host.view.topAnchor.constraint(equalTo: view.topAnchor),
            host.view.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        host.didMove(toParent: self)
    }

    private func extractSharedItems(completion: @escaping @MainActor (String, String, String?) -> Void) {
        guard let extensionItems = extensionContext?.inputItems as? [NSExtensionItem] else {
            completion("Shared Note", "", nil)
            return
        }

        let providers = extensionItems.flatMap { $0.attachments ?? [] }
        let titleHint = extensionItems.compactMap { $0.attributedTitle?.string }.first ?? ""
        let bodyHint = extensionItems.compactMap { $0.attributedContentText?.string }.first ?? ""

        if let urlProvider = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.url.identifier) }) {
            urlProvider.loadItem(forTypeIdentifier: UTType.url.identifier, options: nil) { item, _ in
                let url = item as? URL
                let resolvedTitle = titleHint.isEmpty ? (url?.host ?? "Shared Link") : titleHint
                let resolvedBody = bodyHint.isEmpty ? (url?.absoluteString ?? "") : "\(bodyHint)\n\(url?.absoluteString ?? "")"
                Task { @MainActor in
                    completion(resolvedTitle, resolvedBody, url?.absoluteString)
                }
            }
            return
        }

        if let textProvider = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) }) {
            textProvider.loadItem(forTypeIdentifier: UTType.plainText.identifier, options: nil) { item, _ in
                let text = (item as? String) ?? bodyHint
                let resolvedTitle = titleHint.isEmpty ? String(text.prefix(48)) : titleHint
                Task { @MainActor in
                    completion(resolvedTitle, text, nil)
                }
            }
            return
        }

        completion(titleHint.isEmpty ? "Shared Capture" : titleHint, bodyHint, nil)
    }
}

private struct ShareComposerView: View {
    @State var title: String
    @State var content: String
    let urlString: String?
    @State var memoryClass: MemoryClass = .reference
    @State var tagsText: String = "shared"

    let onCancel: () -> Void
    let onSave: (String, String, String?, MemoryClass, [String]) -> Void

    init(
        initialTitle: String,
        initialContent: String,
        initialURL: String?,
        onCancel: @escaping () -> Void,
        onSave: @escaping (String, String, String?, MemoryClass, [String]) -> Void
    ) {
        _title = State(initialValue: initialTitle)
        _content = State(initialValue: initialContent)
        self.urlString = initialURL
        self.onCancel = onCancel
        self.onSave = onSave
    }

    var body: some View {
        let palette = TroveColorPalette.paperLight
        NavigationStack {
            Form {
                Section("Capture to Trove") {
                    TextField("Title", text: $title)
                    Picker("Memory Class", selection: $memoryClass) {
                        ForEach(MemoryClass.allCases, id: \.self) { cls in
                            Text(cls.displayName).tag(cls)
                        }
                    }
                    TextEditor(text: $content)
                        .frame(minHeight: 110)
                }
                if let urlString {
                    Section("Source URL") {
                        Text(urlString)
                            .font(.system(.caption, design: .monospaced))
                            .foregroundStyle(Color(.sRGB, red: palette.cobalt.red, green: palette.cobalt.green, blue: palette.cobalt.blue))
                    }
                }
                Section("Tags") {
                    TextField("shared, reading", text: $tagsText)
                        .textInputAutocapitalization(.never)
                }
            }
            .navigationTitle("Save to Trove")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", action: onCancel)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Queue & Dream") {
                        let tags = tagsText.split(separator: ",").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
                        onSave(
                            title.isEmpty ? String(content.prefix(44)) : title,
                            content,
                            urlString,
                            memoryClass,
                            tags
                        )
                    }
                    .disabled(content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
    }
}
