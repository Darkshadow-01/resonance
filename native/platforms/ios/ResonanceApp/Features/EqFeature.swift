import SwiftUI

struct EqFeatureView: View {
    @Environment(CoreClient.self) private var core
    @State private var advancedMode = false
    @State private var eqEnabled = false
    @State private var autoPreamp = true
    @State private var simpleBands: [Float] = [0, 0, 0, 0, 0]
    private let freqs = ["60 Hz", "230 Hz", "910 Hz", "3.6 kHz", "14 kHz"]

    var body: some View {
        NavigationStack {
            Form {
                Section("Active Profile") {
                    Toggle("Enable EQ", isOn: $eqEnabled)
                    Toggle("Auto-headroom preamp", isOn: $autoPreamp)
                    Picker("Mode", selection: $advancedMode) {
                        Text("Simple").tag(false)
                        Text("Parametric (16-band)").tag(true)
                    }
                    .pickerStyle(.segmented)
                    Text("Route rule: \(core.playback.activeEqProfileId)")
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                }

                if !advancedMode {
                    Section("5-Band Graphic") {
                        ForEach(freqs.indices, id: \.self) { i in
                            HStack {
                                Text(freqs[i]).font(.caption.monospacedDigit()).frame(width: 58, alignment: .leading)
                                Slider(value: $simpleBands[i], in: -12...12, step: 0.5)
                                Text(String(format: "%+.1f", simpleBands[i]))
                                    .font(.caption.monospacedDigit())
                                    .frame(width: 44, alignment: .trailing)
                            }
                        }
                    }
                } else {
                    Section("Parametric Curve") {
                        // TODO: Draw live f64 biquad magnitude curve via SwiftUI Canvas / Metal
                        // with drag nodes (freq, Q, gain, filter kind).
                        Text("16-band parametric curve editor (Canvas + auto-limiter).")
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .navigationTitle("Equalizer")
        }
    }
}
