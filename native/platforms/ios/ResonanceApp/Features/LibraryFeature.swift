import SwiftUI

/// LibraryFeature: Keyset-paginated lazy grid. Never holds giant catalog arrays in Swift heap.
struct LibraryFeatureView: View {
    @Environment(CoreClient.self) private var core
    @State private var searchText = ""

    private let columns = [
        GridItem(.adaptive(minimum: 156, maximum: 220), spacing: 16),
    ]

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: columns, spacing: 20) {
                    // TODO: Bind directly to keyset-paged `core.albumsPage(limit: 60, cursor:)`
                    // and downsample artwork via ImageIO to exact pixel bounds (300x300 @2x/@3x).
                    ForEach(0..<12, id: \.self) { idx in
                        VStack(alignment: .leading, spacing: 6) {
                            RoundedRectangle(cornerRadius: 12)
                                .fill(Color.secondary.opacity(0.16))
                                .aspectRatio(1, contentMode: .fit)
                            Text("Album \(idx + 1)")
                                .font(.subheadline.weight(.semibold))
                                .lineLimit(1)
                            Text("Paged row")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .padding()
            }
            .navigationTitle("Library")
            .searchable(text: $searchText, prompt: "Search local FTS5 index")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Text("\(core.library.albumCount) albums")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }
        }
    }
}
