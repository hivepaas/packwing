import StoreKit
import SwiftUI

@main
struct PackwingApp: App {
    @State private var model = AppModel()

    init() {
        useNunitoInBars()
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(model)
                .tint(Tonal.accent)
                .font(.nunito(17))
                // Drawn again in a language chosen in Settings.
                .id(model.language)
                // An archive opened in packwing from Files, Mail or another
                // app's Share sheet: read where it is, or, a copy Mail gave,
                // kept out of Files (AppModel.receive).
                .onOpenURL { model.open($0) }
                #if DEBUG
                // `-open <path>` at launch: opens that archive at once.
                .task {
                    if let path = UserDefaults.standard.string(forKey: "open") {
                        model.open(URL(filePath: path))
                    }
                    // `-receive <path>`: that archive given as Mail gives one, a
                    // copy in packwing's Documents/Inbox.
                    if let path = UserDefaults.standard.string(forKey: "receive") {
                        let inbox = URL.documentsDirectory.appending(path: "Inbox", directoryHint: .isDirectory)
                        let copy = inbox.appending(path: URL(filePath: path).lastPathComponent)
                        try? FileManager.default.createDirectory(at: inbox, withIntermediateDirectories: true)
                        try? FileManager.default.removeItem(at: copy)
                        try? FileManager.default.copyItem(at: URL(filePath: path), to: copy)
                        model.open(copy)
                    }
                    // `-dropFiles <path>|<path>…`: those dropped on the first
                    // screen, as Files gives them.
                    if let paths = UserDefaults.standard.string(forKey: "dropFiles") {
                        let providers = paths.split(separator: "|").compactMap { path in
                            let url = URL(filePath: String(path))
                            let provider = NSItemProvider(contentsOf: url)
                            // As Files names what it gives.
                            provider?.suggestedName = url.lastPathComponent
                            return provider
                        }
                        _ = DroppedFile.accept(providers, refusing: nil) { model.take($0) }
                    }
                    // `-new <path>|<path>…`: New archive, of those.
                    if let paths = UserDefaults.standard.string(forKey: "new") {
                        model.drafting = NewArchiveDraft(
                            paths.split(separator: "|").map { NewItem(url: URL(filePath: String($0)), scoped: false) })
                    }
                }
                #endif
        }
    }
}

struct RootView: View {
    @Environment(AppModel.self) private var model
    @AppStorage("appearance") private var appearance = Appearance.system.rawValue
    @Environment(\.scenePhase) private var phase
    @Environment(\.requestReview) private var requestReview

    var body: some View {
        @Bindable var model = model
        TabView(selection: $model.tab) {
            Tab(tr("Archives"), systemImage: "archivebox", value: AppTab.archives) {
                HomeView()
            }
            Tab(tr("Settings"), systemImage: "slider.horizontal.3", value: AppTab.settings) {
                SettingsView()
            }
            // Named here: iOS's own name for it is in the system's language.
            Tab(tr("Search"), systemImage: "magnifyingglass", value: AppTab.search, role: .search) {
                SearchView()
            }
        }
        // Light or dark, as Settings says; the system's until it does.
        .preferredColorScheme(Appearance(rawValue: appearance)?.scheme)
        // A subscription may have ended, or been renewed, while packwing was away.
        .onChange(of: phase) { _, now in
            if now == .active { Task { await model.store.refresh() } }
        }
        .sheet(item: $model.asking) { ask in
            PasswordSheet(ask: ask)
        }
        .sheet(item: $model.drafting, onDismiss: model.sheetGone) { draft in
            CreateSheet(draft: draft)
        }
        .alert(
            tr("Can’t open it"),
            isPresented: Binding(get: { model.failure != nil }, set: { if !$0 { model.failure = nil } }),
            presenting: model.failure
        ) { _ in
            Button(tr("OK"), role: .cancel) {}
        } message: { failure in
            Text(failure)
        }
        .fullScreenCover(isPresented: $model.showingJob, onDismiss: jobScreenGone) {
            if let job = model.job { JobScreen(job: job) }
        }
        .overlay(alignment: .bottom) {
            VStack(spacing: 10) {
                if let job = model.job, job.state == .running, !model.showingJob {
                    JobBanner(job: job)
                }
                if let name = model.opening {
                    BusyBanner(title: tr("Opening"), name: name) { model.stopOpening() }
                }
            }
            .padding(.bottom, 96)
            .transition(.move(edge: .bottom).combined(with: .opacity))
        }
        .animation(.default, value: model.opening)
    }

    /// A job's screen closed after it did what it was for: when the core says
    /// now is the moment (packwing_core::review), the App Store's prompt to
    /// rate packwing, a moment after. The App Store may still show nothing; it
    /// keeps to three times a year by itself.
    private func jobScreenGone() {
        guard case .done = model.job?.state else { return }
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
        guard askForReview(version: version) else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(1))
            requestReview()
        }
    }
}

/// Said while something is read, as a big one takes a moment: with a way to stop.
struct BusyBanner: View {
    let title: String
    let name: String
    let stop: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            ProgressView()
            VStack(alignment: .leading, spacing: 1) {
                Text(title)
                    .font(.nunito(13, .medium, relativeTo: .caption))
                    .foregroundStyle(Tonal.muted)
                Text(name)
                    .font(.nunito(15, .semibold, relativeTo: .subheadline))
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            Button(tr("Stop"), action: stop)
                .buttonStyle(.bordered)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .glassEffect(.regular, in: .capsule)
        .padding(.horizontal, 20)
    }
}
