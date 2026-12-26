fn main() -> Result<(), String> {
    uniffi::generate_scaffolding("src/resonance.udl").map_err(|e| e.to_string())
}
